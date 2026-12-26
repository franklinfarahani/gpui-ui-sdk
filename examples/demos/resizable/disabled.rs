use super::{Resizable, ResizableHandle, ResizableHandleProps, ResizableOptions, ResizablePanel};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::toggle::{Toggle, ToggleOptions, TogglePressedState};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let lock = window.use_state(cx, |_, _| false);
    let locked = *lock.read(cx);
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Toggle::with_options(ToggleOptions {
                pressed: Some(if locked {
                    TogglePressedState::True
                } else {
                    TogglePressedState::False
                }),
                on_pressed_change: Some(Rc::new(move |pressed, _, _, cx| {
                    lock.write(cx, pressed);
                })),
                ..Default::default()
            })
            .aria_label("Lock layout")
            .child("Lock layout"),
        )
        .child(
            Resizable::with_options(ResizableOptions {
                disabled: locked,
                ..Default::default()
            })
            .flex()
            .h(px(132.))
            .w_full()
            .border_1()
            .border_color(colors.line)
            .child(ResizablePanel::new("pinned").p_2().child("Pinned"))
            .child(
                ResizableHandle::with_props(ResizableHandleProps { disabled: true })
                    .w_2()
                    .h_full()
                    .bg(colors.line),
            )
            .child(ResizablePanel::new("inbox").p_2().child("Inbox"))
            .child(ResizableHandle::new().w_2().h_full().bg(colors.line))
            .child(ResizablePanel::new("message").p_2().child("Message")),
        )
}
