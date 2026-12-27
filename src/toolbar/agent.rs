use gpui::{AnyWindowHandle, App, Context, SharedString, Task, Window};
use serde_json::{Value, json};

use crate::agent::{Control, State};

use super::{Activate, ToolbarButtonProps, ToolbarController};

/// Exposes a mounted toolbar to an agent as a named native view.
/// Track the entity with `Agent::track` to expose its available buttons.
#[derive(Debug)]
pub struct ToolbarAgent {
    label: SharedString,
    controller: ToolbarController,
    window: AnyWindowHandle,
}

impl ToolbarAgent {
    /// Creates an agent registration for an attached toolbar.
    #[must_use]
    pub fn new(
        label: impl Into<SharedString>,
        controller: ToolbarController,
        window: &Window,
    ) -> Self {
        Self {
            label: label.into(),
            controller,
            window: window.window_handle(),
        }
    }

    fn button(&self, action: &str, args: &[Value]) -> Result<Activate, String> {
        let ("press", [Value::String(label)]) = (action, args) else {
            return Err("Expected press with the button's text".into());
        };
        let instance = self
            .controller
            .0
            .instance()
            .ok_or("The toolbar is no longer mounted")?;
        let store = instance.get();
        let asked = crate::fold(label);
        let mut buttons = instance
            .context()
            .parts()
            .all("button")
            .into_iter()
            .filter(|part| {
                store
                    .members
                    .get(part.key())
                    .and_then(|member| member.button_label.as_ref())
                    .is_some_and(|name| crate::fold(name) == asked)
            });
        let button = buttons
            .next()
            .ok_or_else(|| format!("No toolbar button matches {label:?}"))?;
        if buttons.next().is_some() {
            return Err(format!("More than one toolbar button matches {label:?}"));
        }
        if store.root.disabled
            || store
                .members
                .get(button.key())
                .is_some_and(|member| member.rules.disabled)
        {
            return Err(format!("Toolbar button {label:?} is disabled"));
        }
        button
            .props::<ToolbarButtonProps>()
            .and_then(|props| props.activate.clone())
            .ok_or_else(|| format!("Toolbar button {label:?} has no activation handler"))
    }
}

fn press_button(activate: &Activate, window: &mut Window, cx: &mut App) -> Result<(), String> {
    let was_prevented = window.default_prevented();
    activate(None, window, cx);
    if !was_prevented && window.default_prevented() {
        Err("Toolbar button activation was canceled".into())
    } else {
        Ok(())
    }
}

impl Control for ToolbarAgent {
    fn name(&self) -> (&str, &str) {
        ("toolbar", &self.label)
    }

    fn inspect(&self) -> State {
        let Some(instance) = self.controller.0.instance() else {
            return State::default();
        };
        let store = instance.get();
        let buttons = instance
            .context()
            .parts()
            .all("button")
            .into_iter()
            .filter_map(|part| {
                store
                    .members
                    .get(part.key())
                    .and_then(|member| member.button_label.as_ref())
                    .filter(|name| !name.is_empty())
            })
            .collect::<Vec<_>>();
        let mut state = State::default();
        if !buttons.is_empty() {
            state.properties.insert("buttons".into(), json!(buttons));
            if !store.root.disabled {
                state.actions.push("press");
            }
        }
        state
            .properties
            .insert("disabled".into(), json!(store.root.disabled));
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let activate = self.button(action, args)?;
        self.window
            .update(cx, |_, window, cx| press_button(&activate, window, cx))
            .map_err(|_| "The toolbar's window is unavailable".to_owned())?
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        if self.window != window.window_handle() {
            return Err("The toolbar is in another window".into());
        }
        let activate = self.button(action, args)?;
        press_button(&activate, window, cx)?;
        Ok(None)
    }
}
