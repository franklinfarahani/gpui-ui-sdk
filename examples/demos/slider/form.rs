use super::slider;
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    number::{NumberFormat, NumberFormatOptions, NumberStyle},
    slider::Slider,
};

use std::sync::LazyLock;

static KILOMETERS: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Unit("kilometer".into()),
    ..Default::default()
});

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(320.))
        .gap_2()
        .child(
            Form::new()
                .id("filters")
                .flex()
                .flex_col()
                .gap_2()
                .on_submit(|data, _, _| {
                    let entries: Vec<_> = data
                        .iter()
                        .map(|(name, value)| format!("{name}={value}"))
                        .collect();
                    log(format!("Submitted {}", entries.join(", ")));
                })
                .child(slider(
                    "Price",
                    Slider::new()
                        .name("price")
                        .default_value([200., 800.])
                        .max(1000.)
                        .step(10.),
                    &["Minimum price", "Maximum price"],
                ))
                .child(slider(
                    "Minimum rating",
                    Slider::new()
                        .name("rating")
                        .min(1.)
                        .max(5.)
                        .default_value(3.),
                    &["Minimum rating"],
                )),
        )
        .child(
            div()
                .border_t_1()
                .border_color(styles::colors().line_faint)
                .pt_4()
                .child(slider(
                    "Distance",
                    Slider::new()
                        .name("distance")
                        .form("filters")
                        .default_value(25.)
                        .max(100.)
                        .step(5.)
                        .format(NumberFormat::Options(&KILOMETERS)),
                    &["Distance"],
                )),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(
                        Button::new()
                            .aria_label("Save")
                            .r#type(ButtonType::Submit)
                            .form("filters"),
                        true,
                    )
                    .child("Save"),
                )
                .child(
                    styles::button(
                        Button::new()
                            .aria_label("Reset")
                            .r#type(ButtonType::Reset)
                            .form("filters"),
                        false,
                    )
                    .child("Reset"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{complete_key, focused, mount, press},
    };
    use gpui::TestAppContext;

    #[gpui::test]
    fn slider_form_submits_and_resets_range_and_external_control(cx: &mut TestAppContext) {
        let view = mount("slider/form", cx);
        press("tab right tab tab right tab right", view);
        assert_eq!(focused(view)["label"], "Distance");
        assert_eq!(focused(view)["numeric_value"], 30.);
        press("tab", view);
        assert_eq!(focused(view)["label"], "Save");
        complete_key("space", view);
        assert_eq!(
            LOGGED.take(),
            ["Submitted price=210/800, rating=4, distance=30"]
        );
        press("tab", view);
        assert_eq!(focused(view)["label"], "Reset");
        complete_key("space", view);
        press("shift-tab", view);
        complete_key("space", view);
        assert_eq!(
            LOGGED.take(),
            ["Submitted price=200/800, rating=3, distance=25"]
        );
    }
}
