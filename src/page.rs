//! Page services from `packages/core/src/page`.
//!
//! `let overlays = gpui_ui_sdk::page::create_overlays();`
//! GPUI scopes registration to a window's entities and subscriptions. The
//! shared registry belongs to the UI thread, the native equivalent of a realm.

mod registry;
pub use registry::{OVERLAYS, OverlayEntry, Overlays, create_overlays};

mod history;
use crate::{
    agent::{self, Agent, Component, Observation, Query, Step},
    kernel::ChangeSource,
};
use futures_channel::oneshot;
use gpui::{App, AppContext, Entity, EntityId, Subscription};
pub use history::{
    AppliedChange, History, HistoryEntry, HistoryOptions, StagedChange, StagedChanges,
    create_history, describe_entry, stage_changes,
};
use serde_json::Value;
use std::sync::LazyLock;

/// JSON tool descriptions for an in-process host.
#[doc(alias = "agentTools")]
pub static AGENT_TOOLS: LazyLock<Value> = LazyLock::new(agent::agent_tools);

/// A request resolved to the exact control presented for approval.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentAction {
    /// Registered target.
    pub r#ref: String,
    /// Primitive kind.
    pub component: String,
    /// Accessible name.
    pub label: String,
    /// Requested method.
    pub action: String,
    /// Positional arguments.
    pub args: Vec<Value>,
    /// Host confirmation message.
    pub confirm: Option<String>,
}

/// A value changed by a successful agent call.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentChange {
    /// Primitive kind.
    pub component: String,
    /// Accessible name.
    pub label: String,
    /// State property.
    pub key: String,
    /// New value.
    pub value: Value,
}

/// A public component in a page snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentComponent {
    /// Stable target.
    pub r#ref: String,
    /// Primitive kind.
    pub component: String,
    /// Accessible name.
    pub label: String,
    /// Other text on this row.
    pub row: Option<String>,
    /// Available keys and labels.
    pub items: Vec<(Value, String)>,
    /// Remaining choices.
    pub more: usize,
    /// Text shown by the control.
    pub text: Vec<String>,
    /// Actions named by visible button labels.
    pub buttons: Vec<String>,
    /// An action is running.
    pub pending: bool,
    /// Action failure.
    pub error: Option<String>,
    /// Labelled region path.
    pub section: String,
    /// Confirmation message.
    pub confirm: Option<String>,
    /// In a closed section.
    #[doc(alias = "offPage")]
    pub off_page: bool,
    /// Development location when supplied by the host.
    pub source: Option<String>,
    /// Available methods.
    pub actions: Vec<&'static str>,
    /// The primitive-specific state dictionary.
    pub state: std::collections::BTreeMap<String, Value>,
}

impl AgentComponent {
    pub(crate) fn summary<const N: usize>(
        kind: &str,
        more: usize,
        properties: [(&str, Value); N],
    ) -> Self {
        Self {
            r#ref: kind.into(),
            component: kind.into(),
            label: String::new(),
            row: None,
            items: Vec::new(),
            more,
            text: Vec::new(),
            buttons: Vec::new(),
            pending: false,
            error: None,
            section: String::new(),
            confirm: None,
            off_page: false,
            source: None,
            actions: Vec::new(),
            state: properties
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        }
    }
}

impl From<Component> for AgentComponent {
    fn from(c: Component) -> Self {
        let field = c.state.field();
        let mut state = c.state.properties;
        state.insert(field.to_owned(), c.state.value);
        let string = |key: &str| state.get(key)?.as_str().map(String::from);
        let list = |key: &str| {
            state
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        };
        Self {
            r#ref: c.id,
            component: c.component,
            label: c.label,
            row: string("row"),
            items: c.state.choice_labels.unwrap_or_else(|| {
                c.state
                    .items
                    .into_iter()
                    .enumerate()
                    .map(|(i, l)| (Value::from(i), l))
                    .collect()
            }),
            more: c.more,
            text: list("text"),
            buttons: list("buttons"),
            pending: state.get("pending") == Some(&Value::Bool(true)),
            error: string("error"),
            section: c.section,
            confirm: c.confirm,
            off_page: c.off_page,
            source: string("source"),
            actions: c.state.actions,
            state,
        }
    }
}

/// One step for the page agent.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct AgentStep {
    /// Target ref or label.
    pub r#ref: String,
    /// Method to invoke.
    pub action: String,
    /// Positional arguments.
    #[serde(default)]
    pub args: Vec<Value>,
}

/// Options for one agent call.
#[derive(Debug, Default)]
pub struct AgentActOptions {
    /// Send once to cancel work that has yet to run.
    pub signal: Option<oneshot::Receiver<()>>,
}

/// Approval policy shared by every action dispatched through a page's registry.
#[derive(Clone)]
pub struct AgentOptions {
    /// Decide each resolved write, including reveals, before any caller's own check.
    /// Return `Task::ready` for immediate answers. Pending tasks require a window
    /// call and are dropped if the request is cancelled or times out.
    pub allow: Option<std::rc::Rc<dyn Fn(AgentAction) -> gpui::Task<bool>>>,
    /// Time allowed for both checks on one action. Defaults to five minutes.
    pub timeout: std::time::Duration,
}

