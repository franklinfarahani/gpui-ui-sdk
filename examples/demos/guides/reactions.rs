use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    gpui_ui_sdk::toolbar::Toolbar::new().aria_label("Reactions").flex().gap_1().children(super::reactions())
}
