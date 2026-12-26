// Adapted from UI SDK's Separator example (Apache-2.0).
use super::line;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .max_w(px(330.))
        .w_full()
        .child(
            div()
                .child("Hollis Grant")
                .child(div().text_sm().child("hollis@example.com")),
        )
        .child(line())
        .child("Designs the billing and onboarding flows, and reviews every new pricing page.")
}
