//! Native agent access to mounted single-line and multiline controls.

use super::{InputController, InputState, TextareaController};
use crate::{
    agent::{Control, State},
    otp_input::OTPInputController,
    password_input::PasswordInputController,
};
use gpui::{AnyWindowHandle, App, Context, SharedString, Task, Window};
use serde_json::Value;

#[derive(Debug)]
enum Editor {
    Input(InputController),
    Textarea(TextareaController),
    Password(PasswordInputController),
    Otp(OTPInputController),
}

/// Connects a mounted text control to a native agent registry.
#[derive(Debug)]
pub struct TextAgentBinding {
    label: SharedString,
    editor: Editor,
    window: AnyWindowHandle,
}

impl TextAgentBinding {
    /// Creates the binding for the controller on a single-line Input root.
    #[must_use]
    pub fn input(
        label: impl Into<SharedString>,
        controller: InputController,
        window: &Window,
    ) -> Self {
        Self {
            label: label.into(),
            editor: Editor::Input(controller),
            window: window.window_handle(),
        }
    }

    /// Creates the binding for the controller on a multiline Textarea root.
    #[must_use]
    pub fn textarea(
        label: impl Into<SharedString>,
        controller: TextareaController,
        window: &Window,
    ) -> Self {
        Self {
            label: label.into(),
            editor: Editor::Textarea(controller),
            window: window.window_handle(),
        }
    }

    /// Binds a password, including its visibility toggle. Agent values are always redacted.
    #[must_use]
    pub fn password_input(
        label: impl Into<SharedString>,
        controller: PasswordInputController,
        window: &Window,
    ) -> Self {
        Self {
            label: label.into(),
            editor: Editor::Password(controller),
            window: window.window_handle(),
        }
    }

    /// Binds a one-time code. Agent values are always redacted.
    #[must_use]
    pub fn otp_input(
        label: impl Into<SharedString>,
        controller: OTPInputController,
        window: &Window,
    ) -> Self {
        Self {
            label: label.into(),
            editor: Editor::Otp(controller),
            window: window.window_handle(),
        }
    }

    fn state(&self) -> Option<(SharedString, InputState, Option<SharedString>)> {
        match &self.editor {
            Editor::Input(controller) => {
                let api = controller.0.instance()?;
                Some((
                    api.get_value(),
                    api.input_state(),
                    api.options().placeholder.clone(),
                ))
            }
            Editor::Textarea(controller) => controller.agent_state(),
            Editor::Password(controller) => {
                Some((controller.get_value(), controller.agent_state()?, None))
            }
            Editor::Otp(controller) => {
                Some((controller.get_value(), controller.agent_state()?, None))
            }
        }
    }

    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let (current, field, _) = self.state().ok_or("The input is unmounted")?;
        if field.disabled || field.read_only {
            return Err("The input is unavailable".into());
        }
        if let Editor::Password(controller) = &self.editor {
            let visible = match (action, args) {
                ("setVisible", [Value::Bool(value)]) => Some(*value),
                ("toggleVisible", []) => Some(!controller.is_visible()),
                _ => None,
            };
            if let Some(next) = visible {
                return (controller.is_visible() == next
                    || controller.set_visible(next, Default::default(), window, cx))
                .then_some(())
                .ok_or_else(|| "Visibility change was canceled".into());
            }
        }
        let value = match (action, args) {
            ("setValue", [Value::String(value)]) => value.as_str(),
            ("clear", []) => "",
            _ => return Err("Expected setValue with text or clear".into()),
        };
        if current.as_ref() == value {
            return Ok(());
        }
        let accepted = match &self.editor {
            Editor::Input(controller) => {
                controller.set_value(value, Default::default(), window, cx)
            }
            Editor::Otp(controller) => controller.set_value(value, Default::default(), cx),
            Editor::Password(controller) => {
                controller.set_value(value, Default::default(), window, cx)
            }
            Editor::Textarea(controller) => {
                controller.set_value(value, Default::default(), window, cx)
            }
        };
        // The agent verifies public writes against the new value. A private
        // setter must acknowledge a veto just like a repeated value.
        (accepted || action == "setValue")
            .then_some(())
            .ok_or_else(|| "Text change was canceled".into())
    }
}

impl Control for TextAgentBinding {
    fn name(&self) -> (&str, &str) {
        let kind = match &self.editor {
            Editor::Input(_) => "input",
            Editor::Textarea(_) => "textarea",
            Editor::Password(_) => "password-input",
            Editor::Otp(_) => "otp-input",
        };
        (kind, &self.label)
    }

    fn inspect(&self) -> State {
        let Some((value, field, placeholder)) = self.state() else {
            return State::default();
        };
        let private = matches!(self.editor, Editor::Password(_) | Editor::Otp(_));
        let mut state = State::writable(if private && !value.is_empty() {
            "[redacted]"
        } else {
            value.as_ref()
        });
        if let Editor::Password(controller) = &self.editor {
            state
                .properties
                .insert("visible".into(), controller.is_visible().into());
            state.actions.extend(["setVisible", "toggleVisible"]);
        }
        let InputState {
            filled,
            disabled,
            read_only,
            required,
        } = field;
        if !filled && let Some(text) = placeholder.filter(|text| !text.is_empty()) {
            state
                .properties
                .insert("placeholder".into(), text.to_string().into());
        }
        state
            .properties
            .insert("disabled".into(), (disabled || read_only).into());
        state.properties.insert("readOnly".into(), read_only.into());
        state.properties.insert("required".into(), required.into());
        if disabled || read_only {
            state.actions.clear();
        } else {
            state.actions.push("clear");
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.window
            .update(cx, |_, window, cx| self.run(action, args, window, cx))
            .map_err(|error| error.to_string())??;
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        self.run(action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}
