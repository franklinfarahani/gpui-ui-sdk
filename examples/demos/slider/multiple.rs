use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::{
    number::{NumberFormat, NumberFormatOptions, NumberStyle},
    slider::Slider,
};
use std::sync::LazyLock;

static PERCENT: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Unit("percent".into()),
    ..Default::default()
});

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Alert thresholds",
        Slider::new()
            .default_value([10., 20., 70.])
            .step(10.)
            .format(NumberFormat::Options(&PERCENT)),
        &["Low", "Medium", "High"],
    )
}
