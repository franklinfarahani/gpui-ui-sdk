use super::*;
use crate::shared::log;
use gpui::{App, Window};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{FieldDescription, FieldError},
    form::Form,
    forms::FormValue,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    styles::stack()
        .child(
            Form::new()
                .id("verify-sign-in")
                .on_submit(|data, _, _| {
                    let fields = ["code", "recovery"]
                        .iter()
                        .filter_map(|name| {
                            data.get(name)
                                .and_then(FormValue::as_text)
                                .map(|v| format!("{name}={v}"))
                        })
                        .collect::<Vec<_>>();
                    log(format!("Submitted {}", fields.join(", ")));
                })
                .child(
                    field("Verification code")
                        .child(code(OtpInput::new().name("code").required(true), 6, 6))
                        .child(
                            styles::field_description(FieldDescription::new())
                                .child("Enter the six-digit code we sent to hollis@example.com."),
                        )
                        .child(styles::field_error(FieldError::new())),
                ),
        )
        .child(
            field("Recovery code (optional)")
                .child(code(
                    OtpInput::new()
                        .name("recovery")
                        .form("verify-sign-in")
                        .pattern(OTPInputPattern::Alphanumeric),
                    8,
                    8,
                ))
                .child(styles::field_error(FieldError::new())),
        )
        .child(
            styles::row()
                .child(
                    styles::button(Button::new(), false)
                        .form("verify-sign-in")
                        .r#type(ButtonType::Reset)
                        .child("Reset"),
                )
                .child(
                    styles::button(Button::new(), true)
                        .form("verify-sign-in")
                        .r#type(ButtonType::Submit)
                        .child("Verify"),
                ),
        )
}
