use super::slider;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::slider::Slider;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    slider(
        "Opening hours",
        Slider::new()
            .max(1440.)
            .step(15.)
            .min_steps_between_thumbs(16.)
            .default_value([540., 1020.])
            .format(gpui_ui_sdk::number::NumberFormat::Custom(&|minutes| {
                format!("{:02}:{:02}", minutes as u32 / 60, minutes as u32 % 60)
            })),
        &["Opens", "Closes"],
    )
}
