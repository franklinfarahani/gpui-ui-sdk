//! Native counterpart of the internal development hook. A logger can subscribe
//! to the versioned target and retain or filter events without a JS global.
//! This module and its call sites are absent from release builds.

use super::super::{ChangeReason, ChangeSource};
use serde_json::{Value, json};

pub(crate) use super::super::history::LATE_VALUE_WAIT as CONTROLLED_WAIT;

pub(crate) fn warn_open_unchanged(
    component: &str,
    id: &str,
    open: bool,
    reason: ChangeReason,
    source: ChangeSource,
) {
    let action = if open { "open" } else { "close" };
    let source = format!("{source:?}").to_lowercase();
    super::warn(
        format_args!(
            "asked to {action} (`{}`, `{source}`), and `open` stayed {}. \
             Update it in `on_open_change`, right away even when a save or navigation follows, \
             or call `details.cancel()` there to refuse.",
            reason.as_str(),
            !open
        ),
        Some((component, Some(id))),
    );
}

pub(crate) fn emit(event: Value) {
    if !super::enabled() {
        return;
    }
    log::debug!(target: "ui-sdk.devtools@1", "{event}");
    #[cfg(test)]
    EVENTS.with_borrow_mut(|events| {
        if events.len() == 500 {
            events.pop_front();
        }
        events.push_back(event);
    });
}

#[cfg(test)]
thread_local! {
    static EVENTS: std::cell::RefCell<std::collections::VecDeque<Value>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

#[cfg(test)]
pub(crate) fn take(component: &str) -> Vec<Value> {
    EVENTS
        .take()
        .into_iter()
        .filter(|event| event["component"] == component)
        .collect()
}

pub(crate) fn instance(component: &str, id: &str, action: &str, controlled: &[&str]) {
    emit(
        json!({"type":"instance", "component":component, "id":id, "action":action, "controlled":controlled}),
    );
}

pub(crate) struct Write<'a> {
    pub component: &'a str,
    pub id: &'a str,
    pub key: &'a str,
    pub reason: ChangeReason,
    pub source: ChangeSource,
}

impl Write<'_> {
    pub(crate) fn trace(&self, debug: bool, value: &Value) {
        if debug && super::enabled() {
            let display = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let text = match value {
                Value::Array(values) => values.iter().map(display).collect::<Vec<_>>().join(","),
                other => display(other),
            };
            eprintln!(
                "[ui-sdk] {}#{} {}: {text} ({}, {})",
                self.component,
                self.id,
                self.key,
                self.reason.as_str(),
                format!("{:?}", self.source).to_lowercase()
            );
        }
    }

    fn event(&self, value: Value, kind: &str) -> Value {
        json!({"type":kind, "component":self.component, "id":self.id, "key":self.key,
            "value":value, "reason":self.reason.as_str(), "source":format!("{:?}", self.source).to_lowercase()})
    }

    pub(crate) fn change(&self, value: Value, canceled: bool, controlled: bool) {
        let mut event = self.event(value, "change");
        event["canceled"] = canceled.into();
        event["controlled"] = controlled.into();
        emit(event);
    }

    pub(crate) fn commit(&self, value: Value) {
        emit(self.event(value, "commit"));
    }
}
