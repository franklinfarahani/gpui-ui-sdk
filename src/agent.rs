//! Opt-in, in-process component access. Keep one agent per window and register
//! only controls the host intends to expose. The JSON tools retain the last 50
//! previously visible public fields after their views are dropped.

pub use crate::checks::{
    AgentCheckbox, AgentSwitch, CheckedChange, CheckedValue, Toggle, ToggleOptions,
};
mod observe;
mod private;
pub use observe::{Observation, RequestedChange, observe};
mod retired;
mod targets;
pub(crate) use targets::{folded_button, named_button};
mod tools;
pub(crate) use tools::agent_tools;
pub(crate) use tools::{CallQueue, Ticket};

use crate::overlays::{LayerId, OverlayHost};
use crate::page::AgentStep;
use gpui::{App, Context, Entity, EventEmitter, Subscription};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Exposure policy set by the application.
#[derive(Default, Clone, Debug, Eq, PartialEq)]
pub enum Access {
    /// Allow only the actions the component currently advertises.
    #[default]
    Interactive,
    /// Expose state only.
    ReadOnly,
    /// Omit all values, choices and actions.
    Secret,
    /// Allow edits while withholding values, items, errors and private metadata.
    /// The host supplies a public label. Private controls cannot be tested with expect.
    Redacted,
    /// Require a host decision before each write.
    Confirm(String),
}

/// A component's current public state.
#[derive(Default, Clone, Debug, PartialEq, Serialize)]
pub struct State {
    /// Committed value, or current value during a drag.
    pub value: Value,
    /// Additional properties such as bounds and open state.
    #[serde(flatten)]
    pub properties: BTreeMap<String, Value>,
    /// Available item labels in display order.
    pub items: Vec<String>,
    /// Actual keys paired with their labels for expectation checks. Empty for
    /// controls whose numeric values are zero-based option indices.
    #[serde(skip)]
    pub choice_labels: Option<Vec<(Value, String)>>,
    /// Accepted action names.
    pub actions: Vec<&'static str>,
    /// Coalesce live changes until this flag clears.
    #[serde(skip)]
    pub editing: bool,
}

fn mixed(value: &Value) -> bool {
    matches!(value.as_str(), Some("mixed" | "indeterminate"))
}

impl State {
    fn action_applied(&self, request: &AgentStep, before: &Value) -> Option<bool> {
        let action = request.action.as_str();
        let enabled = |key: &Value| {
            !self
                .properties
                .get("disabledItems")
                .and_then(Value::as_array)
                .is_some_and(|items| items.contains(key))
        };
        if let ("removeFile", [key]) = (action, request.args.as_slice()) {
            return Some(!self.value.as_array()?.contains(key));
        }
        if action == "selectAll" && request.args.is_empty() {
            let current = self.value.as_array()?;
            return Some(self.items.iter().enumerate().all(|(i, _)| {
                let key = self.choice_key(i);
                !enabled(&key) || current.contains(&key)
            }));
        }
        if matches!(action, "openAll" | "closeAll") && request.args.is_empty() {
            let current = self.value.as_array()?;
            let previous = before.as_array()?;
            return Some(self.choice_labels.as_ref()?.iter().all(|(key, _)| {
                current.contains(key)
                    == if enabled(key) {
                        action == "openAll"
                    } else {
                        previous.contains(key)
                    }
            }));
        }
        if let [argument] = request.args.as_slice()
            && matches!(action, "open" | "close" | "toggle")
            && let (Some(previous), Some(current)) = (before.as_array(), self.value.as_array())
            && let Some(labels) = self.choice_labels.as_ref()
        {
            let key = if let Some(index) = argument.as_u64() {
                &labels.get(usize::try_from(index).ok()?)?.0
            } else if labels.iter().any(|(key, _)| key == argument) {
                argument
            } else {
                let name = crate::fold(argument.as_str()?);
                let mut candidates = labels
                    .iter()
                    .filter(|(key, label)| enabled(key) && crate::fold(label) == name);
                let first = candidates.next()?;
                if candidates.next().is_some() {
                    return None;
                }
                &first.0
            };
            let expected = action == "open" || (action == "toggle" && !previous.contains(key));
            return Some(current.contains(key) == expected);
        }
        match action {
            "open" | "close" => self
                .properties
                .get("open")?
                .as_bool()
                .map(|value| value == (action == "open")),
            "clear" => Some(self.is_empty()),
            "toggle" => {
                let expected = if mixed(before) {
                    true
                } else {
                    !before.as_bool()?
                };
                Some(self.value.as_bool() == Some(expected))
            }
            _ => None,
        }
    }

    fn setter(&self) -> Option<(&'static str, &'static str)> {
        [
            ("setValue", "value"),
            ("setChecked", "checked"),
            ("setPressed", "pressed"),
            ("setOpen", "open"),
            ("setPage", "page"),
        ]
        .into_iter()
        .find(|(action, field)| {
            self.actions.contains(action)
                && (*field == "value" || self.properties.get(*field) == Some(&self.value))
        })
    }

    pub(crate) fn field(&self) -> &'static str {
        self.setter()
            .map(|(_, key)| key)
            .or_else(|| {
                ["checked", "pressed", "page", "open", "layout"]
                    .into_iter()
                    .find(|key| self.properties.get(*key) == Some(&self.value))
            })
            .unwrap_or("value")
    }

    fn is_empty(&self) -> bool {
        match &self.value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Array(items) => items.is_empty(),
            _ => false,
        }
    }

    fn reveal_action(&self) -> Option<&'static str> {
        if self.value.is_array() && self.actions.contains(&"open") {
            Some("open")
        } else {
            self.setter().map(|(action, _)| action)
        }
    }

    fn reveals(&self, value: &Value) -> bool {
        self.accepts(value)
            || self.actions.contains(&"open")
                && self
                    .value
                    .as_array()
                    .is_some_and(|held| held.contains(value))
    }

    fn accepts(&self, expected: &Value) -> bool {
        let matches = |actual: &Value, expected: &Value| {
            if actual == expected
                || (self.properties.contains_key("checked") && mixed(actual) && mixed(expected))
            {
                return true;
            }
            if let Some(labels) = &self.choice_labels
                && let Some(label) = expected.as_str()
            {
                if labels.iter().any(|(key, _)| key == expected) {
                    return false;
                }
                let mut choices = labels
                    .iter()
                    .filter(|(_, text)| crate::fold(text) == crate::fold(label));
                return choices.next().is_some_and(|(key, _)| key == actual)
                    && choices.next().is_none();
            }
            if let Some(i) = actual.as_u64().and_then(|i| usize::try_from(i).ok())
                && let Some(label) = expected.as_str()
            {
                return self
                    .items
                    .get(i)
                    .is_some_and(|s| crate::fold(s) == crate::fold(label));
            }
            matches!((actual.as_f64(),expected.as_f64()),(Some(a),Some(b)) if a==b && a.abs()<9_007_199_254_740_992.)
        };
        match (&self.value, expected) {
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(v, e)| matches(v, e))
            }
            (a, b) => matches(a, b),
        }
    }
    /// A value controlled through `setValue`.
    pub fn writable(value: impl Into<Value>) -> Self {
        Self {
            value: value.into(),
            actions: vec!["setValue"],
            ..Self::default()
        }
    }
}

/// One live view in registration order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Component {
    /// Stable within the registry, including public remounts with the same identity.
    #[serde(rename = "ref")]
    pub id: String,
    /// Component kind.
    pub component: String,
    /// Accessible name.
    pub label: String,
    /// Host-supplied group or path.
    pub section: String,
    /// Omitted from normal snapshots when in a collapsed section.
    #[serde(rename = "offPage")]
    pub off_page: bool,
    /// Explanation shown when the host requires confirmation.
    pub confirm: Option<String>,
    /// State after applying access restrictions.
    #[serde(flatten)]
    pub state: State,
    /// Number of additional matching choices.
    pub more: usize,
}

