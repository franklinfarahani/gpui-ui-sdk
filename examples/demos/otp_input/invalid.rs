use super::*;
use gpui::{App, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let invalid = window
        .use_state(cx, |_, _| std::rc::Rc::new(std::cell::Cell::new(true)))
        .read(cx)
        .clone();
    field("Verification code")
        .invalid(invalid.get())
        .child(code(
            OtpInput::new()
                .default_value("482913")
                .on_value_change(move |_, _| {
                    invalid.set(false);
                }),
            6,
            6,
        ))
        .child(
            styles::field_error(gpui_ui_sdk::field::FieldError::new())
                .child("That code has expired. Request a new one."),
        )
}
