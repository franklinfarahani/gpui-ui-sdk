use super::slider;
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    slider::Slider,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Form::new()
                .id("filters")
                .flex()
                .flex_col()
                .gap_2()
                .on_submit(|data, _, _| {
                    for (name, value) in data.iter() {
                        log(format!("{name}={value}"));
                    }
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
                    "Rating",
                    Slider::new()
                        .name("rating")
                        .min(1.)
                        .max(5.)
                        .default_value(3.),
                    &["Rating"],
                )),
        )
        .child(slider(
            "Distance",
            Slider::new()
                .name("distance")
                .form("filters")
                .default_value(25.)
                .step(5.),
            &["Distance"],
        ))
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(
                        Button::new().r#type(ButtonType::Reset).form("filters"),
                        false,
                    )
                    .child("Reset"),
                )
                .child(
                    styles::button(
                        Button::new().r#type(ButtonType::Submit).form("filters"),
                        true,
                    )
                    .child("Save"),
                ),
        )
}
