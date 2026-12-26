use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    gpui_ui_sdk::toolbar::Toolbar::new().flex().gap_1().children(super::reactions())
}
