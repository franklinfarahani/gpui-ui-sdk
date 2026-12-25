use gpui::{Context, Task, Window};
use serde_json::{Value, json};

use crate::agent::{Control, State};

use super::{ChangeSource, ToastButton, ToastRegion};

impl ToastRegion {
    fn buttons(&self) -> impl Iterator<Item = (&str, gpui::SharedString, ToastButton)> {
        self.items
            .iter()
            .filter(|item| item.visible && item.exit.is_none() && item.action.is_none())
            .flat_map(|item| {
                let action = item
                    .toast
                    .action
                    .as_ref()
                    .map(|action| action.label.clone());
                let close = item
                    .toast
                    .cancel
                    .as_ref()
                    .map(|cancel| cancel.label.clone())
                    .or_else(|| self.renderer.as_ref().map(|_| "Dismiss".into()));
                action
                    .map(|label| (item.id.as_ref(), label, ToastButton::Action))
                    .into_iter()
                    .chain(close.map(|label| (item.id.as_ref(), label, ToastButton::Close)))
            })
    }
}

impl Control for ToastRegion {
    fn name(&self) -> (&str, &str) {
        ("toast", "Notifications")
    }

    fn inspect(&self) -> State {
        let mut state = State::default();
        state.properties.insert(
            "buttons".into(),
            json!(
                self.buttons()
                    .map(|(_, label, _)| label.to_string())
                    .collect::<Vec<_>>()
            ),
        );
        if !self.toaster().toasts().is_empty() {
            state.actions.push("pause");
        }
        if self.buttons().next().is_some() {
            state.actions.push("press");
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("pause", []) => self.set_paused(true, cx),
            ("pause", [Value::Bool(paused)]) => self.set_paused(*paused, cx),
            ("press", _) => return Err("Toast activation requires a window".into()),
            _ => return Err("Expected pause with an optional boolean".into()),
        }
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        if action != "press" {
            self.apply(action, args, cx)?;
            return Ok(None);
        }
        let [Value::String(label)] = args else {
            return Err("Expected a toast button label".into());
        };
        let label = crate::fold(label);
        let (id, button) = {
            let mut matches = self
                .buttons()
                .filter(|(_, text, _)| crate::fold(text.as_ref()) == label);
            let Some((id, _, button)) = matches.next().filter(|_| matches.next().is_none()) else {
                return Err("Expected a unique available toast button label".into());
            };
            (gpui::SharedString::from(id.to_owned()), button)
        };
        self.press_button(&id, button, ChangeSource::Agent, None, window, cx)
    }
}
