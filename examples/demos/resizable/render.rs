use super::{ResizablePanel, ResizablePanelProps, panel_props, split};
use crate::shared::styles;
use gpui::{App, IntoElement, Styled, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let size_view = |props, title| {
        ResizablePanel::with_props(props)
            .overflow_hidden()
            .with_state(move |panel, state| {
                let size = if state.collapsed {
                    "Collapsed".into()
                } else {
                    format!("{:.0}%", state.size)
                };
                panel.child(
                    div()
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(title)
                        .child(div().text_color(styles::colors().muted).child(size)),
                )
            })
    };
    split(
        Default::default(),
        size_view(
            ResizablePanelProps {
                collapsible: true,
                ..panel_props("files", Some(35.), 20.)
            },
            "Files",
        ),
        size_view(panel_props("editor", None, 30.), "Editor"),
        "Resize files",
        false,
    )
}
