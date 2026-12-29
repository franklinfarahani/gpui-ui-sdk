use super::{
    AgentStep, App, AppContext, ChangeSource, Entity, Observation, PageAgent, Subscription, Value,
    observe_changes,
};
use crate::agent;
use gpui::Context;
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

/// A transition retained by page history.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    /// Monotonic entry identity.
    pub id: String,
    /// Component ref.
    pub r#ref: String,
    /// Accessible name.
    pub label: String,
    /// Changed property.
    pub key: String,
    /// New state.
    pub value: Value,
    /// Prior state.
    pub previous: Value,
    /// Originating device or caller.
    pub source: ChangeSource,
    /// Cause reported by the control.
    pub reason: String,
    /// Excluded by selective undo.
    pub reverted: bool,
    /// Secret values cannot be restored.
    pub redacted: bool,
}

/// Limits on what a history records.
#[derive(Debug, Clone)]
pub struct HistoryOptions {
    /// Only observe controls in this section.
    pub within: Option<String>,
    /// Property names to record.
    pub keys: Vec<String>,
    /// Fold continuous edits into one change.
    pub coalesce: bool,
}
impl Default for HistoryOptions {
    fn default() -> Self {
        Self {
            within: None,
            keys: vec!["value".into(), "pressed".into(), "checked".into()],
            coalesce: true,
        }
    }
}

fn round(value: &Value) -> Value {
    match value {
        Value::Number(n) if n.is_f64() => {
            let rounded = (n.as_f64().unwrap_or_default() * 100. + 0.5).floor() / 100.;
            if rounded.fract() == 0. && rounded.abs() < 9e15 {
                Value::from(rounded as i64)
            } else {
                Value::from(rounded)
            }
        }
        Value::Object(map) => {
            Value::Object(map.iter().map(|(k, v)| (k.clone(), round(v))).collect())
        }
        other => other.clone(),
    }
}
/// Describe one timeline entry in words.
#[must_use]
#[doc(alias = "describeEntry")]
pub fn describe_entry(entry: &HistoryEntry) -> String {
    let who = if entry.source == ChangeSource::Agent {
        "Agent"
    } else {
        "You"
    };
    let text = match &entry.value {
        Value::Array(values) => {
            let joined = values
                .iter()
                .map(|v| match v {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    v => v.to_string(),
                })
                .collect::<Vec<_>>()
                .join(", ");
            if joined.is_empty() {
                "none".into()
            } else {
                joined
            }
        }
        Value::String(s) => s.clone(),
        v => round(v).to_string().replace('"', ""),
    };
    format!("{who} set {} to {text}", entry.label)
}

