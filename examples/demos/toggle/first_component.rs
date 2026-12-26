use super::group::button;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toolbar::{Toolbar, ToolbarButton};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Toolbar::new()
        .aria_label("Edit")
        .flex()
        .items_center()
        .gap_2()
        .child(ToolbarButton::new().key("undo").child("Undo"))
        .child(button("bold", "Bold", "B", false))
        .child(ToolbarButton::new().key("redo").child("Redo"))
}
