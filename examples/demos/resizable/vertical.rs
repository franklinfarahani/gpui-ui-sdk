use super::{ResizableOptions, panel, panel_props, split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        ResizableOptions {
            orientation: super::ResizableOrientation::Vertical,
            ..Default::default()
        },
        panel(
            panel_props("inbox", Some(45.), 25.),
            &["Inbox", "3 unread messages"],
        ),
        panel(
            panel_props("report", Some(55.), 25.),
            &["Quarterly report", "From Hollis Grant"],
        ),
        "Resize inbox",
        false,
    )
}