/// Filter and page a snapshot.
#[derive(Default, Debug, Deserialize)]
#[serde(default)]
pub struct Query {
    /// Search visible labels and choices, ignoring case and accents.
    pub text: String,
    /// Restrict to one control.
    pub within: Option<String>,
    /// Restrict to one component type.
    pub kind: Option<String>,
    /// Include controls in inactive sections.
    pub closed: bool,
    /// Number of matching items to skip. Even zero requires `within` on a page query.
    pub from: Option<usize>,
}

/// A failed step. Earlier successful steps remain committed.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Failure {
    /// Zero-based step number.
    pub step: usize,
    /// Explanation suitable for showing to the caller.
    pub message: String,
}

fn cancelled_step(step: usize, request: &AgentStep) -> Failure {
    Failure {
        step,
        message: format!("{} on {} was cancelled.", request.action, request.r#ref),
    }
}

/// Origin of a change delivered to observers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// An observed update by the application or user.
    User,
    /// An accepted agent action.
    Agent,
    /// A restore requested by the host.
    History,
}

/// An observed value transition.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    #[serde(skip)]
    registration: u64,
    /// Registered component.
    #[serde(rename = "ref")]
    pub id: String,
    /// Registered component kind.
    pub component: String,
    /// The affected property.
    pub key: &'static str,
    /// Input device or caller, when reported by the native control.
    #[serde(skip)]
    pub input: Option<crate::kernel::ChangeSource>,
    /// Thumb index for an observed slider gesture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumb: Option<usize>,
    /// Name when the change was observed.
    pub label: String,
    /// Previous value.
    pub previous: Value,
    /// Current value.
    pub value: Value,
    /// Who initiated the change.
    pub source: Source,
    /// Action or update that caused the change.
    pub reason: String,
    /// Selectively undone entries stay in the timeline but seeking skips them.
    pub reverted: bool,
}

/// Listen for every intermediate edit, including drag positions.
#[derive(Debug)]
pub struct Live(pub Change);

type Read = Box<dyn Fn(&App) -> Option<(State, Option<String>)>>;
type Completion = gpui::Task<Result<(), String>>;

struct Outcome {
    info: Component,
    changes: Vec<Change>,
    pending: Option<Completion>,
    goal: AgentStep,
    deferred: bool,
}

enum Write<'a> {
    Action(&'a str, &'a [Value]),
    InWindow(
        &'a AgentStep,
        &'a mut gpui::Window,
        &'a mut Option<Completion>,
    ),
    Restore(&'static str, &'a Value, bool),
}
type Apply = Box<dyn Fn(Write<'_>, &mut App) -> Result<(), String>>;
type DialogLayer = Box<dyn Fn(&App) -> Option<(u32, bool)>>;
type CurrentLayer = Box<dyn Fn(&Entity<OverlayHost>, &App) -> Option<LayerId>>;
type ResolveChoice = Box<dyn Fn(&Value, &App) -> Result<Value, String>>;
type ChoiceMarks = Box<dyn Fn(&App) -> Vec<(Value, String)>>;
type WantsDiscovery = Box<dyn Fn(&App) -> bool>;
type NormalizeDiscovery = Box<dyn Fn(&AgentStep, &App) -> AgentStep>;
type BeginDiscovery = Box<dyn Fn(&mut gpui::Window, &mut App) -> Result<ChoiceDiscovery, String>>;

type FinishDiscovery = Box<dyn FnOnce(&mut gpui::Window, &mut App)>;

/// A temporary native choice inspection and its cleanup operation.
#[doc(hidden)]
pub struct ChoiceDiscovery {
    finish: FinishDiscovery,
    ready: Option<Box<dyn Fn() -> bool>>,
}

impl std::fmt::Debug for ChoiceDiscovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChoiceDiscovery").finish_non_exhaustive()
    }
}

impl ChoiceDiscovery {
    /// Restores the owner when inspection ends.
    #[must_use]
    pub fn new(finish: impl FnOnce(&mut gpui::Window, &mut App) + 'static) -> Self {
        Self {
            finish: Box::new(finish),
            ready: None,
        }
    }

    /// Waits for application-supplied item metadata before resolving the action.
    #[must_use]
    pub fn when_ready(mut self, ready: impl Fn() -> bool + 'static) -> Self {
        self.ready = Some(Box::new(ready));
        self
    }
}

#[derive(Default)]
struct Discovery {
    hint: Option<targets::ClosedHint>,
    registration: Option<u64>,
    finish: Option<ChoiceDiscovery>,
}

struct Entry {
    entity_id: gpui::EntityId,
    info: Component,
    row: String,
    shown: std::cell::Cell<bool>,
    access: Access,
    marks: Vec<(Value, String)>,
    read: Read,
    apply: Apply,
    resolve_choice: Option<ResolveChoice>,
    choice_marks: Option<ChoiceMarks>,
    discovery: Option<(WantsDiscovery, NormalizeDiscovery, BeginDiscovery)>,
    committed: Value,
    writable_edit: bool,
    parent: Option<(u64, Value)>,
    layer: Option<LayerId>,
    current_layer: Option<CurrentLayer>,
    dialog_layer: Option<DialogLayer>,
    requests: Option<Subscription>,
    _subscriptions: [Subscription; 2],
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.access.private() {
            return f
                .debug_struct("Entry")
                .field("id", &self.info.id)
                .finish_non_exhaustive();
        }
        f.debug_struct("Entry")
            .field("info", &self.info)
            .field("row", &self.row)
            .field("shown", &self.shown)
            .field("access", &self.access)
            .field("marks", &self.marks)
            .field("committed", &self.committed)
            .field("parent", &self.parent)
            .field("layer", &self.layer)
            .field("requests", &self.requests)
            .field("_subscriptions", &self._subscriptions)
            .finish_non_exhaustive()
    }
}

impl Entry {
    // Both selecting and releasing a choice can require its approval mark.
    fn discovery_for(
        &self,
        action: &str,
        cx: &App,
    ) -> Option<(&NormalizeDiscovery, &BeginDiscovery)> {
        let (wants, normalize, begin) = self.discovery.as_ref()?;
        (matches!(action, "setValue" | "clear") && wants(cx)).then_some((normalize, begin))
    }

    fn public_row(&self) -> &str {
        if self.access.private() { "" } else { &self.row }
    }

    fn current(&self, cx: &App) -> Option<Component> {
        let mut info = self.info.clone();
        if self.access != Access::Secret {
            let (state, label) = (self.read)(cx)?;
            info.state = self.access.expose(state);
            if let Some(label) = label {
                info.label = label;
            }
            if let Some(Value::String(label)) = info.state.properties.remove("_agentLabel")
                && info.label.is_empty()
            {
                info.label = label;
            }
            if info.component == "toast" && info.state.actions.is_empty() {
                return None;
            }
            if !self.public_row().is_empty() {
                info.state
                    .properties
                    .insert("row".into(), self.row.clone().into());
            }
            if self.access == Access::ReadOnly {
                info.state.actions.clear();
            }
        }
        Some(info)
    }
}

impl Component {
    fn listed(&self) -> bool {
        self.component != "separator"
            && (!self.label.is_empty()
                || !self.state.value.is_null()
                || !self.state.actions.is_empty()
                || !self.state.properties.is_empty())
    }

    fn matches(&self, target: &str) -> bool {
        let target = folded_button(target);
        [
            &self.label,
            &self.component,
            &format!("{} > {}", self.section, self.label),
        ]
        .iter()
        .any(|s| !target.is_empty() && folded_button(s) == target)
    }
}