impl Default for AgentOptions {
    fn default() -> Self {
        Self {
            allow: None,
            timeout: std::time::Duration::from_secs(300),
        }
    }
}

impl std::fmt::Debug for AgentOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentOptions")
            .field("allow", &self.allow.is_some())
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl AgentOptions {
    pub(crate) async fn check(&self, info: &Component, step: &Step) -> Result<(), String> {
        if let Some(allow) = &self.allow
            && !allow(AgentAction::resolved(info, step)).await
        {
            return Err(match &info.confirm {
                Some(prompt) => format!("The person said no to \"{prompt}\"."),
                None => format!("The app refused {} on {}.", step.action, info.id),
            });
        }
        Ok(())
    }

    pub(crate) fn check_now(&self, info: &Component, step: &Step) -> Result<(), String> {
        use futures_util::FutureExt;
        self.check(info, step).now_or_never().unwrap_or_else(|| {
            Err("Approval is pending. Use a window call to wait for the answer.".into())
        })
    }
}

impl AgentAction {
    pub(crate) fn resolved(c: &Component, s: &Step) -> Self {
        Self {
            r#ref: c.id.clone(),
            component: c.component.clone(),
            label: c.label.clone(),
            action: s.action.clone(),
            args: s.args.clone(),
            confirm: c.confirm.clone(),
        }
    }
}

/// Native page bridge. The host registers GPUI entities on the agent.
#[derive(Clone, Debug)]
pub struct PageAgent(Entity<Agent>);
/// Create a page with an independent component registry.
#[doc(alias = "createAgent")]
pub fn create_agent(options: AgentOptions, cx: &mut App) -> PageAgent {
    PageAgent(cx.new(|_| Agent::for_page(options)))
}
impl PageAgent {
    /// Native entity for component registration and window-bound actions.
    #[must_use]
    pub fn entity(&self) -> &Entity<Agent> {
        &self.0
    }
    /// List current controls and retained public fields. Long pages keep
    /// open controls and report omissions in a `more` entry. A trailing
    /// `closed` entry names inactive sections in its state.
    #[must_use]
    pub fn snapshot(&self, cx: &App) -> Vec<AgentComponent> {
        self.0.read(cx).page_snapshot(cx)
    }

    /// Search named components and page through choices. A closed search waits
    /// for the page policy before inspecting each inactive section.
    pub fn query(
        &self,
        query: Query,
        window: &gpui::Window,
        cx: &mut App,
    ) -> gpui::Task<Result<Vec<AgentComponent>, String>> {
        self.0
            .update(cx, |agent, cx| agent.page_query(query, window, cx))
    }

    /// Run steps in order. Use [`Self::act_in`] for asynchronous approval.
    ///
    /// # Errors
    /// Returns the first rejected step. Earlier successful writes stay applied.
    pub fn act(
        &self,
        steps: &[AgentStep],
        cx: &mut App,
    ) -> Result<Vec<AgentChange>, agent::Failure> {
        self.act_with_options(steps, AgentActOptions::default(), cx)
    }

    /// Run steps in order with an optional cancellation signal.
    ///
    /// # Errors
    /// Returns the failed or cancelled step. Earlier successful writes stay applied.
    pub fn act_with_options(
        &self,
        steps: &[AgentStep],
        options: AgentActOptions,
        cx: &mut App,
    ) -> Result<Vec<AgentChange>, agent::Failure> {
        let steps: Vec<_> = steps
            .iter()
            .map(|s| Step {
                target: s.r#ref.clone(),
                action: s.action.clone(),
                args: s.args.clone(),
            })
            .collect();
        let signal = std::cell::RefCell::new(options.signal);
        let cancelled = std::cell::Cell::new(false);
        let aborted = || {
            if !cancelled.get() {
                cancelled.set(
                    signal
                        .borrow_mut()
                        .as_mut()
                        .is_some_and(|signal| matches!(signal.try_recv(), Ok(Some(())))),
                );
            }
            cancelled.get()
        };
        self.0
            .update(cx, |agent, cx| {
                agent.act_until(&steps, agent.default_allow(), aborted, cx)
            })
            .map(|changes| {
                changes
                    .into_iter()
                    .map(|c| AgentChange {
                        component: c.component,
                        label: c.label,
                        key: c.key.into(),
                        value: c.value,
                    })
                    .collect()
            })
    }

