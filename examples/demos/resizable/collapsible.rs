use super::{ResizablePanel, ResizablePanelProps, panel, panel_props, split};
use crate::shared::styles::Icon;
use gpui::{App, Window, div, prelude::*, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let sidebar = ResizablePanel::with_props(ResizablePanelProps {
        collapsible: true,
        collapsed_size: Some(px(48.).into()),
        ..panel_props("sidebar", Some(30.), 25.)
    })
    .overflow_hidden()
    .with_state(|panel, state| {
        panel.child(div().py_3().px_1().flex().flex_col().gap_2().children(
            [
                ("M2 7V5a1 1 0 0 1 1-1h6l3 3h9a1 1 0 0 1 1 1v11H2ZM2 10h20", "Files"),
                ("M17 10a7 7 0 1 0-14 0 7 7 0 0 0 14 0ZM15 15l6 6", "Search"),
                ("M9 3h6l1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1ZM16 12a4 4 0 1 0-8 0 4 4 0 0 0 8 0Z", "Settings")
            ].map(|(icon, label)| {
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(state.collapsed, |row| row.justify_center())
                    .child(Icon(icon, 16.))
                    .when(!state.collapsed, |row| {
                        row.child(div().truncate().child(label))
                    })
            }),
        ))
    });
    split(
        Default::default(),
        sidebar,
        panel(
            panel_props("readme", None, 40.),
            &["README.md", "Edited by Inès Moreau"],
        ),
        "Resize sidebar",
        true,
    )
}
