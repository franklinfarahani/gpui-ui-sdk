//! A native host registers a closed section's controls ahead of time. Authorize
//! the route that would expose them without switching tabs or firing setters.
use super::{
    Agent, AgentStep, App, Approval, Component, Context, Query, Value, approval_before_deadline,
};
use std::time::Duration;

const REACH: usize = 24;

#[derive(Default)]
pub(in crate::agent) struct ClosedRead {
    approved: Vec<Approval>,
}

impl ClosedRead {
    fn plan(agent: &Agent, query: &Query, cx: &App) -> Vec<Approval> {
        if !query.closed || query.within.is_some() {
            return Vec::new();
        }
        let mut sections = std::collections::BTreeMap::<u64, Vec<&Value>>::new();
        for entry in agent.entries.values() {
            if let Some((key, value)) = &entry.parent {
                let values = sections.entry(*key).or_default();
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }
        // An item's position within its owner's choices orders siblings. The path
        // sorts a section's children immediately after it. Non-swapping sections
        // precede tabs and pages, as they do during native action discovery.
        let rank = |key: u64, owner: &Component, value: &Value| {
            let swaps = !matches!(owner.state.reveal_action(), Some("open" | "setOpen"));
            let index = owner
                .state
                .choice_labels
                .as_ref()
                .and_then(|items| items.iter().position(|(item, _)| item == value))
                .or_else(|| sections.get(&key)?.iter().position(|item| *item == value))
                .unwrap_or(usize::MAX);
            (swaps, key, index)
        };
        let mut looks = Vec::new();
        for (&key, values) in &sections {
            let Some(owner) = agent.current(key, cx) else {
                continue;
            };
            let Ok(path) = agent.ancestors(key) else {
                continue;
            };
            let order: Vec<_> = path
                .into_iter()
                .filter_map(|(parent, value)| {
                    let info = agent.current(parent, cx)?;
                    (!info.state.reveals(&value)).then(|| rank(parent, &info, &value))
                })
                .collect();
            for value in values {
                if let Some(look) = Self::look(agent, key, &owner, value, cx) {
                    let mut position = order.clone();
                    position.push(rank(key, &owner, value));
                    looks.push((position, look));
                }
            }
        }
        looks.sort_by(|a, b| a.0.cmp(&b.0));
        looks.into_iter().map(|(_, look)| look).collect()
    }

    fn look(
        agent: &Agent,
        key: u64,
        owner: &Component,
        value: &Value,
        cx: &App,
    ) -> Option<Approval> {
        let entry = agent.entries.get(&key)?;
        if entry.info.off_page
            || owner.state.reveals(value)
            || !owner.state.enabled(value)
            || owner.state.properties.get("disabled") == Some(&Value::Bool(true))
        {
            return None;
        }
        let action = owner.state.reveal_action()?;
        let goal = AgentStep {
            r#ref: owner.id.clone(),
            action: action.into(),
            args: vec![value.clone()],
        };
        if entry.guarded(owner, &goal, cx).confirm.is_some() {
            return None;
        }
        Some(Approval {
            registration: key,
            component: owner.clone(),
            goal,
        })
    }

    pub(in crate::agent) fn permits(&self, agent: &Agent, key: u64, cx: &App) -> bool {
        let Ok(path) = agent.ancestors(key) else {
            return false;
        };
        if agent.covered(key, cx) {
            return false;
        }
        path.into_iter().all(|(parent, value)| {
            let Some(owner) = agent.current(parent, cx) else {
                return false;
            };
            if agent.entries[&parent].info.off_page {
                return false;
            }
            owner.state.reveals(&value)
                || Self::look(agent, parent, &owner, &value, cx).is_some_and(|look| {
                    self.approved
                        .iter()
                        .any(|answer| answer.matches(parent, &owner, &look.goal))
                })
        })
    }

    fn current(&self, agent: &Agent, look: &Approval, cx: &App) -> bool {
        let key = look.registration;
        let value = &look.goal.args[0];
        self.permits(agent, key, cx)
            && agent.entries.values().any(|entry| {
                entry
                    .parent
                    .as_ref()
                    .is_some_and(|(parent, item)| *parent == key && item == value)
            })
            && agent
                .current(key, cx)
                .and_then(|owner| Self::look(agent, key, &owner, value, cx))
                .is_some_and(|now| look.matches(key, &now.component, &now.goal))
    }

    pub(in crate::agent) fn immediate(
        agent: &Agent,
        query: &Query,
        allow: impl Fn(&Component, &AgentStep) -> bool,
        cx: &App,
    ) -> Self {
        Self::authorize(
            agent,
            query,
            |_, info, goal| {
                agent
                    .policy
                    .as_ref()
                    .is_none_or(|policy| policy.check_now(info, goal).is_ok())
                    && allow(info, goal)
            },
            cx,
        )
    }

    pub(in crate::agent) fn authorize(
        agent: &Agent,
        query: &Query,
        allow: impl Fn(u64, &Component, &AgentStep) -> bool,
        cx: &App,
    ) -> Self {
        let mut read = Self::default();
        let mut remaining = REACH;
        for look in Self::plan(agent, query, cx) {
            if remaining == 0 {
                break;
            }
            if !read.current(agent, &look, cx) {
                continue;
            }
            remaining -= 1;
            if allow(look.registration, &look.component, &look.goal) {
                read.approved.push(look);
            }
        }
        read
    }

    // The caller owns the queue ticket. A failed action must not wait for
    // a second queued query behind itself.
    pub(super) async fn inspect<F: Future<Output = Result<(), String>>>(
        agent: &gpui::WeakEntity<Agent>,
        query: &Query,
        (timeout, cancelled): (Duration, impl Future<Output = ()> + Clone + Unpin),
        allow: &impl Fn(Component, AgentStep) -> F,
        cx: &mut gpui::AsyncWindowContext,
    ) -> Result<Self, String> {
        use futures_util::{
            FutureExt,
            future::{Either, select},
        };
        let removed = |_| "Agent was removed".to_owned();
        let (plan, policy) = agent
            .update(cx, |agent, cx| {
                (
                    Self::plan(agent, query, cx),
                    agent.policy.clone().unwrap_or_default(),
                )
            })
            .map_err(removed)?;
        let mut read = ClosedRead::default();
        let mut remaining = REACH;
        for look in plan {
            if remaining == 0 {
                break;
            }
            if !agent
                .update(cx, |agent, cx| read.current(agent, &look, cx))
                .map_err(removed)?
            {
                continue;
            }
            remaining -= 1;
            let answer = approval_before_deadline(
                async {
                    let approved = policy.check(&look.component, &look.goal).await.is_ok()
                        && cancelled.clone().now_or_never().is_none()
                        && allow(look.component.clone(), look.goal.clone())
                            .await
                            .is_ok();
                    Ok(approved)
                },
                cx.background_executor().timer(timeout),
                || look.timeout_message(timeout),
            );
            let approved = match select(cancelled.clone(), std::pin::pin!(answer)).await {
                Either::Right((result, _)) if cancelled.clone().now_or_never().is_none() => result?,
                _ => {
                    return Err(format!(
                        "{} on {} was cancelled.",
                        look.goal.action, look.component.id
                    ));
                }
            };
            if approved {
                read.approved.push(look);
            }
        }
        Ok(read)
    }
}

impl Agent {
    pub(crate) fn page_query(
        &mut self,
        mut query: Query,
        window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::Task<Result<Vec<crate::page::AgentComponent>, String>> {
        if let Err(error) = query.validate(query.from > 0) {
            return gpui::Task::ready(Err(error.to_owned()));
        }
        query.within = query.within.filter(|s| !s.is_empty());
        self.queue_query(
            query,
            (self.approval_timeout(), None),
            |_, _| std::future::ready(Ok(())),
            window,
            cx,
            |agent, query, read, cx| agent.page_search(query, read, cx),
        )
    }

    pub(super) fn queue_query<T: 'static, F: Future<Output = Result<(), String>> + 'static>(
        &mut self,
        query: Query,
        (timeout, signal): (Duration, Option<futures_channel::oneshot::Receiver<()>>),
        allow: impl Fn(Component, AgentStep) -> F + 'static,
        window: &gpui::Window,
        cx: &mut Context<Self>,
        describe: impl FnOnce(&Agent, &Query, &ClosedRead, &App) -> Result<T, String> + 'static,
    ) -> gpui::Task<Result<T, String>> {
        use futures_util::future::{Either, select};
        let ticket = self.calls.reserve();
        cx.spawn_in(window, async move |agent, cx| {
            let cancelled = super::cancellation(signal);
            let stopped = |message: String| format!("{message} What is closed wasn't read.");
            if let Either::Left(_) = select(cancelled.clone(), std::pin::pin!(ticket.enter())).await
            {
                return Err(stopped("Query was cancelled.".into()));
            }
            let read = ClosedRead::inspect(&agent, &query, (timeout, cancelled), &allow, cx)
                .await
                .map_err(stopped)?;
            agent
                .update(cx, |agent, cx| describe(agent, &query, &read, cx))
                .map_err(|_| "Agent was removed".to_owned())?
        })
    }
}
