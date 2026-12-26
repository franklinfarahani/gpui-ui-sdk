// Adapted from UI SDK's grouped Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout, separator};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toolbar::ToolbarGroup;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new())
        .items_center()
        .child(
            ToolbarGroup::new()
                .aria_label("Clipboard")
                .flex()
                .children(["Cut", "Copy", "Paste"].map(|label| command(label, label))),
        )
        .child(separator())
        .child(
            ToolbarGroup::new()
                .disabled(true)
                .aria_label("History")
                .flex()
                .children(["Undo", "Redo"].map(|label| command(label, label))),
        )
}
