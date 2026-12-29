use gpui::{Context, Task, Window};
use serde_json::{Value, json};

use crate::agent::{Control, State};

use super::{ChangeSource, ToastButton, ToastRegion};

impl ToastRegion {
    fn buttons(&self) -> impl Iterator<Item = (&str, gpui::SharedString, ToastButton)> {
        self.items
            .iter()
            .filter(|item| self.mounted && item.visible && item.exit.is_none())
            .flat_map(|item| {
                [ToastButton::Action, ToastButton::Close]
                    .into_iter()
                    .filter(move |button| {
                        item.buttons[button.index()].task.is_none()
                            && item.button_bounds.get()[button.index()].is_some()
                    })
                    .filter_map(move |button| {
                        let label = match button {
                            ToastButton::Action => item.toast.action.as_ref()?.label.clone(),
                            ToastButton::Close => item
                                .toast
                                .cancel
                                .as_ref()
                                .map_or_else(|| "Dismiss".into(), |cancel| cancel.label.clone()),
                        };
                        Some((item.id.as_ref(), label, button))
                    })
            })
    }
}

impl Control for ToastRegion {
    fn name(&self) -> (&str, &str) {
        ("toast", &self.options.label)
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
        if self.mounted && self.options.max_visible > 0 && !self.toaster().toasts().is_empty() {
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
        let (id, button) = crate::agent::named_button(
            self.buttons()
                .map(|(id, text, button)| (text, (id, button))),
            label,
        )?
        .ok_or("Expected a unique available toast button label")?;
        let id = gpui::SharedString::from(id.to_owned());
        self.press_button(&id, button, ChangeSource::Agent, None, window, cx)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toast")))]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::toast::{
        ToastOptions, ToastRegionInternalOptions, ToastRegionOptions, ToasterOptions,
        create_toaster,
    };

    #[gpui::test]
    fn toast_agent_offers_pause_only_while_a_toast_is_visible(cx: &mut TestAppContext) {
        let toaster = create_toaster(ToasterOptions {
            overlays: crate::page::create_overlays(),
            ..Default::default()
        });
        let (region, cx) = cx.add_window_view(|window, cx| {
            let mut options = ToastRegionInternalOptions::resolve(
                ToastRegionOptions {
                    toaster: Some(toaster.clone()),
                    max_visible: 0,
                    ..Default::default()
                },
                true,
            );
            options.label = "Build notifications".into();
            ToastRegion::with_options(options, window, cx)
        });
        toaster.show(ToastOptions::new("Saved"));
        crate::testing::settle(cx);
        assert_eq!(toaster.toasts().len(), 1);
        assert!(!region.read_with(cx, |region, _| region.inspect().actions.contains(&"pause")));

        region.update(cx, |region, cx| {
            region.update_options(|options| options.max_visible = 1, cx)
        });
        crate::testing::settle(cx);
        region.read_with(cx, |region, _| {
            assert_eq!(region.name(), ("toast", "Build notifications"));
            assert!(region.inspect().actions.contains(&"pause"));
        });

        toaster.dismiss(None);
        assert!(!region.read_with(cx, |region, _| region.inspect().actions.contains(&"pause")));
    }
}
