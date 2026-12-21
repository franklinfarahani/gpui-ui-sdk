use super::*;
use crate::agent::{Control, State, item_index};
use crate::navigation::Item;
use serde_json::{Value, json};

#[derive(Debug)]
pub(super) struct AgentBindings<T: 'static> {
    views: RefCell<Vec<gpui::WeakEntity<T>>>,
    pub(super) window: Cell<Option<gpui::AnyWindowHandle>>,
    last: RefCell<Option<Value>>,
}

impl<T: 'static> Default for AgentBindings<T> {
    fn default() -> Self {
        Self {
            views: Default::default(),
            window: Cell::new(None),
            last: RefCell::default(),
        }
    }
}

impl<T: 'static> AgentBindings<T> {
    fn track(&self, view: gpui::WeakEntity<T>) {
        let mut bindings = self.views.borrow_mut();
        if !bindings.contains(&view) {
            bindings.push(view);
        }
    }

    pub(super) fn notify(&self, state: impl FnOnce() -> Value, cx: &mut App) {
        if self.views.borrow().is_empty() {
            return;
        }
        let next = state();
        if self.last.borrow().as_ref() == Some(&next) {
            return;
        }
        self.last.replace(Some(next));
        self.views
            .borrow_mut()
            .retain(|view| view.update(cx, |_, cx| cx.notify()).is_ok());
    }
}

/// Exposes a mounted `Toggle` to the agent registry.
#[derive(Clone, Debug)]
pub struct ToggleAgentBinding {
    label: SharedString,
    controller: ToggleController,
}

impl ToggleAgentBinding {
    /// Binds the controller attached to a `Toggle` root.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: ToggleController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }
}

