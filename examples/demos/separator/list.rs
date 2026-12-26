// Adapted from UI SDK's Separator plan details example (Apache-2.0).
use super::line;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let row = |name, value| {
        div()
            .flex()
            .justify_between()
            .gap_2()
            .child(name)
            .child(value)
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_w(px(320.))
        .child(row("Plan", "Pro"))
        .child(line())
        .child(row("Seats", "8 of 10"))
        .child(line())
        .child(row("Renews", "December 1, 2026"))
}
