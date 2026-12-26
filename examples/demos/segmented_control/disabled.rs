// Adapted from UI SDK's disabled Segmented Control example (Apache-2.0).
use super::{choices, options};
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let mut theme = options("system");
    theme.disabled = true;
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(choices(
            theme,
            "Theme",
            &[("light", "Light"), ("dark", "Dark"), ("system", "System")],
            None,
        ))
        .child(choices(
            options("monthly"),
            "Billing period",
            &[
                ("monthly", "Monthly"),
                ("yearly", "Yearly"),
                ("lifetime", "Lifetime"),
            ],
            Some("lifetime"),
        ))
}
