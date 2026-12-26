use super::slider;
use gpui::{App, IntoElement, Window, div, prelude::*};
use gpui_ui_sdk::{number::NumberFormat, slider::Slider};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(slider(
            "Year",
            Slider::new()
                .min(1990.)
                .max(2030.)
                .step(5.)
                .default_value(2010.)
                .format(NumberFormat::Custom(&|year| format!("{year:.0}"))),
            &["Year"],
        ))
        .child(slider(
            "Opacity",
            Slider::new().max(1.).step(0.05).default_value(0.5),
            &["Opacity"],
        ))
}
