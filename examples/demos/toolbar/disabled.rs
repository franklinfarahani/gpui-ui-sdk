// Adapted from UI SDK's disabled Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new())
        .aria_label("Message")
        .child(command("reply", "Reply"))
        .child(command("archive", "Archive").disabled(true))
        .child(
            command("delete", "Delete")
                .disabled(true)
                .focusable_when_disabled(false),
        )
}
