use super::{
    EDITOR_FILES, EDITOR_PAGE, ResizableOptions, format_layout, panel, panel_props, split,
};
use crate::shared::log;
use gpui::{App, IntoElement, Window};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        ResizableOptions {
            on_layout_commit: Some(Rc::new(|sizes, details| {
                log(format!(
                    "Saved {} ({:?})",
                    format_layout(sizes),
                    details.reason
                ));
            })),
            ..Default::default()
        },
        panel(panel_props("files", Some(40.), 20.), EDITOR_FILES),
        panel(panel_props("editor", None, 20.), EDITOR_PAGE),
        "Resize files",
        false,
    )
}
