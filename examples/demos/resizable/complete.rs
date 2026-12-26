use super::{ResizableOptions, ResizablePanelProps, SplitStyle, details, named_split};
use crate::shared::log;
use gpui::{App, IntoElement, Window};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    named_split(
        ResizableOptions {
            default_layout: Some(vec![36., 64.]),
            on_layout_commit: Some(Rc::new(|sizes, _| log(format!("Committed {sizes:?}")))),
            ..Default::default()
        },
        ResizablePanelProps {
            collapsible: true,
            min_size: Some(22.0.into()),
            ..details()
        },
        ["Files", "Editor"],
        SplitStyle::Plain,
    )
}
