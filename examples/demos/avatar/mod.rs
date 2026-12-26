use crate::shared::styles;
use gpui::{div, prelude::*};
use gpui_ui_sdk::avatar::{Avatar, AvatarFallback};

demos!(basic, rtl);

fn initials(name: &'static str, initials: &'static str) -> Avatar {
    let colors = styles::colors();
    Avatar::new().aria_label(name).child(
        AvatarFallback::new()
            .size_10()
            .rounded_full()
            .bg(colors.surface_2)
            .border_1()
            .border_color(colors.line)
            .flex()
            .justify_center()
            .items_center()
            .child(div().text_sm().child(initials)),
    )
}
