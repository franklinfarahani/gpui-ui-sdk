use super::{log, slider};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Brightness",
        Slider::new()
            .default_value(50.)
            .on_value_commit(|value, _| log(format!("Committed {:?}", value.as_ref()))),
        &["Brightness"],
    )
}
