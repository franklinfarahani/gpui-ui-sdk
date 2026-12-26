// Adapted from UI SDK's bounded Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    layout(Toolbar::new().r#loop(false))
        .aria_label("Pages")
        .children(["First", "Previous", "Next", "Last"].map(|label| command(label, label)))
}
