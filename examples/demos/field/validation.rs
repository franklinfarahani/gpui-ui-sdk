use super::{FieldDescription, Input, text_field};
use crate::shared::{log, styles};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{FieldError, ValidityKey},
    form::Form,
    input::InputType,
    platform::prepare_announcements,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let error = styles::colors().danger;
    Form::new()
        .flex()
        .flex_col()
        .gap_2()
        .child(prepare_announcements(window, cx))
        .on_submit(|data, _, _| {
            let email = data
                .get("email")
                .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                .map_or("", |value| value.as_str());
            log(format!("Subscribed {email}"));
        })
        .child(
            text_field(
                "email",
                "Email",
                Input::new()
                    .r#type(InputType::Email)
                    .required(true)
                    .placeholder("hollis@example.com"),
            )
            .child(
                FieldDescription::new()
                    .text_sm()
                    .with_state(|description, state| {
                        description.child(if state.valid {
                            "Looks good."
                        } else {
                            "We'll send you a confirmation link."
                        })
                    }),
            )
            .child(
                FieldError::new()
                    .r#match(ValidityKey::ValueMissing)
                    .text_color(error)
                    .child("Enter your email address."),
            )
            .child(
                FieldError::new()
                    .r#match(ValidityKey::TypeMismatch)
                    .text_color(error)
                    .child("Enter an email address like hollis@example.com."),
            ),
        )
        .child(
            text_field(
                "website",
                "Website",
                Input::new()
                    .r#type(InputType::Url)
                    .required(true)
                    .placeholder("https://example.com"),
            )
            .child(FieldError::new().text_color(error)),
        )
        .child(styles::button(Button::new().r#type(ButtonType::Submit), true).child("Subscribe"))
}
