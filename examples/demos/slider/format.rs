use super::slider;
use gpui::{App, IntoElement, Window, div, prelude::*};
use gpui_ui_sdk::{
    number::{NumberFormat, NumberFormatOptions, NumberStyle},
    slider::Slider,
};

use std::sync::LazyLock;

static USD: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Currency("USD".into()),
    maximum_fraction_digits: Some(0),
    ..Default::default()
});
static PERCENT: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Percent,
    ..Default::default()
});
static KG: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Unit("kilogram".into()),
    ..Default::default()
});
static EUR: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Currency("EUR".into()),
    ..Default::default()
});

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(slider(
            "Budget",
            Slider::new()
                .default_value(40.)
                .format(NumberFormat::Options(&USD)),
            &["Budget"],
        ))
        .child(slider(
            "Opacity",
            Slider::new()
                .default_value(0.6)
                .max(1.)
                .step(0.01)
                .format(NumberFormat::Options(&PERCENT)),
            &["Opacity"],
        ))
        .child(slider(
            "Weight",
            Slider::new()
                .default_value(20.)
                .max(50.)
                .step(0.5)
                .format(NumberFormat::Options(&KG)),
            &["Weight"],
        ))
        .child(slider(
            "Duration",
            Slider::new()
                .default_value(90.)
                .max(600.)
                .step(15.)
                .format(NumberFormat::Custom(&|seconds| {
                    format!("{} min {} s", seconds as u32 / 60, seconds as u32 % 60)
                })),
            &["Duration"],
        ))
        .child(slider(
            "Preis",
            Slider::new()
                .default_value(40.)
                .locale("de-DE")
                .format(NumberFormat::Options(&EUR)),
            &["Preis"],
        ))
}
