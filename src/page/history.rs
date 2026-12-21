use super::{
    AgentStep, App, AppContext, ChangeSource, Entity, Observation, PageAgent, Step, Subscription,
    Value, observe_changes,
};
use gpui::Context;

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
#[derive(Debug, Clone, PartialEq)]
pub struct StagedChange {
    /// Target label or ref.
    pub r#ref: String,
    /// Defaults to value.
    pub key: Option<String>,
    /// Proposed value.
    pub value: Value,
}
/// A proposal accepted by its target.
#[derive(Debug, Clone, PartialEq)]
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
/// A reversible preview on the real controls.
#[derive(Debug)]
pub struct StagedChanges {
    agent: PageAgent,
    /// Only changes accepted by their owners.
    pub applied: Vec<AppliedChange>,
    reverted: bool,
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
        .is_some_and(|(_, _, secret)| secret)
}
/// Apply proposals independently, skipping unavailable actions and missing controls.
#[doc(alias = "stageChanges")]
pub fn stage_changes(agent: &PageAgent, changes: &[StagedChange], cx: &mut App) -> StagedChanges {
    let mut applied = Vec::new();
    let components = agent.snapshot(cx);
    for change in changes {
        let Some(c) = components
            .iter()
            .find(|c| c.r#ref == change.r#ref)
            .or_else(|| components.iter().find(|c| c.label == change.r#ref))
        else {
            continue;
        };
        let key = change.key.as_deref().unwrap_or("value");
        let action = setter(key);
        if c.actions.contains(&action.as_str())
            && agent
                .act(
                    &[AgentStep {
                        r#ref: c.r#ref.clone(),
                        action,
                        args: vec![change.value.clone()],
                    }],
                    cx,
                )
                .is_ok()
        {
            applied.push(AppliedChange {
                r#ref: c.r#ref.clone(),
                key: key.into(),
                before: c.state.get(key).cloned().unwrap_or_default(),
                value: change.value.clone(),
            });
        }
    }
    StagedChanges {
        agent: agent.clone(),
        applied,
        reverted: false,
    }
}
impl StagedChanges {
    /// Restore accepted changes once, newest first. Returns failed restorations.
    pub fn revert(&mut self, cx: &mut App) -> Vec<AppliedChange> {
        if std::mem::replace(&mut self.reverted, true) {
            return Vec::new();
        }
        self.applied
            .iter()
            .rev()
            .filter(|c| {
                (c.before == "[redacted]" && secret(&self.agent, &c.r#ref, cx))
                    || self
                        .agent
                        .act(
                            &[AgentStep {
                                r#ref: c.r#ref.clone(),
                                action: setter(&c.key),
                                args: vec![c.before.clone()],
                            }],
                            cx,
                        )
                        .is_err()
            })
            .cloned()
            .collect()
    }
}

/// A page timeline. Use GPUI entity observation for subscriptions.
pub struct History {
    agent: PageAgent,
    entries: Vec<HistoryEntry>,
    count: u64,
    position: usize,
    subscription: Option<Subscription>,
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
    /// Stop recording.
    pub fn destroy(&mut self) {
        self.subscription = None;
    }
    /// Forget the timeline without writing to controls.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.position = 0;
        cx.notify();
    }
    /// Restore each affected key once. A wholly refused seek preserves the cursor.
    pub fn seek(&mut self, to: usize, cx: &mut Context<Self>) -> Vec<StagedChange> {
        let to = to.min(self.entries.len());
        let from = self.position;
        if from == to {
            return Vec::new();
        }
        let mut touched: Vec<_> = (from.min(to)..from.max(to)).collect();
        if to < from {
            touched.reverse();
        }
        self.restore(to, None, touched, cx)
    }
    /// Undo one source's applied changes, retaining later edits by others.
    pub fn undo_source(
        &mut self,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> Vec<StagedChange> {
        let touched = (0..self.position)
            .rev()
            .filter(|&i| !self.entries[i].reverted && self.entries[i].source == source)
            .collect();
        self.restore(self.position, Some(source), touched, cx)
    }
    fn restore(
        &mut self,
        to: usize,
        undo: Option<ChangeSource>,
        touched: Vec<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<StagedChange> {
        let mut seen = std::collections::BTreeSet::new();
        let mut failed = Vec::new();
        for index in touched {
            let entry = &self.entries[index];
            let id = entry.r#ref.clone();
            let key = entry.key.clone();
            if !seen.insert((id.clone(), key.clone())) {
                continue;
            }
            let matches = |e: &HistoryEntry| e.r#ref == id && e.key == key;
            let mut value = None;
            let mut redacted = false;
            for (i, e) in self.entries.iter().enumerate().filter(|(_, e)| matches(e)) {
                value.get_or_insert(&e.previous);
                redacted |= e.redacted;
                if i < to && !e.reverted && Some(e.source) != undo {
                    value = Some(&e.value);
                }
            }
            let value = value.cloned().unwrap_or_default();
            let step = Step {
                target: id.clone(),
                action: setter(&key),
                args: vec![value.clone()],
            };
            let done = !redacted
                && self.agent.0.update(cx, |a, cx| a.restore_page(step, cx))
                && self
                    .agent
                    .snapshot(cx)
                    .iter()
                    .any(|c| c.r#ref == id && c.state.get(&key) == Some(&value));
            if !done {
                failed.push(StagedChange {
                    r#ref: id,
                    key: Some(key),
                    value,
                });
            } else if let Some(source) = undo {
                for e in &mut self.entries[..to] {
                    if matches(e) && e.source == source {
                        e.reverted = true;
                    }
                }
            }
        }
        if failed.len() < seen.len() {
            self.position = to;
            cx.notify();
        }
        failed
    }
}
