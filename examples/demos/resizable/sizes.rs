use super::{ResizablePanelProps, panel, panel_props, split};
use gpui::{App, IntoElement, Window, px};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        Default::default(),
        panel(
            ResizablePanelProps {
                default_size: Some(px(200.).into()),
                min_size: Some(px(160.).into()),
                max_size: Some(px(320.).into()),
                ..panel_props("docs", None, 0.)
            },
            &["Docs", "Getting Started", "Components", "Guides"],
        ),
        panel(
            panel_props("guide", None, 30.),
            &["Getting Started", "Install the packages"],
        ),
        "Resize navigation",
        false,
    )
}
