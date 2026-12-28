use super::variant::{fruit_parts, fruits};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    button::{Button, ButtonType},
    field::{Field, FieldDescription, FieldError, FieldLabel},
    form::Form,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let fruit = window.use_state(cx, |_, cx| {
        let mut fruit = Autocomplete::new(
            AutocompleteOptions {
                default_value: Some("Apple".into()),
                name: Some("fruit".into()),
                form: Some("order".into()),
                required: true,
                items: fruits(),
                ..Default::default()
            },
            cx,
        );
        fruit.set_parts(fruit_parts(""), cx);
        fruit
    });

    Form::new()
        .id("order")
        .flex()
        .flex_col()
        .gap_3()
        .on_submit(|data, _, _| {
            let entries = data
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>();
            log(format!("Submitted {}", entries.join("&")));
        })
        .child(
            Field::new()
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Fruit"))
                .child(fruit)
                .child(
                    FieldDescription::new()
                        .text_sm()
                        .child("Any fruit, listed or not."),
                )
                .child(FieldError::new().text_color(styles::colors().danger)),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new()
                        .r#type(ButtonType::Submit)
                        .map(|button| styles::button(button, true))
                        .child(
                            div()
                                .debug_selector(|| "autocomplete-form-submit".into())
                                .child("Submit"),
                        ),
                )
                .child(
                    Button::new()
                        .r#type(ButtonType::Reset)
                        .map(|button| styles::button(button, false))
                        .child(
                            div()
                                .debug_selector(|| "autocomplete-form-reset".into())
                                .child("Reset"),
                        ),
                ),
        )
}
