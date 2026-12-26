use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::{Slider, ThumbAlignment};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Brightness",
        Slider::new()
            .default_value(0.)
            .thumb_alignment(ThumbAlignment::Edge),
        &["Brightness"],
    )
}
