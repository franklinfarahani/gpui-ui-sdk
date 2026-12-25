use super::{close, grip, panel, state};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    platform::{announce, prepare_announcements},
};

const INITIAL: i32 = 350;
const MIN: i32 = 200;
const MAX: i32 = 400;
const STEP: i32 = 10;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawer = state(window, cx, Default::default());
    let calories = window.use_state(cx, |_, _| INITIAL);
    let submit = window.use_state(cx, |_, cx| cx.focus_handle().tab_stop(true));
    let submit = submit.read(cx).clone();
    let current = *calories.read(cx);
    let trigger = drawer.trigger("Open Drawer", window, cx);
    let content = drawer.surface(
        "Move goal",
        "Set your daily activity goal.",
        window,
        cx,
        |_, _, _| {
            let adjust = |label: &'static str, icon: &'static str, delta: i32, disabled: bool| {
                let calories = calories.clone();
                crate::shared::styles::button(
                    Button::new()
                        .id(label)
                        .aria_label(label)
                        .disabled(disabled)
                        .child(icon),
                    false,
                )
                .on_click(move |_, _, cx| {
                    let next = calories.update(cx, |current, cx| {
                        *current = (*current + delta).clamp(MIN, MAX);
                        cx.notify();
                        *current
                    });
                    announce(next.to_string(), Default::default(), cx);
                })
            };
            panel()
                .items_center()
                .child(grip())
                .child(drawer.heading("Move goal", "Set your daily activity goal."))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .gap_4()
                        .child(adjust("Decrease", "−", -STEP, current <= MIN))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(div().text_2xl().child(current.to_string()))
                                .child(super::detail("Calories/day")),
                        )
                        .child(adjust("Increase", "+", STEP, current >= MAX)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .w_full()
                        .child(close(&drawer.root, submit, "Submit", true, Some("submit")))
                        .child(drawer.close("Cancel", false, None)),
                )
        },
    );
    div()
        .child(prepare_announcements(cx))
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