// Window actions and history share the same bounded wait for a controlled
// owner. Each reveal also consumes one attempt, even if it applies immediately.
pub(crate) const OWNER_ATTEMPTS: usize = 100;
pub(crate) const OWNER_POLL: std::time::Duration = std::time::Duration::from_millis(10);

#[derive(Debug)]
struct PendingOwner {
    registration: u64,
    goal: std::rc::Weak<AgentStep>,
    restoring_for: Option<crate::kernel::ChangeSource>,
}

/// Per-window registry. Subscribe to `Change` for commits or `Live` for individual edits.
#[derive(Debug, Default)]
pub struct Agent {
    policy: Option<crate::page::AgentOptions>,
    entries: BTreeMap<u64, Entry>,
    retired: retired::Retired,
    next: u64,
    history: Vec<Change>,
    history_revision: u64,
    page_restore_source: Option<crate::kernel::ChangeSource>,
    restoring_request: Option<(u64, &'static str, Value, crate::kernel::ChangeSource)>,
    cursor: usize,
    capacity: usize,
    calls: tools::CallQueue,
    overlay_host: Option<gpui::WeakEntity<OverlayHost>>,
    awaiting_restore: std::rc::Weak<tools::PendingRestore>,
    awaiting_owner: Option<PendingOwner>,
}

impl AgentStep {
    fn validate(steps: &[Self]) -> Result<(), Failure> {
        let invalid = |step, message: &str| Failure {
            step,
            message: format!("{message}. No step ran."),
        };
        if steps.is_empty() {
            return Err(invalid(0, "Expected at least one step"));
        }
        for (i, step) in steps.iter().enumerate() {
            if step.r#ref.trim().is_empty() || step.action.is_empty() {
                return Err(invalid(i, "Each step needs a ref and an action"));
            }
            if step.args.is_empty()
                && (step.action == "expect"
                    || step
                        .action
                        .strip_prefix("set")
                        .and_then(|s| s.as_bytes().first())
                        .is_some_and(u8::is_ascii_uppercase))
            {
                let need = if step.action == "expect" {
                    "what to check"
                } else {
                    "its value"
                };
                return Err(invalid(
                    i,
                    &format!(
                        r#"{} on {} needs {need}, as "args": [value]"#,
                        step.action,
                        json!(step.r#ref)
                    ),
                ));
            }
        }
        Ok(())
    }
}

impl EventEmitter<Change> for Agent {}
impl EventEmitter<Live> for Agent {}

impl Agent {
    pub(crate) fn for_page(policy: crate::page::AgentOptions) -> Self {
        Self {
            policy: Some(policy),
            ..Self::default()
        }
    }

    pub(crate) fn approval_timeout(&self) -> std::time::Duration {
        self.policy
            .as_ref()
            .map_or(std::time::Duration::ZERO, |policy| policy.timeout)
    }

    // Without a caller check, marked writes still need a decision from the page.
    pub(crate) fn default_allow(&self) -> impl Fn(&Component, &AgentStep) -> bool + use<> {
        let configured = self
            .policy
            .as_ref()
            .is_some_and(|options| options.allow.is_some());
        move |info, _| configured || info.confirm.is_none()
    }