/// One proposal for a control, addressed by label or ref.
#[derive(Clone, PartialEq)]
pub struct StagedChange {
    /// Target label or ref.
    pub r#ref: String,
    /// Defaults to value.
    pub key: Option<String>,
    /// Proposed value.
    pub value: Value,
}
impl std::fmt::Debug for StagedChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StagedChange")
            .field("ref", &self.r#ref)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// A proposal accepted by its target.
#[derive(Clone, PartialEq)]
pub struct AppliedChange {
    /// Stable component ref.
    pub r#ref: String,
    /// Property changed.
    pub key: String,
    /// Value before staging.
    pub before: Value,
    /// Proposed value.
    pub value: Value,
}
// A proposal can contain a new password even though the prior value is hidden.
impl std::fmt::Debug for AppliedChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppliedChange")
            .field("ref", &self.r#ref)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// A reversible preview on the real controls.
#[derive(Debug)]
pub struct StagedChanges {
    agent: PageAgent,
    /// Only changes accepted by their owners. Includes the proposed values,
    /// which can be sensitive. Keep this list with the caller that supplied them.
    pub applied: Vec<AppliedChange>,
    undo: Option<Vec<(AppliedChange, bool)>>,
}
fn setter(key: &str) -> String {
    let mut chars = key.chars();
    format!(
        "set{}{}",
        chars
            .next()
            .map_or_else(String::new, |c| c.to_uppercase().collect()),
        chars.as_str()
    )
}
fn secret(agent: &PageAgent, id: &str, cx: &App) -> bool {
    agent
        .0
        .read(cx)
        .registration(id)
        .is_some_and(|(_, secret)| secret)
}
async fn apply_proposal(
    agent: &PageAgent,
    change: &AppliedChange,
    value: &Value,
    cx: &mut gpui::AsyncWindowContext,
) -> bool {
    let step = AgentStep {
        r#ref: change.r#ref.clone(),
        action: setter(&change.key),
        args: vec![value.clone()],
    };
    let Ok(action) = cx.update(|window, cx| agent.act_in(&[step], Default::default(), window, cx))
    else {
        return false;
    };
    action.await["ok"] == true
}

/// Apply proposals through the page policy in order. Missing controls,
/// unavailable actions and refused changes are skipped independently.
#[doc(alias = "stageChanges")]
pub fn stage_changes(
    agent: &PageAgent,
    changes: &[StagedChange],
    window: &gpui::Window,
    cx: &mut App,
) -> gpui::Task<StagedChanges> {
    // The registry includes controls beyond the JSON snapshot's page limit.
    let components = agent.0.read(cx).snapshot(cx);
    let mut proposals = Vec::new();
    for change in changes {
        let Some(c) = components
            .iter()
            .find(|c| c.id == change.r#ref)
            .or_else(|| components.iter().find(|c| c.label == change.r#ref))
        else {
            continue;
        };
        let key = change.key.as_deref().unwrap_or("value");
        let action = setter(key);
        if !c.state.actions.contains(&action.as_str()) {
            continue;
        }
        let before = if key == c.state.field() {
            c.state.value.clone()
        } else {
            c.state.properties.get(key).cloned().unwrap_or_default()
        };
        let hidden = before == "[redacted]" && secret(agent, &c.id, cx);
        proposals.push((
            AppliedChange {
                r#ref: c.id.clone(),
                key: key.into(),
                before,
                value: change.value.clone(),
            },
            hidden,
        ));
    }
    let agent = agent.clone();
    window.spawn(cx, async move |cx| {
        let mut undo = Vec::new();
        for (change, hidden) in proposals {
            if apply_proposal(&agent, &change, &change.value, cx).await {
                undo.push((change, hidden));
            }
        }
        StagedChanges {
            agent,
            applied: undo.iter().map(|(change, _)| change.clone()).collect(),
            undo: Some(undo),
        }
    })
}

impl StagedChanges {
    /// Restore once, newest first. Returns failed changes, including fields
    /// whose original value was hidden. These remain at their staged values.
    pub fn revert(
        &mut self,
        window: &gpui::Window,
        cx: &mut App,
    ) -> gpui::Task<Vec<AppliedChange>> {
        let Some(changes) = self.undo.take() else {
            return gpui::Task::ready(Vec::new());
        };
        let agent = self.agent.clone();
        window.spawn(cx, async move |cx| {
            let mut failed = Vec::new();
            for (change, hidden) in changes.into_iter().rev() {
                if hidden || !apply_proposal(&agent, &change, &change.before, cx).await {
                    failed.push(change);
                }
            }
            failed
        })
    }
}

/// A page timeline. Use GPUI entity observation for subscriptions.
pub struct History {
    agent: PageAgent,
    entries: Vec<HistoryEntry>,
    count: u64,
    position: usize,
    subscription: Option<Subscription>,
    turns: agent::CallQueue,
    revision: u64,
}
impl std::fmt::Debug for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("History")
            .field("entries", &self.entries)
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

/// Record a timeline independently of other observers of this agent.
#[doc(alias = "createHistory")]
pub fn create_history(agent: &PageAgent, options: HistoryOptions, cx: &mut App) -> Entity<History> {
    cx.new(|cx: &mut Context<History>| {
        let owner = cx.weak_entity();
        let mode = if options.coalesce {
            Observation::Committed
        } else {
            Observation::Live
        };
        let subscription = observe_changes(
            agent,
            mode,
            options.within,
            true,
            false,
            move |change, cx| {
                if !options.keys.contains(&change.key) {
                    return;
                }
                _ = owner.update(cx, |history, cx| {
                    history.entries.truncate(history.position);
                    history.count += 1;
                    if options.coalesce
                        && !matches!(change.reason.as_str(), "imperative" | "item-press")
                        && let Some(last) = history.entries.last_mut()
                        && !last.reverted
                        && last.r#ref == change.r#ref
                        && last.key == change.key
                        && last.source == change.source
                        && last.reason == change.reason
                    {
                        last.value = change.value.clone();
                    } else {
                        history.entries.push(HistoryEntry {
                            id: format!("e{}", history.count),
                            r#ref: change.r#ref.clone(),
                            label: if change.label.is_empty() {
                                change.component.clone()
                            } else {
                                change.label.clone()
                            },
                            key: change.key.clone(),
                            value: change.value.clone(),
                            previous: change.previous.clone(),
                            source: change.source,
                            reason: change.reason.clone(),
                            reverted: false,
                            redacted: secret(&history.agent, &change.r#ref, cx),
                        });
                        history.position += 1;
                    }
                    cx.notify();
                });
            },
            cx,
        );
        History {
            agent: agent.clone(),
            entries: Vec::new(),
            count: 0,
            position: 0,
            subscription: Some(subscription),
            turns: Default::default(),
            revision: 0,
        }
    })
}
impl History {
    /// Recorded changes, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }
    /// Number of applied changes.
    #[must_use]
    pub fn position(&self) -> usize {
        self.position
    }
    /// Stop recording. Callers retain their own GPUI observation guards
    /// until they drop them.
    pub fn destroy(&mut self) {
        self.subscription = None;
    }
    /// Forget the timeline without writing to controls.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        self.entries.clear();
        self.position = 0;
        cx.notify();
    }
    /// Restore each affected key once through the page's approval policy.
    /// Reveals are approved separately. While the owner responds, edits
    /// branch from the requested cursor. A wholly refused seek without
    /// intervening edits restores the old cursor.
    pub fn seek(&mut self, to: usize, cx: &mut Context<Self>) -> gpui::Task<Vec<StagedChange>> {
        self.restore(Goal::Seek(to), cx)
    }
    /// Undo one source's applied changes. A property edited while approval is
    /// pending is left alone and returned with the other failed restorations.
    pub fn undo_source(
        &mut self,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> gpui::Task<Vec<StagedChange>> {
        self.restore(Goal::Undo(source), cx)
    }

    fn plan(&self, goal: Goal) -> Vec<Restore> {
        let from = self.position;
        let (to, undo) = match goal {
            Goal::Seek(to) => (to.min(self.entries.len()), None),
            Goal::Undo(source) => (from, Some(source)),
        };
        let mut touched: Vec<_> = (if undo.is_some() { 0 } else { from.min(to) }..from.max(to))
            .filter(|&i| {
                undo.is_none_or(|source| {
                    !self.entries[i].reverted && self.entries[i].source == source
                })
            })
            .collect();
        if to < from || undo.is_some() {
            touched.reverse();
        }
        let mut seen = BTreeSet::new();
        let mut plan = Vec::new();
        for index in touched {
            let entry = &self.entries[index];
            let id = &entry.r#ref;
            let key = &entry.key;
            if !seen.insert((id, key)) {
                continue;
            }
            let mut value = None;
            let mut redacted = false;
            for (i, e) in self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| &e.r#ref == id && &e.key == key)
            {
                value.get_or_insert(&e.previous);
                redacted |= e.redacted;
                if i < to && !e.reverted && Some(e.source) != undo {
                    value = Some(&e.value);
                }
            }
            plan.push(Restore {
                target: id.clone(),
                key: key.clone(),
                value: value.cloned().unwrap_or_default(),
                redacted,
            });
        }
        plan
    }

    fn restore(&mut self, goal: Goal, cx: &mut Context<Self>) -> gpui::Task<Vec<StagedChange>> {
        let ticket = self.turns.reserve();
        let caller = crate::kernel::Cause::current();
        cx.spawn(async move |history, cx| {
            ticket.enter().await;
            let edited = Rc::new(RefCell::new(BTreeSet::new()));
            let Ok((plan, revision, count, from, _watch)) = history.update(cx, |h, cx| {
                let edits = edited.clone();
                let watch = agent::observe(
                    &h.agent.0,
                    Observation::Live,
                    move |event, _| {
                        if event.source != agent::Source::History {
                            edits
                                .borrow_mut()
                                .insert((event.id.clone(), event.key.to_owned()));
                        }
                    },
                    cx,
                );
                // Bind every proposal to the registration present when the
                // operation started, even if earlier prompts take a long time.
                let agent = h.agent.0.read(cx);
                let plan = h
                    .plan(goal)
                    .into_iter()
                    .map(|change| {
                        let target = agent.restore_registration(&change.target);
                        (change, target)
                    })
                    .collect::<Vec<_>>();
                let from = h.position;
                if let Goal::Seek(to) = goal
                    && !plan.is_empty()
                {
                    // An edit made during a seek branches from the requested position.
                    h.position = to.min(h.entries.len());
                    cx.notify();
                }
                (plan, h.revision, h.count, from, watch)
            }) else {
                return Vec::new();
            };
            if plan.is_empty() {
                return Vec::new();
            }
            let mut turn = HistoryTurn {
                ticket: Some(ticket),
                cx: cx.clone(),
                pending: Some(PendingHistory {
                    history: history.clone(),
                    revision,
                    count,
                    from,
                    goal,
                    applied: Default::default(),
                }),
            };
            let mut failed = Vec::new();
            for (change, registration) in &plan {
                // Restoring a preceding tab can reveal this control. Capture its
                // current state for this prompt, keeping the original identity.
                let property = (change.target.clone(), change.key.clone());
                let stale =
                    |h: &History| h.revision != revision || edited.borrow().contains(&property);
                let Ok(write) = history.update(cx, |h, cx| h.agent.0.read(cx).reserve_restore())
                else {
                    failed.push(change.failed());
                    continue;
                };
                write.enter().await;
                let ok = if let Some(registration) = registration {
                    change
                        .apply(&history, *registration, caller, stale, cx)
                        .await
                        .is_some()
                } else {
                    false
                };
                if ok {
                    turn.pending
                        .as_mut()
                        .unwrap()
                        .applied
                        .entry(property.0)
                        .or_default()
                        .insert(property.1);
                } else {
                    failed.push(change.failed());
                }
            }
            turn.pending.take().unwrap().finish(cx);
            failed
        })
    }
}

struct PendingHistory {
    history: gpui::WeakEntity<History>,
    revision: u64,
    count: u64,
    from: usize,
    goal: Goal,
    applied: std::collections::BTreeMap<String, BTreeSet<String>>,
}

impl PendingHistory {
    fn finish(self, cx: &mut gpui::AsyncApp) {
        _ = self.history.update(cx, |h, cx| {
            if h.revision != self.revision {
                return;
            }
            match self.goal {
                Goal::Seek(_) if self.applied.is_empty() && h.count == self.count => {
                    h.position = self.from;
                }
                Goal::Seek(_) => return,
                Goal::Undo(source) => {
                    // Publish one consistent undo, excluding edits appended during approval.
                    for entry in h.entries.iter_mut().take(self.from) {
                        if entry.source == source
                            && self
                                .applied
                                .get(&entry.r#ref)
                                .is_some_and(|keys| keys.contains(&entry.key))
                        {
                            entry.reverted = true;
                        }
                    }
                }
            }
            cx.notify();
        });
    }
}

struct HistoryTurn {
    ticket: Option<agent::Ticket>,
    cx: gpui::AsyncApp,
    pending: Option<PendingHistory>,
}

impl Drop for HistoryTurn {
    fn drop(&mut self) {
        if let Some(pending) = self.pending.take() {
            // Cancellation can happen inside an entity update. Keep the queue
            // reserved until the cursor is safe to read from the next turn.
            let ticket = self.ticket.take();
            self.cx
                .spawn(async move |cx| {
                    pending.finish(cx);
                    drop(ticket);
                })
                .detach();
        }
    }
}

#[derive(Clone, Copy)]
enum Goal {
    Seek(usize),
    Undo(ChangeSource),
}

struct Restore {
    target: String,
    key: String,
    value: Value,
    redacted: bool,
}
impl Restore {
    async fn apply(
        &self,
        history: &gpui::WeakEntity<History>,
        registration: u64,
        caller: crate::kernel::Cause,
        stale: impl Fn(&History) -> bool,
        cx: &mut gpui::AsyncApp,
    ) -> Option<()> {
        if self.redacted {
            return None;
        }
        let step = self.step();
        let mut remaining = agent::OWNER_ATTEMPTS;
        loop {
            let request = history
                .update(cx, |h, cx| {
                    if stale(h) || secret(&h.agent, &self.target, cx) {
                        return None;
                    }
                    h.agent.0.update(cx, |agent, cx| {
                        agent.approve_restore(registration, &step, cx)
                    })
                })
                .ok()??;
            let approval = request.await?;
            let write = history
                .update(cx, |h, cx| {
                    if stale(h) || secret(&h.agent, &self.target, cx) {
                        return None;
                    }
                    caller.run(|| {
                        h.agent
                            .0
                            .update(cx, |agent, cx| agent.restore_page(&step, approval, cx))
                    })
                })
                .ok()??;
            loop {
                let accepted = history
                    .update(cx, |h, cx| {
                        if stale(h) {
                            return None;
                        }
                        let agent = h.agent.0.read(cx);
                        if agent.restore_registration(&self.target) != Some(registration) {
                            return None;
                        }
                        write.accepted(agent, cx)
                    })
                    .ok()??;
                if accepted {
                    break;
                }
                remaining = remaining.checked_sub(1)?;
                cx.background_executor().timer(agent::OWNER_POLL).await;
            }
            if !write.reveal {
                return history
                    .update(cx, |h, cx| {
                        let info = h.agent.0.read(cx).visible_component(&self.target, cx)?;
                        (super::AgentComponent::from(info).state.get(&self.key)
                            == Some(&self.value))
                        .then_some(())
                    })
                    .ok()?;
            }
            remaining = remaining.checked_sub(1)?;
        }
    }

    fn step(&self) -> AgentStep {
        AgentStep {
            r#ref: self.target.clone(),
            action: setter(&self.key),
            args: vec![self.value.clone()],
        }
    }
    fn failed(&self) -> StagedChange {
        StagedChange {
            r#ref: self.target.clone(),
            key: Some(self.key.clone()),
            value: self.value.clone(),
        }
    }
}
