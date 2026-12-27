// Adapted from UI SDK's reorder-group example (Apache-2.0).
use super::reorder_preview::{self, QueueKind};
use crate::shared::styles;
use gpui::{App, Div, IntoElement, MouseButton, Role, SharedString, Window, div, prelude::*, px};
use std::{cell::RefCell, rc::Rc};

pub(super) const TASKS: [&str; 6] = [
    "Login page",
    "Search",
    "Dark mode",
    "Exports",
    "Billing",
    "Onboarding",
];

#[derive(Default, Clone)]
pub(super) struct Selection(Rc<RefCell<Vec<String>>>);

impl Selection {
    pub(super) fn group(&self, key: &str) -> Vec<String> {
        let selected = self.0.borrow();
        if selected.iter().any(|task| task == key) {
            selected.clone()
        } else {
            vec![key.to_owned()]
        }
    }

    pub(super) fn task(self, row: Div, key: SharedString) -> Div {
        let selected = self.0.borrow().iter().any(|item| item == key.as_ref());
        let colors = styles::colors();
        let label = format!("Select {key}");
        let task = key.clone();
        row.px_3()
            .gap_3()
            .child(
                div()
                    .id("tick")
                    .aria_label(label.clone())
                    .role(Role::CheckBox)
                    .aria_toggled(selected.into())
                    .tab_stop(false)
                    .debug_selector(move || label.clone())
                    .flex_none()
                    .size(px(16.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.ink)
                    .bg(colors.surface_1)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |tick| {
                        tick.bg(colors.ink)
                            .text_color(colors.paper)
                            .child(styles::check_icon())
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let mut selected = self.0.borrow_mut();
                        if let Some(i) = selected.iter().position(|item| item == task.as_ref()) {
                            selected.remove(i);
                        } else {
                            selected.push(task.to_string());
                        }
                        window.refresh();
                    }),
            )
            .child(key)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(QueueKind::Backlog, window, cx)
}
