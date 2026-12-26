use crate::shared::{log, styles};
use gpui::prelude::*;
use gpui_ui_sdk::button::Button;

demos!(
    basic,
    disabled,
    focusable_when_disabled,
    form,
    link,
    pending,
    pending_content,
    render,
    rtl
);

fn action(label: &'static str) -> Button {
    styles::button(Button::new(), false)
        .child(label)
        .on_click(move |_, _, _| log(label))
}