    /// Keep at most this many committed changes. Zero disables retention.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            ..Self::default()
        }
    }

    /// Restricts actions to the foreground of this window's overlay stack.
    /// Controls start on the page. Assign controls inside popups with [`Self::place_in_layer`].
    #[must_use]
    pub fn with_overlay_host(mut self, host: &Entity<OverlayHost>) -> Self {
        self.overlay_host = Some(host.downgrade());
        self
    }

    /// Assigns a control to a mounted popup. Pass None to move it back to the page.
    ///
    /// # Errors
    ///
    /// Returns an error when `target` names no control or more than one, when no
    /// overlay host is set or it was dropped, or when `layer` isn't mounted.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a resolved key always has an entry.
    pub fn place_in_layer(
        &mut self,
        target: &str,
        layer: Option<LayerId>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let key = self.resolve(target)?;
        if let Some(id) = layer {
            let host = self
                .overlay_host
                .as_ref()
                .and_then(|host| host.upgrade())
                .ok_or("No overlay host")?;
            if !host.read(cx).entries().any(|mounted| mounted == id) {
                return Err("Layer is not mounted".into());
            }
        }
        self.entries.get_mut(&key).unwrap().layer = layer;
        cx.notify();
        Ok(())
    }

    fn covered(&self, key: u64, cx: &App) -> bool {
        let entry = &self.entries[&key];
        if entry.info.component != "toast"
            && let Some(top) = self
                .entries
                .values()
                .filter_map(|e| e.dialog_layer.as_ref()?(cx))
                .filter_map(|(order, modal)| modal.then_some(order))
                .max()
            && entry
                .dialog_layer
                .as_ref()
                .and_then(|layer| layer(cx))
                .or_else(|| {
                    // Controls explicitly placed inside the foreground dialog
                    // share its layer. Visibility is checked against each parent.
                    self.ancestors(key)
                        .ok()?
                        .iter()
                        .rev()
                        .find_map(|(parent, _)| {
                            self.entries.get(parent)?.dialog_layer.as_ref()?(cx)
                        })
                })
                .is_none_or(|(order, _)| order < top)
        {
            return true;
        }
        let layer = entry.layer;
        self.overlay_host
            .as_ref()
            .and_then(|host| host.upgrade())
            .map_or(layer.is_some(), |host| {
                let layer = self.entries[&key]
                    .current_layer
                    .as_ref()
                    .and_then(|read| read(&host, cx))
                    .or(layer);
                !host.read(cx).permits_interaction(layer, cx)
            })
    }

    /// Register a view without keeping it alive. Callbacks must read the current
    /// state and route writes through the same validation as user input.
    /// The kinds `password`, `password-input` and `otp-input` are always
    /// private, regardless of ASCII case. Use a public label.
    pub fn bind<T: 'static>(
        &mut self,
        view: &Entity<T>,
        name: (&str, &str),
        access: Access,
        read: impl Fn(&T) -> State + 'static,
        apply: impl Fn(&mut T, &str, &[Value], &mut Context<T>) -> Result<(), String> + 'static,
        cx: &mut Context<Self>,
    ) -> String {
        self.register(
            view,
            (name.0, name.1, ""),
            access,
            move |view| (read(view), None),
            move |view, write, cx| match write {
                Write::Action(action, args) => apply(view, action, args, cx),
                Write::InWindow(step, _, _) => apply(view, &step.action, &step.args, cx),
                Write::Restore(action, value, _) => {
                    apply(view, action, std::slice::from_ref(value), cx)
                }
            },
            cx,
        )
    }

    fn register<T: 'static>(
        &mut self,
        view: &Entity<T>,
        name: (&str, &str, &str),
        access: Access,
        read: impl Fn(&T) -> (State, Option<&str>) + 'static,
        apply: impl Fn(&mut T, Write<'_>, &mut Context<T>) -> Result<(), String> + 'static,
        cx: &mut Context<Self>,
    ) -> String {
        // Credential protection applies before the first read or ref lookup.
        // Keep confirmation and read-only restrictions when masking state.
        let credential = ["password", "password-input", "otp-input"]
            .iter()
            .any(|kind| name.0.eq_ignore_ascii_case(kind));
        let confirm = match &access {
            Access::Confirm(prompt) => Some(prompt.clone()),
            _ => None,
        };
        let read_only = credential && access == Access::ReadOnly;
        let access = if credential && access != Access::Secret {
            Access::Redacted
        } else {
            access
        };
        // Keep the explicit public label for private views. A live name on
        // an ordinary tracked view is part of the target presented for approval.
        let private = access.private();
        let read = move |view: &T| {
            let (mut state, label) = read(view);
            if read_only {
                state.actions.clear();
            }
            (state, label.filter(|_| !private).map(str::to_owned))
        };
        self.next += 1;
        let key = self.next;
        let id = if access == Access::Interactive {
            self.retired.take(name.0, name.1, name.2)
        } else {
            None
        }
        .unwrap_or_else(|| format!("@{key}"));
        let state = if access == Access::Secret {
            State {
                value: json!("[redacted]"),
                ..State::default()
            }
        } else {
            access.expose(read(view.read(cx)).0)
        };
        let info = Component {
            id: id.clone(),
            component: name.0.to_owned(),
            label: name.1.to_owned(),
            section: String::new(),
            off_page: false,
            confirm,
            more: 0,
            state,
        };
        let watch = cx.observe(view, move |this, _, cx| {
            this.record(key, Source::User, "update", cx);
        });
        let release = cx.observe_release(view, move |this, _, cx| {
            if let Some(entry) = this.entries.remove(&key) {
                this.retired.remember(key, entry, this.next);
            }
            cx.notify();
        });
        let reader = view.downgrade();
        let writer = view.downgrade();
        self.entries.insert(
            key,
            Entry {
                entity_id: view.entity_id(),
                row: name.2.to_owned(),
                shown: Default::default(),
                resolve_choice: None,
                choice_marks: None,
                discovery: None,
                committed: info.state.value.clone(),
                writable_edit: false,
                parent: None,
                layer: None,
                current_layer: None,
                dialog_layer: None,
                info,
                access,
                marks: Vec::new(),
                read: Box::new(move |cx| Some(read(reader.upgrade()?.read(cx)))),
                apply: Box::new(move |write, cx| {
                    writer
                        .upgrade()
                        .ok_or("Control was removed")?
                        .update(cx, |v, cx| apply(v, write, cx))
                }),
                requests: None,
                _subscriptions: [watch, release],
            },
        );
        cx.notify();
        id
    }

    /// Name a section and mark a registered control as visible or collapsed.
    pub fn place(&mut self, id: &str, section: &str, visible: bool, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.values_mut().find(|e| e.info.id == id) {
            entry.parent = None;
            entry.info.section = section.to_owned();
            entry.info.off_page = !visible;
            cx.notify();
        }
    }

    /// Link a child to the value that reveals it on a registered page, tab or disclosure.
    /// Reads never change the parent. Actions reveal ancestors from the outside in,
    /// using their advertised setters and the same approval policy as explicit writes.
    /// Calling [`Self::place`] removes the link.
    ///
    /// # Errors
    ///
    /// Returns an error when `child` or `parent` names no control or more than
    /// one, when the parent is private, when the link would make a cycle, or
    /// when an ancestor section was removed.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a resolved key always has an entry.
    pub fn place_behind(
        &mut self,
        child: &str,
        parent: &str,
        value: Value,
        section: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let child = self.resolve(child)?;
        let parent = self.resolve(parent)?;
        if self.entries[&parent].access.private() {
            return Err("A private control cannot expose a section".into());
        }
        if child == parent || self.ancestors(parent)?.iter().any(|(id, _)| *id == child) {
            return Err("A section cannot contain itself".into());
        }
        let entry = self.entries.get_mut(&child).unwrap();
        entry.parent = Some((parent, value));
        entry.info.section = section.to_owned();
        entry.info.off_page = false;
        cx.notify();
        Ok(())
    }

    fn ancestors(&self, mut key: u64) -> Result<Vec<(u64, Value)>, String> {
        let mut result = Vec::new();
        while let Some((parent, value)) =
            &self.entries.get(&key).ok_or("Section was removed")?.parent
        {
            result.push((*parent, value.clone()));
            key = *parent;
        }
        result.reverse();
        Ok(result)
    }

    fn current(&self, key: u64, cx: &App) -> Option<Component> {
        let entry = self.entries.get(&key)?;
        if let Some(layer) = entry.layer {
            let host = self.overlay_host.as_ref()?.upgrade()?;
            if !host.read(cx).entries().any(|id| id == layer) {
                return None;
            }
        }
        let mut info = entry.current(cx)?;
        if self.covered(key, cx) {
            info.off_page = true;
            info.state.actions.clear();
        }
        for (parent, value) in self.ancestors(key).ok()? {
            let entry = self.entries.get(&parent)?;
            if let Some(prompt) = &entry.info.confirm {
                info.confirm = Some(match info.confirm {
                    Some(child) => format!("{prompt}\n{child}"),
                    None => prompt.clone(),
                });
            }
            if entry.info.off_page || !entry.current(cx)?.state.reveals(&value) {
                info.off_page = true;
            }
        }
        if !info.off_page {
            self.entries[&key].shown.set(true);
        }
        Some(info)
    }

    /// Revoke a registration immediately.
    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.entries.retain(|_, e| e.info.id != id);
        self.retired.forget(id);
        cx.notify();
    }

    /// Read active native controls, reporting a count for lists longer than ten items.
    /// Use [`crate::page::PageAgent::snapshot`] for the page limit, retained fields
    /// and summaries of closed sections.
    pub fn snapshot(&self, cx: &App) -> Vec<Component> {
        self.query(&Query::default(), cx)
    }

    /// Search current controls and page through matching items.
    pub fn query(&self, q: &Query, cx: &App) -> Vec<Component> {
        let read = tools::ClosedRead::immediate(self, q, self.default_allow(), cx);
        let within = q.within.as_deref().map(|target| self.resolve(target).ok());
        self.entries
            .keys()
            .filter_map(|&key| {
                if within.is_some_and(|id| id != Some(key)) {
                    return None;
                }
                let info = self.current(key, cx)?;
                if !info.listed() || (info.off_page && (!q.closed || !read.permits(self, key, cx)))
                {
                    return None;
                }
                info.into_query_result(q)
            })
            .collect()
    }

    pub(crate) fn visible_component(&self, id: &str, cx: &App) -> Option<Component> {
        let info = self.current(self.resolve(id).ok()?, cx)?;
        (info.id == id && !info.off_page && info.listed()).then_some(info)
    }

    fn resolve(&self, target: &str) -> Result<u64, String> {
        if let Some((key, _)) = self.entries.iter().find(|(_, e)| e.info.id == target) {
            return Ok(*key);
        }
        if target.starts_with('@') {
            return Err("Unknown ref".into());
        }
        let mut matches = self.entries.iter().filter(|(_, e)| e.info.matches(target));
        let (&key, _) = matches.next().ok_or("Unknown control")?;
        if matches.next().is_some() {
            return Err("Ambiguous control, use its ref".into());
        }
        Ok(key)
    }

    fn record(
        &mut self,
        key: u64,
        source: Source,
        reason: &str,
        cx: &mut Context<Self>,
    ) -> Option<Change> {
        let entry = self.entries.get_mut(&key)?;
        let current = entry.current(cx)?;
        if entry.info.label != current.label {
            entry.info.label = current.label;
            cx.notify();
        }
        let state = current.state;
        let pending = self
            .awaiting_owner
            .as_ref()
            .filter(|owner| owner.registration == key)
            .and_then(|owner| owner.goal.upgrade())
            .filter(|request| {
                source == Source::User
                    && state.action_applied(request, &entry.committed).unwrap_or_else(||
                        matches!(request.args.as_slice(), [expected] if state.accepts(expected))
                    )
            });
        // Once another value wins, even a later edit equal to the requested
        // value belongs to the owner. It can arrive before the next poll.
        if pending.is_none()
            && state.value != entry.info.state.value
            && self
                .awaiting_owner
                .as_ref()
                .is_some_and(|owner| owner.registration == key && owner.restoring_for.is_some())
        {
            self.awaiting_owner = None;
        }
        let restore = self.awaiting_restore.upgrade().filter(|r| {
            source == Source::User
                && r.key == key
                && r.from == self.cursor
                && r.value == state.value
                && !state.editing
        });
        let mut input = self.page_restore_source;
        let (source, reason) = if let Some(restore) = restore {
            self.cursor = restore.to;
            restore.accepted.set(true);
            self.awaiting_restore = Default::default();
            (Source::History, "seek")
        } else if let Some(request) = &pending {
            input = self
                .awaiting_owner
                .take()
                .and_then(|owner| owner.restoring_for);
            let source = if input.is_some() {
                Source::History
            } else {
                Source::Agent
            };
            (source, request.action.as_str())
        } else {
            (source, reason)
        };
        let previous = std::mem::replace(&mut entry.info.state, state);
        let state = &entry.info.state;
        if previous != *state {
            cx.notify();
        }
        let change = |previous| Change {
            registration: key,
            component: entry.info.component.clone(),
            key: state.field(),
            input,
            thumb: None,
            id: entry.info.id.clone(),
            label: entry.info.label.clone(),
            previous: entry.access.observed(previous),
            value: entry.access.observed(state.value.clone()),
            source,
            reason: reason.into(),
            reverted: false,
        };
        if entry.requests.is_none() {
            for field in [
                "open", "query", "expanded", "playing", "page", "pages", "pressed", "checked",
            ] {
                if field == state.field() || field == previous.field() {
                    continue;
                }
                if let (Some(before), Some(after)) =
                    (previous.properties.get(field), state.properties.get(field))
                    && before != after
                {
                    let mut detail = change(before.clone());
                    detail.key = field;
                    detail.value = entry.access.observed(after.clone());
                    cx.emit(observe::Observed(None, detail));
                }
            }
        }
        if previous.value != state.value {
            let step = change(previous.value);
            if entry.requests.is_none() {
                cx.emit(observe::Observed(Some(Observation::Live), step.clone()));
            }
            cx.emit(Live(step));
        }
        // A lock can withdraw the setter before the final drag commit arrives.
        if state.editing {
            entry.writable_edit |= state.setter().is_some();
            return None;
        }
        let finishing_edit = std::mem::take(&mut entry.writable_edit);
        if entry.committed == state.value {
            return None;
        }
        let event = change(std::mem::replace(&mut entry.committed, state.value.clone()));
        if source != Source::History
            && !entry.access.private()
            && self.capacity > 0
            && (state.setter().is_some() || finishing_edit)
        {
            self.awaiting_restore = Default::default();
            self.history_revision += 1;
            self.history.truncate(self.cursor);
            self.history.push(event.clone());
            if self.history.len() > self.capacity {
                let evicted = self.history.remove(0);
                if evicted.reverted
                    && let Some(next) = self
                        .history
                        .iter_mut()
                        .find(|c| c.registration == evicted.registration)
                    && next.previous == evicted.value
                {
                    next.previous = evicted.previous;
                }
            }
            self.cursor = self.history.len();
        }
        if entry.requests.is_none() {
            cx.emit(observe::Observed(
                Some(Observation::Committed),
                event.clone(),
            ));
        }
        cx.emit(event.clone());
        Some(event)
    }

    /// Run steps in order. Confirmation defaults to denial.
    ///
    /// # Errors
    ///
    /// Same as [`Self::act_with`].
    pub fn act(
        &mut self,
        steps: &[AgentStep],
        cx: &mut Context<Self>,
    ) -> Result<Vec<Change>, Failure> {
        self.act_with(steps, self.default_allow(), cx)
    }

    /// Ask the host to approve each write against a freshly read component.
    /// Failed lookups also check approval before suggesting closed controls.
    ///
    /// # Errors
    ///
    /// Returns a [`Failure`] naming the step when a window action is still
    /// running, when a step is malformed (no step runs then), or when a step
    /// fails: an unknown or private control, a failed expectation, a denied or
    /// unavailable action, or a section that won't open. Earlier steps stay applied.
    pub fn act_with(
        &mut self,
        steps: &[AgentStep],
        allow: impl Fn(&Component, &AgentStep) -> bool,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Change>, Failure> {
        self.act_until(steps, allow, || false, cx)
    }

    pub(crate) fn act_until(
        &mut self,
        steps: &[AgentStep],
        allow: impl Fn(&Component, &AgentStep) -> bool,
        aborted: impl Fn() -> bool,
        cx: &mut Context<Self>,
    ) -> Result<Vec<Change>, Failure> {
        AgentStep::validate(steps)?;
        if aborted() {
            return Err(cancelled_step(0, &steps[0]));
        }
        self.calls.check_idle()?;
        let policy = self.policy.clone().unwrap_or_default();
        let mut changes = Vec::new();
        for (step, request) in steps.iter().enumerate() {
            if aborted() {
                return Err(cancelled_step(step, request));
            }
            let result = self
                .execute_now(
                    request,
                    &|_, info, goal| {
                        if aborted() {
                            return Err("Cancelled".into());
                        }
                        policy.check_now(info, goal)?;
                        if aborted() || !allow(info, goal) {
                            return Err("Needs a person".into());
                        }
                        if aborted() {
                            return Err("Cancelled".into());
                        }
                        Ok(())
                    },
                    &mut None,
                    cx,
                )
                .map_err(|message| {
                    if aborted() {
                        cancelled_step(step, request)
                    } else {
                        Failure::action(step, steps.len(), message)
                    }
                })?;
            changes.extend(result.changes);
        }
        Ok(changes)
    }

    fn execute_now(
        &mut self,
        request: &AgentStep,
        allow: &impl Fn(u64, &Component, &AgentStep) -> Result<(), String>,
        warning: &mut Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<Outcome, String> {
        let mut discovery = Discovery::default();
        self.execute(request, allow, None, warning, &mut discovery, cx)
            .map_err(|mut message| {
                if let Some(hint) = discovery.hint {
                    let read = tools::ClosedRead::authorize(
                        self,
                        &Query {
                            closed: true,
                            ..Default::default()
                        },
                        |key, info, goal| allow(key, info, goal).is_ok(),
                        cx,
                    );
                    self.append_closed_hint(&mut message, hint, &read, cx);
                }
                message
            })
    }

    fn execute(
        &mut self,
        request: &AgentStep,
        allow: &impl Fn(u64, &Component, &AgentStep) -> Result<(), String>,
        mut window: Option<&mut gpui::Window>,
        warning: &mut Option<String>,
        discovery: &mut Discovery,
        cx: &mut Context<Self>,
    ) -> Result<Outcome, String> {
        let key = self.resolve_step(request, &mut discovery.hint, cx)?;
        let inspected = discovery.registration;
        if inspected.is_some_and(|original| original != key) {
            return Err("The control changed during option inspection".into());
        }
        let info = self.current(key, cx).ok_or("Control was removed")?;
        if self.entries[&key].access == Access::Secret {
            return Err("Private control".into());
        }
        let private = self.entries[&key].access.private();
        if private && request.action == "expect" {
            return Err(format!(
                "{} is private, so expect can't check it.",
                info.label
            ));
        }
        let checking = request.action == "expect";
        if checking && self.entries[&key].info.off_page {
            return Err("Control is off the page".into());
        }
        if !checking && self.covered(key, cx) {
            return Err(format!(
                "{} ({}) is behind what is open. Finish that or close it first.",
                info.label, info.id
            ));
        }
        if !checking && !info.state.actions.contains(&info.action_alias(request)) {
            return Err(info.unavailable(&request.action));
        }
        let can_wait = window.is_some() || self.page_restore_source.is_some();
        let mut changes = Vec::new();
        for (parent, value) in self.ancestors(key)? {
            let owner = self.current(parent, cx).ok_or("Section was removed")?;
            // A visible field covered by a modal can still be checked, but
            // a check must never open an obscured or host-hidden section.
            let revealed = owner.state.reveals(&value);
            if revealed
                && (!owner.off_page
                    || (checking
                        && self.covered(parent, cx)
                        && !self.entries[&parent].info.off_page))
            {
                continue;
            }
            if owner.off_page {
                return Err("Section is unavailable".into());
            }
            let setter = owner
                .state
                .reveal_action()
                .ok_or("Cannot open this section")?;
            let open = AgentStep {
                r#ref: owner.id.clone(),
                action: setter.into(),
                args: vec![value.clone()],
            };
            let (change, pending) =
                self.write_step(parent, &owner, &open, allow, window.as_deref_mut(), cx)?;
            changes.extend(change);
            if can_wait
                || !self
                    .current(parent, cx)
                    .is_some_and(|c| c.state.reveals(&value))
            {
                if !can_wait {
                    return Err("Section did not open".into());
                }
                return Ok(Outcome {
                    info: owner,
                    changes,
                    pending,
                    goal: open,
                    deferred: true,
                });
            }
        }
        let current = self.current(key, cx).ok_or("Control was removed")?;
        if current.off_page && !(checking && self.covered(key, cx)) {
            return Err("Control is off the page".into());
        }
        let mut normalized;
        let request = if !private
            && matches!(request.action.as_str(), "setValue" | "expect")
            && let Some(resolve) = &self.entries[&key].resolve_choice
            && let [value] = request.args.as_slice()
            && (value.is_object() || value.is_array())
        {
            normalized = request.clone();
            normalized.args[0] = match value {
                Value::Array(_)
                    if current.component == "token-input" && request.action == "expect" =>
                {
                    resolve(value, cx)?
                }
                Value::Array(items) => Value::Array(
                    items
                        .iter()
                        .map(|item| resolve(item, cx))
                        .collect::<Result<_, _>>()?,
                ),
                other => resolve(other, cx)?,
            };
            &normalized
        } else {
            request
        };
        if checking {
            current.check_expectation(&request.args)?;
            return Ok(Outcome {
                info: current,
                changes,
                pending: None,
                goal: request.clone(),
                deferred: false,
            });
        }
        if inspected.is_none()
            && let Some((normalize, begin)) = self.entries[&key].discovery_for(&request.action, cx)
        {
            let Some(window) = window.as_deref_mut() else {
                return Err(
                    "Use call_in to check the list's options before changing its selection".into(),
                );
            };
            let preflight = normalize(request, cx);
            allow(key, &current, &preflight)?;
            discovery.registration = Some(key);
            discovery.finish = Some(
                crate::kernel::Cause {
                    source: Some(crate::kernel::ChangeSource::Agent),
                    acting_for: None,
                }
                .run(|| begin(window, cx))?,
            );
            return Ok(Outcome {
                info: current,
                changes,
                pending: None,
                goal: request.clone(),
                deferred: true,
            });
        }
        let goal = current.prepare(request)?;
        if current.component == "tabs"
            && goal.action == "setValue"
            && !current.state.items.is_empty()
            && let [value] = goal.args.as_slice()
            && !(0..current.state.items.len()).any(|i| current.state.choice_key(i) == *value)
        {
            let message = format!(
                "No item {value} in {} ({}). Its items: {}.",
                current.label,
                current.id,
                current.state.items.join(", ")
            );
            discovery.hint = Some(targets::ClosedHint::Missing);
            return Err(message);
        }
        if current.component == "number-input"
            && goal.action == "setValue"
            && let [value] = goal.args.as_slice()
            && let Some(target) = value.as_f64()
            && let Some(max) = current.state.properties.get("max").and_then(Value::as_f64)
            && current
                .state
                .properties
                .get("min")
                .is_none_or(Value::is_null)
            && target > max
        {
            return Err(format!(
                "setValue on {} ({}) takes a number of {max} or less, not {target}.",
                current.label, current.id
            ));
        }
        *warning = current.state.choice_warning(request, &goal);
        let request = goal;
        let (change, pending) = self.write_step(key, &current, &request, allow, window, cx)?;
        changes.extend(change);
        if !can_wait && !self.applied(&current, &request, cx)? {
            return Err("The owner did not apply the requested value".into());
        }
        Ok(Outcome {
            info: current,
            changes,
            pending,
            goal: request,
            deferred: false,
        })
    }

    fn applied(&self, before: &Component, request: &AgentStep, cx: &App) -> Result<bool, String> {
        let Some(after) = self
            .resolve(&before.id)
            .ok()
            .and_then(|key| self.current(key, cx))
        else {
            return Ok(true);
        };
        if self
            .resolve(&before.id)
            .ok()
            .is_some_and(|key| self.entries[&key].access.private())
            && !matches!(
                request.action.as_str(),
                "setVisible" | "open" | "close" | "setOpen"
            )
        {
            return Ok(true);
        }
        if let Some(applied) = after.state.action_applied(request, &before.state.value) {
            return Ok(applied);
        }
        let [expected] = request.args.as_slice() else {
            return Ok(true);
        };
        let field = match request.action.as_str() {
            "setValue" => "value",
            "setChecked" => "checked",
            "setPressed" => "pressed",
            "setOpen" => "open",
            "setVisible" => "visible",
            "setPage" => "page",
            "setQuery" if before.component == "command" => "query",
            "setPages" if before.component == "command" => "pages",
            _ => return Ok(true),
        };
        let sorted;
        let expected = if before.component == "token-input"
            && expected.is_array()
            && let Some(resolve) = &self.entries[&self.resolve(&before.id)?].resolve_choice
        {
            sorted = resolve(expected, cx)?;
            &sorted
        } else if before.component == "slider"
            && let Value::Array(items) = expected
            && items.iter().all(Value::is_number)
        {
            let mut goals = items.clone();
            goals.sort_by(|a, b| a.as_f64().unwrap().total_cmp(&b.as_f64().unwrap()));
            sorted = Value::Array(goals);
            &sorted
        } else {
            expected
        };
        let (previous, actual) = if field == "value" {
            if after.state.accepts(expected) {
                return Ok(true);
            }
            (&before.state.value, &after.state.value)
        } else if let (Some(previous), Some(actual)) = (
            before.state.properties.get(field),
            after.state.properties.get(field),
        ) {
            (previous, actual)
        } else {
            return Ok(true);
        };
        if actual == expected || (field == "checked" && mixed(actual) && mixed(expected)) {
            return Ok(true);
        }
        if previous == actual {
            return Ok(false);
        }
        let mismatch = |a: &Value, b: &Value| matches!((a.as_f64(), b.as_f64()), (Some(a), Some(b)) if (a-b).abs() > 1e-9 * b.abs().max(1.));
        if mismatch(actual, expected)
            || matches!((actual.as_array(),expected.as_array()),(Some(a),Some(b)) if a.len()==b.len() && a.iter().zip(b).any(|(v,e)| mismatch(v,e)))
        {
            return Err(format!(
                "{} applied a different numeric value",
                request.action
            ));
        }
        Ok(true)
    }

    fn write_step(
        &mut self,
        key: u64,
        info: &Component,
        request: &AgentStep,
        allow: &impl Fn(u64, &Component, &AgentStep) -> Result<(), String>,
        window: Option<&mut gpui::Window>,
        cx: &mut Context<Self>,
    ) -> Result<(Option<Change>, Option<Completion>), String> {
        if !info.state.actions.contains(&request.action.as_str()) {
            return Err(info.unavailable(&request.action));
        }
        if self.covered(key, cx) {
            return Err("This control is behind what is open".into());
        }
        let entry = &self.entries[&key];
        let private = entry.access.private();
        let guarded = entry.guarded(info, request, cx);
        allow(key, &guarded, request)?;
        self.entries[&key].check_replacement(request, cx)?;
        let mut pending = None;
        let write = match window {
            Some(window) => Write::InWindow(request, window, &mut pending),
            None => Write::Action(&request.action, &request.args),
        };
        let caller = crate::kernel::Cause::current();
        crate::kernel::Cause {
            source: Some(crate::kernel::ChangeSource::Agent),
            acting_for: self.page_restore_source.or(caller.acting_for),
        }
        .run(|| (self.entries[&key].apply)(write, cx))
        .or_else(|error| {
            if private
                && info.component == "number-input"
                && request.args.is_empty()
                && matches!(request.action.as_str(), "increment" | "decrement")
                && let Some((live, _)) = (self.entries[&key].read)(cx)
                && let Some(value) = live.value.as_f64()
                && live
                    .properties
                    .get(if request.action == "increment" {
                        "max"
                    } else {
                        "min"
                    })
                    .and_then(Value::as_f64)
                    == Some(value)
            {
                return Ok(());
            }
            Err(error)
        })
        .map_err(|error| {
            if private {
                if request.action == "setValue" && info.component == "number-input" {
                    return format!(
                        "The commit of {} ({}) failed: [redacted]",
                        info.label, info.id
                    );
                }
                return format!("{} on {} failed: [redacted]", request.action, info.label);
            }
            let status = match request.action.as_str() {
                "setChecked" | "clear" | "close" => "didn't take",
                "open" if info.component == "accordion" => "changed nothing",
                _ => return error,
            };
            let current = if request.action == "close" {
                info.state
                    .properties
                    .get("open")
                    .unwrap_or(&info.state.value)
            } else {
                &info.state.value
            };
            format!(
                "{} on {} ({}) {status}: it is still {current}.",
                request.action, info.label, info.id
            )
        })?;
        if private && let Some(task) = pending.take() {
            pending = Some(cx.spawn(async move |_, _| {
                task.await.map_err(|_| "Action failed: [redacted]".into())
            }));
        }
        Ok((
            self.record(
                key,
                if self.page_restore_source.is_some() {
                    Source::History
                } else {
                    Source::Agent
                },
                &request.action,
                cx,
            ),
            pending,
        ))
    }

    /// Entries and the number currently applied.
    #[must_use]
    pub fn history(&self) -> (&[Change], usize) {
        (&self.history, self.cursor)
    }

    fn check_restore_idle(&self) -> Result<(), String> {
        if self.awaiting_restore.upgrade().is_some() {
            return Err("History restoration is in progress".into());
        }
        self.calls.check_idle().map_err(|failure| failure.message)
    }

    /// Restore changes through their original setters. Stops on a missing,
    /// hidden, guarded, stale or non-writable control. Only successful steps move the cursor.
    ///
    /// # Errors
    ///
    /// Returns an error when a window action is in progress, when `to` is past
    /// the end of the history, or when a control can't be restored.
    pub fn seek(&mut self, to: usize, cx: &mut Context<Self>) -> Result<(), String> {
        self.check_restore_idle()?;
        self.restore_next(to, false, cx).map(|_| ())
    }

    fn value_before(&self, index: usize) -> &Value {
        let change = &self.history[index];
        let mut previous = &change.previous;
        for earlier in self.history[..index]
            .iter()
            .rev()
            .filter(|c| c.registration == change.registration)
        {
            if !earlier.reverted || &earlier.value != previous {
                break;
            }
            previous = &earlier.previous;
        }
        previous
    }

    /// Remove one source's applied edits, keeping later edits by other sources.
    /// Returns the refs and reasons for controls that could not be restored.
    /// Failed controls keep all their entries. The history cursor stays in place.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: each applied entry is among its own
    /// control's edits.
    pub fn undo_source(&mut self, source: Source, cx: &mut Context<Self>) -> Vec<(String, String)> {
        if let Err(reason) = self.check_restore_idle() {
            return vec![(String::new(), reason)];
        }
        let mut touched = std::collections::BTreeSet::new();
        let mut failures = Vec::new();
        for index in (0..self.cursor).rev() {
            let change = &self.history[index];
            if change.source != source || change.reverted || !touched.insert(change.registration) {
                continue;
            }
            let id = change.id.clone();
            let registration = change.registration;
            let edits = self.history[..self.cursor]
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, e)| e.registration == registration && !e.reverted);
            let current = &edits.clone().next().unwrap().1.value;
            let mut desired = current;
            for (i, edit) in edits {
                if &edit.value != desired || edit.source != source {
                    break;
                }
                desired = self.value_before(i);
            }
            match self.restore_value(change, current, desired, false, cx) {
                Ok(key) => {
                    for edit in &mut self.history[..self.cursor] {
                        if edit.registration == registration && edit.source == source {
                            edit.reverted = true;
                        }
                    }
                    self.record(key, Source::History, "undoSource", cx);
                    cx.notify();
                }
                Err(reason) => failures.push((id, reason)),
            }
        }
        failures
    }

    /// Forget applied and future entries without updating any control.
    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.awaiting_restore = Default::default();
        self.history_revision += 1;
        self.history.clear();
        self.cursor = 0;
        cx.notify();
    }

    fn restore_value(
        &self,
        change: &Change,
        before: &Value,
        after: &Value,
        wait: bool,
        cx: &mut App,
    ) -> Result<u64, String> {
        let id = change.id.as_str();
        let key = change.registration;
        let entry = self
            .entries
            .get(&key)
            .ok_or("The original control was removed")?;
        let info = self.current(key, cx).ok_or("Control was removed")?;
        if info.off_page {
            return Err("Cannot restore this change".into());
        }
        let state = &info.state;
        let (action, _) = state.setter().ok_or("Cannot restore this change")?;
        let restore = AgentStep {
            r#ref: id.into(),
            action: action.into(),
            args: vec![after.clone()],
        };
        if entry.discovery_for(action, cx).is_some()
            || entry.guarded(&info, &restore, cx).confirm.is_some()
        {
            return Err("Cannot restore this change".into());
        }
        if entry.access != Access::Interactive || state.editing || *before != state.value {
            return Err("Cannot restore this change".into());
        }
        if before == after {
            return Ok(key);
        }
        let mut cause = crate::kernel::Cause::current();
        cause
            .source
            .get_or_insert(crate::kernel::ChangeSource::Programmatic);
        let applied = cause.run(|| (entry.apply)(Write::Restore(action, after, wait), cx));
        if wait
            && applied.is_ok()
            && entry
                .current(cx)
                .is_some_and(|info| info.state.value == *before)
        {
            return Ok(key);
        }
        if applied.is_err()
            || entry
                .current(cx)
                .is_none_or(|info| info.state.value != *after)
        {
            if entry
                .current(cx)
                .is_some_and(|info| info.state.value != *before)
            {
                cause.run(|| (entry.apply)(Write::Restore(action, before, wait), cx))?;
                if entry
                    .current(cx)
                    .is_none_or(|info| info.state.value != *before)
                {
                    return Err("The control could not restore either value".into());
                }
            }
            return Err(applied
                .err()
                .unwrap_or_else(|| "Restore was rejected".into()));
        }
        Ok(key)
    }
}

