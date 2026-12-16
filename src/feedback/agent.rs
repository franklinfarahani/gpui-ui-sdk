use gpui::{Context, Task, Window};
use serde_json::{Value, json};

use crate::agent::{Control, State};

use super::{ToastActivation, ToastButton, Toaster};

impl Toaster {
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
                let close = (!item.toast.prevent_user_dismiss).then(|| item.close_label());
                action
                    .map(|label| (item.id.as_ref(), label, ToastButton::Action))
                    .into_iter()
                    .chain(close.map(|label| (item.id.as_ref(), label, ToastButton::Close)))
            })
    }
}

impl Control for Toaster {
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
        if self.items.iter().any(|item| !item.dismissed) {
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
        self.press_button(&id, button, ToastActivation::Agent, window, cx)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "feedback")))]
mod tests {
    use super::*;
    use crate::feedback::{Toast, ToastAction, ToastDismissReason, ToastDismissed, ToastDuration};
    use gpui::TestAppContext;
    use std::{cell::RefCell, rc::Rc, time::Duration};

    #[gpui::test]
    async fn toast_agent_presses_action_and_close_by_label_and_waits(cx: &mut TestAppContext) {
        let (region, cx) = cx.add_window_view(Toaster::new);
        let clock = cx.background_executor.clone();
        let dismissals = Rc::new(RefCell::new(Vec::new()));
        let seen = dismissals.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&region, move |_, event: &ToastDismissed, _| {
                seen.borrow_mut().push(event.reason);
            })
        });
        let id = region.update(cx, |view, cx| {
            let mut toast = Toast::new("Saved");
            toast.duration = ToastDuration::Persistent;
            toast.close_label = Some("Discard".into());
            toast.action = Some(ToastAction::with_source("Undo", |source, _, cx| {
                assert_eq!(source, ToastActivation::Agent);
                let timer = cx.background_executor().timer(Duration::from_millis(100));
                cx.background_executor().spawn(async move {
                    timer.await;
                    Err("offline".into())
                })
            }));
            view.push(toast, cx)
        });
        let pending = region.update_in(cx, |view, window, cx| {
            let state = view.inspect();
            assert_eq!(state.properties["buttons"], json!(["Undo", "Discard"]));
            assert_eq!(state.actions, ["pause", "press"]);
            let task = view
                .apply_in("press", &[json!("Undo")], window, cx)
                .unwrap()
                .unwrap();
            assert!(
                view.apply_in("press", &[json!("Undo")], window, cx)
                    .is_err()
            );
            assert!(
                view.apply_in("press", &[json!("Discard")], window, cx)
                    .is_err()
            );
            task
        });
        clock.advance_clock(Duration::from_millis(100));
        assert_eq!(pending.await, Err("offline".to_owned()));
        region.update_in(cx, |view, window, cx| {
            assert!(view.contains(&id));
            assert!(
                view.apply_in("press", &[json!("Discard")], window, cx)
                    .unwrap()
                    .is_none()
            );
            assert!(!view.contains(&id));
        });
        assert_eq!(*dismissals.borrow(), [ToastDismissReason::ClosePress]);
    }
}
