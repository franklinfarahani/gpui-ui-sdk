use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Price",
        Slider::new().default_value([25., 50.]).step(5.).format(
            gpui_ui_sdk::number::NumberFormat::Custom(&|value| format!("${value}")),
        ),
        &["Minimum price", "Maximum price"],
    )
}