/// A native view that can expose its current state and validated actions.
pub trait Control: Sized + 'static {
    /// Stable component kind and current accessible label. Notify the entity
    /// when its label changes. Private registrations keep their initial public label.
    fn name(&self) -> (&str, &str);
    /// Return only values suitable for the host's agent.
    fn inspect(&self) -> State;
    /// Subscribe to accepted requests when they differ from applied state changes.
    /// Returning None selects the registry's ordinary value observation.
    fn observe_requests(
        _view: &Entity<Self>,
        _notify: impl FnMut(RequestedChange, &mut App) + 'static,
        _cx: &mut App,
    ) -> Option<Subscription> {
        None
    }
    /// Native dialog order and whether this layer blocks the page.
    #[doc(hidden)]
    fn dialog_layer(&self) -> Option<(u32, bool)> {
        None
    }

    /// A dynamically mounted popup may supply its own current layer within this host.
    fn current_layer(&self, _host: &Entity<OverlayHost>) -> Option<LayerId> {
        None
    }

    /// Resolve an application value to its public key before approval and comparison.
    ///
    /// # Errors
    ///
    /// Implementations return a message for the agent when the value matches no
    /// choice. The default never fails.
    fn resolve_choice(&self, value: &Value) -> Result<Value, String> {
        Ok(value.clone())
    }
    /// Item confirmations supplied by the current native registrations.
    #[doc(hidden)]
    fn choice_marks(&self, _cx: &App) -> Vec<(Value, String)> {
        Vec::new()
    }

    /// Whether the item registrations require a temporary inspection.
    #[doc(hidden)]
    fn wants_choice_discovery(&self) -> bool {
        false
    }

    /// Canonicalize arguments whose types are known before inspecting the list.
    #[doc(hidden)]
    fn normalize_choice_discovery(&self, step: &AgentStep) -> AgentStep {
        step.clone()
    }

    /// Opens a native list for inspection and returns its cleanup operation.
    #[doc(hidden)]
    fn begin_choice_discovery(
        &self,
        _window: &mut gpui::Window,
        _cx: &mut App,
    ) -> Result<ChoiceDiscovery, String> {
        Err("This control cannot inspect its choices".into())
    }

    /// Run one advertised action.
    ///
    /// # Errors
    ///
    /// Implementations return a message for the agent when the action is
    /// unknown, its arguments are invalid, or the control rejects it.
    fn apply(&mut self, action: &str, args: &[Value], cx: &mut Context<Self>)
    -> Result<(), String>;

    /// Run an action with access to its native window. Return a task when later
    /// steps must wait for the action to finish.
    ///
    /// # Errors
    ///
    /// Same as [`Self::apply`], which the default calls.
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        _window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        self.apply(action, args, cx)?;
        Ok(None)
    }

    /// Request a historical value when the caller can wait for the owner to accept it.
    ///
    /// # Errors
    ///
    /// Same as [`Self::restore`], which the default calls.
    fn request_restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        self.restore(value, cx)
    }

    /// Restore a previously committed value, including values reached by fine steps.
    ///
    /// # Errors
    ///
    /// Same as [`Self::apply`]. The default applies `setValue`.
    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        self.apply("setValue", std::slice::from_ref(value), cx)
    }
}

