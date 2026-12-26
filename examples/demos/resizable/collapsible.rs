use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        Default::default(),
        super::ResizablePanelProps {
            collapsible: true,
            collapsed_size: Some(gpui::px(42.).into()),
            min_size: Some(24.0.into()),
            ..super::details()
        },
        ["☰  Search  Settings", "Workspace"],
        super::SplitStyle::Plain,
    )
}
