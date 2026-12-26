use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Level",
        Slider::new().default_value(40.).rtl(true),
        &["Level"],
    )
}