impl Agent {
    /// Connect an SDK control to the registry until the control is dropped.
    pub fn track<T: Control>(
        &mut self,
        view: &Entity<T>,
        access: Access,
        cx: &mut Context<Self>,
    ) -> String {
        self.track_in_row(view, access, "", cx)
    }

    /// Register a control with the visible row text that distinguishes repeated labels.
    /// A remounted public control with the same kind, name and row reuses its retired ref.
    /// Use [`Self::remove`] to revoke the ref and discard its saved value.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: registering always adds an entry.
    pub fn track_in_row<T: Control>(
        &mut self,
        view: &Entity<T>,
        access: Access,
        row: &str,
        cx: &mut Context<Self>,
    ) -> String {
        let (kind, label) = view.read(cx).name();
        let name = (kind.to_owned(), label.to_owned());
        let id = self.register(
            view,
            (&name.0, &name.1, row),
            access,
            |view| (view.inspect(), Some(view.name().1)),
            |view, write, cx| match write {
                Write::Action(action, args) => view.apply(action, args, cx),
                Write::InWindow(step, window, pending) => {
                    *pending = view.apply_in(&step.action, &step.args, window, cx)?;
                    Ok(())
                }
                Write::Restore("setValue", value, true) => view.request_restore(value, cx),
                Write::Restore("setValue", value, false) => view.restore(value, cx),
                Write::Restore(action, value, _) => {
                    view.apply(action, std::slice::from_ref(value), cx)
                }
            },
            cx,
        );
        let requests = Self::observe_control(view, self.next, cx);
        self.entries.get_mut(&self.next).unwrap().requests = requests;
        let owner = view.downgrade();
        if name.0 == "dialog" || name.0 == "drawer" {
            self.entries.get_mut(&self.next).unwrap().dialog_layer =
                Some(Box::new(move |cx| owner.upgrade()?.read(cx).dialog_layer()));
        } else if name.0 == "popup" {
            self.entries.get_mut(&self.next).unwrap().current_layer =
                Some(Box::new(move |host, cx| {
                    owner.upgrade()?.read(cx).current_layer(host)
                }));
        }
        let weak = view.downgrade();
        self.entries.get_mut(&self.next).unwrap().resolve_choice =
            Some(Box::new(move |value, app| {
                weak.upgrade()
                    .ok_or("Control was removed")?
                    .read(app)
                    .resolve_choice(value)
            }));
        let weak = view.downgrade();
        let entry = self.entries.get_mut(&self.next).unwrap();
        entry.choice_marks = Some(Box::new(move |cx| {
            weak.upgrade()
                .map_or_else(Vec::new, |view| view.read(cx).choice_marks(cx))
        }));
        let reader = view.downgrade();
        let opener = view.downgrade();
        let normalizer = view.downgrade();
        entry.discovery = Some((
            Box::new(move |cx| {
                reader
                    .upgrade()
                    .is_some_and(|view| view.read(cx).wants_choice_discovery())
            }),
            Box::new(move |step, cx| {
                normalizer.upgrade().map_or_else(
                    || step.clone(),
                    |view| view.read(cx).normalize_choice_discovery(step),
                )
            }),
            Box::new(move |window, cx| {
                let view = opener.upgrade().ok_or("Control was removed")?;
                view.update(cx, |view, cx| view.begin_choice_discovery(window, cx))
            }),
        ));
        id
    }
}

