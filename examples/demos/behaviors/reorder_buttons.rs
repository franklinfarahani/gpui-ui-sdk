// Adapted from UI SDK's reorder-buttons example (Apache-2.0).
use super::reorder_preview::{self, Queue, QueueKind};
use crate::shared::styles;
use gpui::{App, IntoElement, Role, SharedString, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, drag_and_drop::ReorderInput};

pub(super) const STEPS: [&str; 5] = [
    "Boil water",
    "Add pasta",
    "Make the sauce",
    "Drain",
    "Serve",
];

const UP: &str = "M12 19V5m-7 7 7-7 7 7";
const DOWN: &str = "M12 5v14m-7-7 7 7 7-7";

#[derive(Clone, Copy)]
enum Action {
    Grab,
    Up,
    Down,
    Drop,
    Cancel,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Grab => "Pick Up",
            Self::Up => "Move up",
            Self::Down => "Move down",
            Self::Drop => "Drop",
            Self::Cancel => "Cancel",
        }
    }

    fn run(self, queue: &mut Queue) -> bool {
        let mut reorder = queue.reorder.borrow_mut();
        match self {
            Self::Grab => queue
                .roving
                .stop_for(|_| true)
                .is_some_and(|key| reorder.grab(&key, ReorderInput::Keyboard)),
            Self::Up | Self::Down => {
                let Some(index) = reorder
                    .draft()
                    .and_then(|draft| draft.order.iter().position(|key| key == draft.key))
                else {
                    return false;
                };
                let index = if matches!(self, Self::Up) {
                    index.saturating_sub(1)
                } else {
                    index + 1
                };
                reorder.move_to(index)
            }
            Self::Drop => reorder.drop(),
            Self::Cancel => reorder.cancel(),
        }
    }
}

pub(super) fn controls(queue: WeakEntity<Queue>, active: bool) -> impl IntoElement {
    let colors = styles::colors();
    styles::row().flex_wrap().children(
        [
            Action::Grab,
            Action::Up,
            Action::Down,
            Action::Drop,
            Action::Cancel,
        ]
        .map(|action| {
            let queue = queue.clone();
            let label = action.label();
            let disabled = matches!(action, Action::Grab) == active;
            Button::new()
                .id(label)
                .aria_label(label)
                .disabled(disabled)
                .on_click(move |_, _, cx| {
                    let _ = queue.update(cx, |host, cx| {
                        if action.run(host) {
                            cx.notify();
                        }
                    });
                })
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(28.))
                                .px_2()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .bg(colors.surface_1)
                                .text_xs()
                                .when(disabled, |button| button.text_color(colors.muted))
                                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                                .child(match action {
                                    Action::Up => styles::Icon(UP, 14.).into_any_element(),
                                    Action::Down => styles::Icon(DOWN, 14.).into_any_element(),
                                    _ => label.into_any_element(),
                                }),
                        )
                        .focus_visible(styles::search_focus)
                        .debug_selector(move || label.to_owned())
                })
        }),
    )
}

pub(super) fn top(queue: WeakEntity<Queue>, name: SharedString) -> impl IntoElement {
    let colors = styles::colors();
    let label = format!("Move {name} to top");
    div()
        .id("top")
        .debug_selector({
            let label = label.clone();
            move || label.clone()
        })
        .role(Role::Button)
        .aria_label(label)
        .tab_stop(false)
        .h(px(24.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(2.))
        .rounded_md()
        .text_xs()
        .text_color(colors.muted)
        .hover(move |style| style.bg(colors.tint).text_color(colors.ink))
        .child(styles::Icon(UP, 14.))
        .child("Top")
        .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = queue.update(cx, |host, cx| {
                if host.reorder.borrow_mut().r#move(&name, 0, window, cx) {
                    cx.notify();
                }
            });
        })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(QueueKind::Recipe, window, cx)
}
