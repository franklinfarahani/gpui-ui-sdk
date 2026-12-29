use super::{panel, panel_props, split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        Default::default(),
        panel(
            panel_props("channels", Some(35.), 20.),
            &["Channels", "general", "design", "releases"],
        ),
        panel(
            panel_props("general", Some(65.), 20.),
            &["general", "Kofi Mensah: The release notes are ready."],
        ),
        "Resize channels",
        true,
    )
}