pub(crate) fn item_index(items: &[crate::navigation::Item], arg: &Value) -> Result<usize, String> {
    if let Some(label) = arg.as_str() {
        let mut matches = items
            .iter()
            .enumerate()
            .filter(|(_, i)| !i.disabled && crate::fold(&i.label) == crate::fold(label));
        if let Some((index, _)) = matches.next()
            && matches.next().is_none()
        {
            return Ok(index);
        }
    } else if let Some(i) = arg.as_u64().and_then(|i| usize::try_from(i).ok())
        && items.get(i).is_some_and(|v| !v.disabled)
    {
        return Ok(i);
    }
    Err("Expected an enabled item index or unique label".into())
}

impl Agent {
    pub(crate) fn registration(&self, id: &str) -> Option<(gpui::EntityId, bool)> {
        let entry = self.entries.values().find(|entry| entry.info.id == id)?;
        Some((entry.entity_id, entry.access.private()))
    }

    pub(crate) fn observation_target(
        &self,
        change: &Change,
        within: Option<&str>,
    ) -> Option<(gpui::EntityId, &str)> {
        // A public ref may already have been reused by another entity.
        let entry = self.entries.get(&change.registration)?;
        if let Some(path) = within {
            let section = &entry.info.section;
            if section != path
                && !section
                    .strip_prefix(path)
                    .is_some_and(|rest| rest.starts_with(" > "))
            {
                return None;
            }
        }
        Some((entry.entity_id, entry.public_row()))
    }
    pub(crate) fn restore_registration(&self, target: &str) -> Option<u64> {
        self.resolve(target).ok()
    }
    pub(crate) fn reserve_restore(&self) -> tools::Ticket {
        self.calls.reserve()
    }
}
