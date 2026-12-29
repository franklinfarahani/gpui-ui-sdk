use super::{
    ResizableOptions, ResizableOrientation, ResizablePanel, frame, group, handle, panel,
    panel_props,
};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let editor = group(ResizableOptions {
        orientation: ResizableOrientation::Vertical,
        ..Default::default()
    })
    .child(panel(
        panel_props("editor", Some(60.), 30.),
        &["page.tsx", "Saved just now"],
    ))
    .child(handle("Resize editor", true, false, false))
    .child(
        panel(
            panel_props("terminal", Some(40.), 30.),
            &["Terminal", "Ready on port 3000"],
        )
        .bg(styles::colors().surface_2),
    );

    frame(
        group(Default::default())
            .child(panel(
                panel_props("files", Some(35.), 20.),
                &["Files", "page.tsx", "layout.tsx", "globals.css"],
            ))
            .child(handle("Resize files", false, false, false))
            .child(
                ResizablePanel::with_props(panel_props("workspace", Some(65.), 40.))
                    .overflow_hidden()
                    .child(editor),
            ),
    )
}
