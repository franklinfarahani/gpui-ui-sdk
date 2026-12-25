use super::{Parts, panel};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::drawer::{DrawerOptions, DrawerSide};
use std::rc::Rc;

const SIDES: [(DrawerSide, &str, &str, &str); 4] = [
    (
        DrawerSide::Top,
        "Top",
        "Notifications",
        "You're all caught up.",
    ),
    (DrawerSide::Right, "Right", "Cart", "2 items, $84.00."),
    (
        DrawerSide::Bottom,
        "Bottom",
        "Share",
        "Send this page to your team.",
    ),
    (
        DrawerSide::Left,
        "Left",
        "Menu",
        "Jump to a section of the docs.",
    ),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawers = window.use_state(cx, |window, cx| {
        SIDES.map(|(side, _, _, _)| {
            Rc::new(Parts::new(
                DrawerOptions {
                    side,
                    ..Default::default()
                },
                window,
                cx,
            ))
        })
    });
    let drawers = drawers.read(cx).clone();
    div()
        .flex()
        .gap_2()
        .flex_wrap()
        .children(
            drawers
                .iter()
                .zip(SIDES)
                .map(|(drawer, (side, trigger_label, title, hint))| {
                    let trigger = drawer.trigger(trigger_label, window, cx);
                    let content = drawer.surface(title, hint, window, cx, |_, window, _| {
                        panel()
                            .when(
                                matches!(side, DrawerSide::Left | DrawerSide::Right),
                                |panel| panel.w(px(220.)).h(window.viewport_size().height),
                            )
                            .child(drawer.heading(title, hint))
                            .child(drawer.close("Close", true, None))
                    });
                    div()
                        .child(trigger)
                        .children(drawer.backdrop())
                        .children(content)
                }),
        )
}
