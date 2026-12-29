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
        "Zoom",
        Slider::new()
            .min(25.)
            .max(400.)
            .step(1.)
            .large_step(25.)
            .default_value(100.)
            .format(NumberFormat::Options(&PERCENT)),
        &["Zoom"],
    )
}

#[cfg(test)]
mod tests {
    use crate::tests::{focused, mount, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn zoom_slider_uses_one_and_twenty_five_point_keyboard_steps(cx: &mut TestAppContext) {
        let view = mount("slider/large-step", cx);
        press("tab right", view);
        assert_eq!(focused(view)["label"], "Zoom");
        assert_eq!(focused(view)["numeric_value"], 101.);
        press("shift-right", view);
        assert_eq!(focused(view)["numeric_value"], 126.);
    }
}
