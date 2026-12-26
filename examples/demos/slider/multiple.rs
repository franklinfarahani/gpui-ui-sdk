use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Thresholds",
        Slider::new().default_value([10., 20., 70.]).step(10.),
        &["Low", "Medium", "High"],
    )
}
