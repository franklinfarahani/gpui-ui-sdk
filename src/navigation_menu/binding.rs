use super::{Instance, NavigationMenuController, NavigationMenuValueChangeReason};
use crate::{
    agent::{Control, State},
    kernel::{ChangeSource, EventDetails, PartHandle},
};
use gpui::{AnyWindowHandle, App, Context, SharedString, Window};
use serde_json::{Value, json};
use std::rc::Rc;

/// Exposes a mounted navigation menu's enabled panels to a page agent.
#[derive(Debug)]
pub struct NavigationMenuBinding {
    controller: NavigationMenuController,
    label: SharedString,
    window: AnyWindowHandle,
}

impl NavigationMenuBinding {
    /// Uses the same controller as the navigation root.
    pub fn new(
        label: impl Into<SharedString>,
        controller: &NavigationMenuController,
        window: &Window,
    ) -> Self {
        Self {
            controller: controller.clone(),
            label: label.into(),
            window: window.window_handle(),
        }
    }

    fn panels(api: &Instance) -> Vec<Rc<PartHandle>> {
        let mut panels = api.context.parts().all("trigger");
        panels.retain(|trigger| !api.disabled(trigger.key()));
        crate::kernel::in_document_order(&mut panels);
        panels
    }

    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("Navigation menu is not mounted")?;
        let value = match (action, args) {
            ("setValue", [Value::Null]) => None,
            ("setValue", [Value::String(key)]) => Some(SharedString::from(key.clone())),
            _ => return Err("Expected setValue with a panel key or null".into()),
        };
        if value == api.get_value() {
            return Ok(());
        }
        if let Some(key) = &value
            && !Self::panels(&api).iter().any(|panel| panel.key() == key)
        {
            return Err("No enabled panel with that value".into());
        }
        api.set_value(
            value,
            EventDetails {
                reason: NavigationMenuValueChangeReason::Imperative,
                event: None,
                source: ChangeSource::Agent,
            },
            window,
            cx,
        )
        .then_some(())
        .ok_or_else(|| "Navigation value change was canceled".into())
    }
}

impl Control for NavigationMenuBinding {
    fn name(&self) -> (&str, &str) {
        ("navigation-menu", &self.label)
    }

    fn inspect(&self) -> State {
        let Some(api) = self.controller.0.instance() else {
            return State::default();
        };
        let choices: Vec<_> = Self::panels(&api)
            .iter()
            .map(|trigger| {
                let label = trigger.explicit_label.borrow();
                let label = label.as_ref().unwrap_or_else(|| trigger.key()).to_string();
                (json!(trigger.key().as_str()), label)
            })
            .collect();
        State {
            value: json!(api.get_value().as_deref()),
            actions: vec!["setValue"],
            items: choices.iter().map(|(_, label)| label.clone()).collect(),
            choice_labels: Some(choices),
            ..Default::default()
        }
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
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        self.run(action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}
