use super::slider;
use gpui::{App, IntoElement, Window};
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

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Price",
        Slider::new()
            .default_value([25., 50.])
            .step(5.)
            .format(NumberFormat::Options(&USD)),
        &["Minimum price", "Maximum price"],
    )
}
