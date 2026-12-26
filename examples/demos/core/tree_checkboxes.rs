use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{button::Button, lists::TreeCheckStrategy};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let strategy = window.use_state(cx, |_, _| TreeCheckStrategy::Trunk);
    let selected = *strategy.read(cx);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div().flex().gap_2().children(
                [
                    (TreeCheckStrategy::Trunk, "Trunk"),
                    (TreeCheckStrategy::Branch, "Branch"),
                    (TreeCheckStrategy::Leaf, "Leaf"),
                    (TreeCheckStrategy::Independent, "Independent"),
                ]
                .map(|(value, label)| {
                    let strategy = strategy.clone();
                    styles::button(Button::new(), selected == value)
                        .child(label)
                        .on_click(move |_, _, cx| {
                            strategy.write(cx, value);
                            log(format!("Strategy: {label}"));
                        })
                }),
            ),
        )
        .child(crate::shared::tree::with_strategy(selected))
}
