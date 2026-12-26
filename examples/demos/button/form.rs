use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    input::Input,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Form::new()
        .flex()
        .flex_col()
        .gap_2()
        .on_submit(|data, _, _| {
            for (key, value) in data.iter() {
                log(format!("{key}={value}"));
            }
        })
        .child(
            Input::new()
                .name("email")
                .default_value("ada@example.com")
                .aria_label("Email")
                .border_1()
                .border_color(styles::colors().line)
                .p_2(),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(Button::new().r#type(ButtonType::Reset), false).child("Reset"),
                )
                .child(
                    styles::button(Button::new().r#type(ButtonType::Submit), true)
                        .child("Subscribe"),
                ),
        )
}