impl Control for ToggleAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("toggle", &self.label)
    }

    fn observe_requests(
        view: &gpui::Entity<Self>,
        _: impl FnMut(crate::agent::RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<gpui::Subscription> {
        if let Some(api) = view.read(cx).controller.0.instance() {
            api.bindings.track(view.downgrade());
        }
        None
    }

    fn inspect(&self) -> State {
        let Some(toggle) = self.controller.state() else {
            return State::default();
        };
        let value = if toggle.mixed {
            json!("mixed")
        } else {
            json!(toggle.pressed)
        };
        let mut state = State {
            value: value.clone(),
            ..Default::default()
        };
        state.properties.insert("pressed".into(), value);
        state
            .properties
            .insert("disabled".into(), toggle.disabled.into());
        if !toggle.disabled {
            state.actions = vec!["setPressed", "toggle"];
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let api = self.controller.0.instance().ok_or("Toggle is unmounted")?;
        let window = api.bindings.window.get().ok_or("Missing toggle window")?;
        api.bindings.track(cx.weak_entity());
        window
            .update(cx, |_, window, cx| self.run(action, args, window, cx))
            .map_err(|e| e.to_string())??;
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        let api = self.controller.0.instance().ok_or("Toggle is unmounted")?;
        api.bindings.track(cx.weak_entity());
        self.run(action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}

impl ToggleAgentBinding {
    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let api = self.controller.0.instance().ok_or("Toggle is unmounted")?;
        let pressed = match (action, args) {
            ("setPressed", [Value::Bool(pressed)]) => *pressed,
            ("toggle", []) => !api.is_pressed(),
            _ => return Err("Expected setPressed with a boolean or toggle".into()),
        };
        let event = EventDetails {
            reason: TogglePressedChangeReason::Imperative,
            event: None,
            source: crate::kernel::Cause::current()
                .source
                .unwrap_or(crate::kernel::ChangeSource::Programmatic),
        };
        if !api.set_pressed(pressed, event, window, cx) {
            return Err("Toggle change was refused".into());
        }
        Ok(())
    }
}

/// Exposes a mounted `ToggleGroup` to the agent registry.
#[derive(Clone, Debug)]
pub struct ToggleGroupAgentBinding {
    label: SharedString,
    controller: ToggleGroupController,
    keys: Vec<SharedString>,
    choices: Vec<Item>,
}

impl ToggleGroupAgentBinding {
    /// Binds the mounted group's controller and the labels associated with item keys.
    #[must_use]
    pub fn new(
        label: impl Into<SharedString>,
        controller: ToggleGroupController,
        choices: impl IntoIterator<Item = (SharedString, Item)>,
    ) -> Self {
        let (keys, choices) = choices.into_iter().unzip();
        Self {
            label: label.into(),
            controller,
            keys,
            choices,
        }
    }

    fn key(&self, value: &Value) -> Result<SharedString, String> {
        if let Some(key) = value.as_str()
            && let Some(index) = self.keys.iter().position(|candidate| candidate == key)
        {
            return if self.choices[index].disabled
                || self
                    .controller
                    .api()
                    .is_some_and(|api| api.member_disabled(&self.keys[index]))
            {
                Err("The item is disabled".into())
            } else {
                Ok(self.keys[index].clone())
            };
        }
        let index = item_index(&self.choices, value)?;
        if self
            .controller
            .api()
            .is_some_and(|api| api.member_disabled(&self.keys[index]))
        {
            return Err("The item is disabled".into());
        }
        Ok(self.keys[index].clone())
    }
}

impl Control for ToggleGroupAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("toggle-group", &self.label)
    }

    fn observe_requests(
        view: &gpui::Entity<Self>,
        _: impl FnMut(crate::agent::RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<gpui::Subscription> {
        if let Some(api) = view.read(cx).controller.api() {
            api.bindings.track(view.downgrade());
        }
        None
    }

    fn inspect(&self) -> State {
        let Some(api) = self.controller.api() else {
            return State::default();
        };
        let mut state = State {
            value: json!(api.get_value()),
            items: self.choices.iter().map(|item| item.label.clone()).collect(),
            choice_labels: Some(
                self.keys
                    .iter()
                    .zip(&self.choices)
                    .map(|(key, item)| (json!(key), item.label.clone()))
                    .collect(),
            ),
            ..Default::default()
        };
        state
            .properties
            .insert("multiple".into(), api.multiple().into());
        state
            .properties
            .insert("deselectable".into(), api.deselectable().into());
        state
            .properties
            .insert("disabled".into(), api.disabled().into());
        state.properties.insert(
            "disabledItems".into(),
            json!(
                self.keys
                    .iter()
                    .zip(&self.choices)
                    .filter_map(
                        |(key, item)| (item.disabled || api.member_disabled(key)).then_some(key)
                    )
                    .collect::<Vec<_>>()
            ),
        );
        if !api.disabled() {
            state.actions = vec!["setValue", "toggle"];
        }
        state
    }

    fn resolve_choice(&self, value: &Value) -> Result<Value, String> {
        self.key(value).map(|key| json!(key))
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let api = self.controller.api().ok_or("ToggleGroup is unmounted")?;
        let window = api.bindings.window.get().ok_or("Missing toggle window")?;
        api.bindings.track(cx.weak_entity());
        window
            .update(cx, |_, window, cx| self.run(action, args, window, cx))
            .map_err(|e| e.to_string())??;
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        let api = self.controller.api().ok_or("ToggleGroup is unmounted")?;
        api.bindings.track(cx.weak_entity());
        self.run(action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}

impl ToggleGroupAgentBinding {
    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let api = self.controller.api().ok_or("ToggleGroup is unmounted")?;
        let event = EventDetails {
            reason: ToggleGroupValueChangeReason::Imperative,
            event: None,
            source: crate::kernel::Cause::current()
                .source
                .unwrap_or(crate::kernel::ChangeSource::Programmatic),
        };
        let accepted = match (action, args) {
            ("toggle", [value]) => api.toggle(self.key(value)?, event, window, cx),
            ("setValue", [Value::Array(values)]) => {
                let keys = values
                    .iter()
                    .map(|value| self.key(value))
                    .collect::<Result<Vec<_>, _>>()?;
                let previous = api.get_value();
                if !api.multiple() && !api.deselectable() && keys.is_empty() && !previous.is_empty()
                {
                    return Err("The selection cannot be cleared".into());
                }
                if previous.iter().any(|key| {
                    !keys.contains(key)
                        && self
                            .keys
                            .iter()
                            .zip(&self.choices)
                            .any(|(candidate, choice)| {
                                candidate == key && (choice.disabled || api.member_disabled(key))
                            })
                }) {
                    return Err("The selection would change a disabled item".into());
                }
                api.set_value(keys, event, window, cx)
            }
            _ => return Err("Expected toggle with one item or setValue with an array".into()),
        };
        if !accepted {
            return Err("ToggleGroup change was refused".into());
        }
        Ok(())
    }
}
