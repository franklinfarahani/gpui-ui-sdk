use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Brightness",
        Slider::new().default_value(50.).disabled(true),
        &["Brightness"],
    )
}
