//! The agent edits free text even when a suggestion has a different key.
use super::*;
use crate::agent::{Control, State};
use serde_json::{Value, json};

#[derive(Debug, PartialEq)]
pub(super) struct Snapshot {
    text: SharedString,
    open: bool,
    disabled: bool,
    read_only: bool,
}

impl Snapshot {
    pub(super) fn read(combo: &Combobox) -> Self {
        Self {
            text: combo.input_value(),
            open: combo.is_open(),
            disabled: combo.is_disabled(),
            read_only: combo.read_only(),
        }
    }
}
impl Autocomplete {
    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        self.suggestions.update(cx, |combo, cx| {
            if combo.is_disabled()
                || combo.read_only()
                || combo
                    .input_controller()
                    .editor()
                    .is_some_and(|editor| editor.read(cx).is_composing())
            {
                return Err("Autocomplete is unavailable".into());
            }
            let accepted = match (action, args) {
                ("setValue", [Value::String(value)]) => {
                    combo.input_value().as_str() == value
                        || combo.set_query(value.clone(), Default::default(), window, cx)
                }
                ("clear", []) => {
                    combo.input_value().is_empty()
                        || combo.set_query("", Default::default(), window, cx)
                }
                ("open" | "close", []) => {
                    combo.is_open() == (action == "open")
                        || combo.set_open(action == "open", Default::default(), window, cx)
                }
                _ => return Err("Expected text or a popup action".into()),
            };
            accepted
                .then_some(())
                .ok_or_else(|| "Autocomplete declined the change".into())
        })
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.snapshot = Snapshot::read(self.suggestions.read(cx));
        cx.notify();
    }
}
impl Control for Autocomplete {
    fn name(&self) -> (&str, &str) {
        ("autocomplete", &self.label)
    }
    fn inspect(&self) -> State {
        let snapshot = &self.snapshot;
        let mut state = State {
            value: json!(snapshot.text.as_str()),
            ..Default::default()
        };
        if !snapshot.disabled && !snapshot.read_only {
            state.actions = vec!["setValue", "clear", "open", "close"];
        }
        state.properties.insert("open".into(), json!(snapshot.open));
        state
            .properties
            .insert("disabled".into(), json!(snapshot.disabled));
        state
            .properties
            .insert("readOnly".into(), json!(snapshot.read_only));
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.window
            .ok_or("Autocomplete is unmounted")?
            .update(cx, |_, window, cx| self.run(action, args, window, cx))
            .map_err(|e| e.to_string())??;
        self.refresh(cx);
        Ok(())
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        self.run(action, args, window, cx)?;
        self.refresh(cx);
        Ok(None)
    }
}
