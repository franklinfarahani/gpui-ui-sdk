//! Native handling for the private controls in upstream core's page/agent.
//! Use [`Access::Redacted`] for writes without exposing values or [`Access::Secret`] for no access.
use super::{Access, Agent, AgentStep, Entry, State};
use crate::text::PasswordEditor;
use gpui::{App, Context, Entity};
use serde_json::{Value, json};

impl Access {
    pub(super) fn private(&self) -> bool {
        matches!(self, Self::Secret | Self::Redacted)
    }

    // A snapshot can indicate whether a private field is filled. An observer
    // gets the same placeholder on both sides of every transition.
    pub(super) fn observed(&self, value: Value) -> Value {
        if self.private() {
            json!("[redacted]")
        } else {
            value
        }
    }

    pub(super) fn expose(&self, mut state: State) -> State {
        if *self == Self::Redacted {
            state.value = match &state.value {
                Value::String(text) if text.is_empty() => json!(""),
                Value::Null => Value::Null,
                _ => json!("[redacted]"),
            };
            state.items.clear();
            state.choice_labels = None;
            state.properties.retain(|key, value| {
                matches!(
                    key.as_str(),
                    "open" | "visible" | "disabled" | "readOnly" | "multiple"
                ) && value.is_boolean()
            });
        }
        state
    }
}

impl Entry {
    // Never use a secret group's prior selection to decide whether to allow
    // replacement. Check every member again after the host has approved it.
    pub(super) fn check_replacement(&self, step: &AgentStep, cx: &App) -> Result<(), String> {
        if step.action != "setValue"
            || !matches!(
                self.info.component.as_str(),
                "checkbox-group" | "toggle-group"
            )
        {
            return Ok(());
        }
        let Some(next) = step.args.first().and_then(Value::as_array) else {
            return Ok(());
        };
        let (live, _) = (self.read)(cx).ok_or("Control was removed")?;
        let disabled = live
            .properties
            .get("disabledItems")
            .and_then(Value::as_array);
        let locked = self.info.component == "toggle-group"
            && live.properties.get("multiple") == Some(&Value::Bool(false))
            && live.properties.get("deselectable") == Some(&Value::Bool(false));
        if self.access.private() && disabled.is_some_and(|keys| !keys.is_empty()) {
            return Err(format!("{} has a disabled item.", self.info.label));
        }
        if locked && next.is_empty() && (self.access.private() || !live.is_empty()) {
            return Err(format!("{} keeps one toggle pressed.", self.info.label));
        }
        if let Some(keys) = disabled
            && let Some(held) = live.value.as_array()
            && let Some(key) = keys
                .iter()
                .find(|key| held.contains(key) != next.contains(key))
        {
            return Err(format!("{key} is disabled now."));
        }
        Ok(())
    }
}

impl Agent {
    /// Opt into writes to a mounted password editor. Only visibility and whether
    /// the field is filled are public. Use [`Self::track_password`] for observation alone.
    pub fn track_editable_password(
        &mut self,
        view: &Entity<PasswordEditor>,
        label: &str,
        cx: &mut Context<Self>,
    ) -> String {
        let id = self.bind(
            view,
            ("password-input", label),
            Access::Redacted,
            |field| {
                let mut state = State {
                    value: json!(if field.value().is_empty() {
                        ""
                    } else {
                        "[redacted]"
                    }),
                    ..Default::default()
                };
                state
                    .properties
                    .insert("visible".into(), json!(field.is_revealed()));
                if !field.disabled() {
                    state.actions.extend(["setVisible", "toggleVisible"]);
                    if field.editable() && !field.is_composing() {
                        state.actions.extend(["setValue", "clear"]);
                    }
                }
                state
            },
            |field, action, args, cx| {
                match (action, args) {
                    ("toggleVisible", []) if !field.disabled() => {
                        field.set_revealed(!field.is_revealed(), cx)
                    }
                    ("setVisible", [Value::Bool(visible)]) if !field.disabled() => {
                        field.set_revealed(*visible, cx)
                    }
                    ("setValue", [Value::String(value)])
                        if field.editable() && !field.is_composing() =>
                    {
                        field.set_value(value.clone(), cx)
                    }
                    ("clear", []) if field.editable() && !field.is_composing() => {
                        field.set_value("", cx)
                    }
                    _ => return Err("Invalid password edit".into()),
                }
                Ok(())
            },
            cx,
        );
        self.observe_password(view, cx);
        id
    }
}
