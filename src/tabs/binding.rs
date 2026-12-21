use super::*;
use crate::agent::{Control, State};
use gpui::{AnyWindowHandle, Context};
use serde_json::{Value, json};

/// Registers mounted tabs with a page agent. The tab keys identify the
/// panels, including when the app changes their order.
#[derive(Debug)]
pub struct TabsBinding {
    controller: TabsController,
    label: SharedString,
    window: AnyWindowHandle,
}

impl TabsBinding {
    /// Use the same controller as the root.
    pub fn new(
        label: impl Into<SharedString>,
        controller: &TabsController,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        controller.1.borrow_mut().push(cx.weak_entity());
        Self {
            controller: controller.clone(),
            label: label.into(),
            window: window.window_handle(),
        }
    }

    fn run(
        &self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let ("setValue", [Value::String(key)]) = (action, args) else {
            return Err("Expected a tab key".into());
        };
        let api = self.controller.0.instance().ok_or("Tabs are not mounted")?;
        let tab = api.context.parts().get("tab", key).ok_or("Unknown tab")?;
        if tab.props::<TabsTabProps>().is_none_or(|tab| tab.disabled) {
            return Err("The tab is disabled".into());
        }
        if api.get_value().as_ref() == Some(tab.key()) {
            return Ok(());
        }
        api.select(
            tab.key().clone(),
            EventDetails {
                reason: TabsValueChangeReason::Imperative,
                event: None,
                source: crate::kernel::ChangeSource::Agent,
            },
            window,
            cx,
        )
        .then_some(())
        .ok_or_else(|| "Tab selection was canceled".into())
    }
}
impl Control for TabsBinding {
    fn name(&self) -> (&str, &str) {
        ("tabs", &self.label)
    }
    fn inspect(&self) -> State {
        let Some(api) = self.controller.0.instance() else {
            return State::default();
        };
        let tabs = api.tabs();
        let mut state = State {
            value: json!(api.get_value().as_deref()),
            actions: vec!["setValue"],
            ..Default::default()
        };
        let labels = api.labels.borrow();
        let choices = tabs
            .iter()
            .map(|tab| {
                let key = tab.key();
                let label = labels.get(key).unwrap_or(key);
                (json!(key), label.to_string())
            })
            .collect::<Vec<_>>();
        state.items = choices.iter().map(|(_, label)| label.clone()).collect();
        state.choice_labels = Some(choices);
        state.properties.insert(
            "disabledItems".into(),
            json!(
                tabs.iter()
                    .filter(|t| t
                        .props::<TabsTabProps>()
                        .is_some_and(|props| props.disabled))
                    .map(|t| t.key().as_str())
                    .collect::<Vec<_>>()
            ),
        );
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
            .map_err(|e| e.to_string())??;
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
