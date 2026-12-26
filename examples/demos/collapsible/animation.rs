use super::{Collapsible, CollapsiblePanel, card};
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    card(
        Collapsible::new().on_open_change_complete(|open| {
            crate::shared::log(if open {
                "Release notes opened"
            } else {
                "Release notes closed"
            });
        }),
        "Release notes",
        Some("Version 2.4"),
        CollapsiblePanel::with_props(gpui_ui_sdk::collapsible::CollapsiblePanelProps {
            motion: Some(Default::default()),
            ..Default::default()
        })
        .child(
            div()
                .p_2()
                .child("Faster search and keyboard navigation for saved views."),
        ),
    )
}