    /// Describes the agent's registered tools and their JSON inputs.
    #[must_use]
    pub fn tools(&self) -> &'static Value {
        &AGENT_TOOLS
    }

    /// Run the act tool in a native window, with the tool's JSON result.
    /// Pending actions and reveal steps share the cancellation signal.
    pub fn act_in(
        &self,
        steps: &[AgentStep],
        options: AgentActOptions,
        window: &gpui::Window,
        cx: &mut App,
    ) -> gpui::Task<Value> {
        let input = serde_json::json!({"steps": steps});
        self.0.update(cx, |agent, cx| {
            let allow = agent.default_allow();
            agent.call_in_with_signal(
                "act",
                &input,
                (agent.approval_timeout(), options.signal),
                move |info, step| {
                    std::future::ready(
                        allow(&info, &step)
                            .then_some(())
                            .ok_or_else(|| "Needs a person".into()),
                    )
                },
                window,
                cx,
            )
        })
    }

    /// Hears committed page changes until the returned subscription drops.
    /// Changes to hidden controls are omitted, except open and close.
    pub fn subscribe(
        &self,
        listener: impl FnMut(&ObservedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        observe_changes(
            self,
            Observation::Committed,
            None,
            false,
            true,
            listener,
            cx,
        )
    }
}

/// Register the three tool handlers with a per-write approval policy.
/// The page checks each action first. Both decisions share one deadline.
/// Dropping the returned task cancels a pending call. Dropping the dispatcher
/// releases the registration. Snapshot reads the current page immediately.
#[doc(alias = "registerTools")]
pub fn register_tools<F: Fn(AgentAction) -> gpui::Task<bool> + 'static>(
    agent: &PageAgent,
    allow: F,
) -> impl Fn(&str, &Value, AgentActOptions, &gpui::Window, &mut App) -> gpui::Task<Value> + use<F> {
    let entity = agent.0.clone();
    let allow = std::rc::Rc::new(allow);
    move |name, input, options, window, cx| {
        entity.update(cx, |agent, cx| {
            if name == "snapshot" {
                return gpui::Task::ready(agent.call(name, input, cx));
            }
            let allow = allow.clone();
            agent.call_in_with_signal(
                name,
                input,
                (agent.approval_timeout(), options.signal),
                move |info, goal| {
                    let answer = allow(AgentAction::resolved(&info, &goal));
                    async move {
                        answer.await.then_some(()).ok_or_else(|| {
                            format!("The app refused {} on {}.", goal.action, info.id)
                        })
                    }
                },
                window,
                cx,
            )
        })
    }
}

/// A transition reported by an observed native control.
#[derive(Clone, Debug, PartialEq)]
pub struct ObservedChange {
    /// Agent ref.
    pub r#ref: String,
    /// Primitive kind.
    pub component: String,
    /// GPUI view identity.
    pub id: EntityId,
    /// Accessible name.
    pub label: String,
    /// Row text when available.
    pub row: Option<String>,
    /// Property changed.
    pub key: String,
    /// New value.
    pub value: Value,
    /// Value before the interaction.
    pub previous: Value,
    /// Reason given by the control.
    pub reason: String,
    /// Input source.
    pub source: ChangeSource,
}
/// Look up the registered view identity while it is on the page.
#[must_use]
#[doc(alias = "elementOf")]
pub fn element_of(agent: &PageAgent, r#ref: &str, cx: &App) -> Option<EntityId> {
    let registry = agent.0.read(cx);
    registry.visible_component(r#ref, cx)?;
    Some(registry.registration(r#ref)?.0)
}
/// Observe live or committed changes under an optional native section path.
/// Drop the returned subscription to stop listening.
pub fn observe(
    agent: &PageAgent,
    mode: Observation,
    within: Option<String>,
    listener: impl FnMut(&ObservedChange, &mut App) + 'static,
    cx: &mut App,
) -> Subscription {
    observe_changes(agent, mode, within, false, false, listener, cx)
}
fn observe_changes(
    agent: &PageAgent,
    mode: Observation,
    within: Option<String>,
    recording: bool,
    visible: bool,
    mut listener: impl FnMut(&ObservedChange, &mut App) + 'static,
    cx: &mut App,
) -> Subscription {
    let weak = agent.0.downgrade();
    let observe = move |c: &agent::Change, cx: &mut App| {
        if recording && c.source == agent::Source::History {
            return;
        }
        let Some(entity) = weak.upgrade() else { return };
        let registry = entity.read(cx);
        let Some((id, row)) = registry.observation_target(c, within.as_deref()) else {
            return;
        };
        let observed = ObservedChange {
            r#ref: c.id.clone(),
            component: c.component.clone(),
            id,
            label: c.label.clone(),
            row: (!row.is_empty()).then(|| row.into()),
            key: c.key.into(),
            value: c.value.clone(),
            previous: c.previous.clone(),
            // Native agents report method names. Page history treats each
            // imperative setter as a distinct edit, even on the same field.
            reason: if c.source == agent::Source::Agent
                && matches!(
                    c.reason.as_str(),
                    "setValue"
                        | "setPressed"
                        | "setChecked"
                        | "setPage"
                        | "setOpen"
                        | "setExpanded"
                ) {
                "imperative".into()
            } else {
                c.reason.clone()
            },
            source: if c.source == agent::Source::Agent {
                ChangeSource::Agent
            } else {
                c.input.unwrap_or(ChangeSource::Programmatic)
            },
        };
        listener(&observed, cx);
    };
    if visible {
        Agent::subscribe(&agent.0, mode, observe, cx)
    } else {
        agent::observe(&agent.0, mode, observe, cx)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "page")))]
mod tests;
