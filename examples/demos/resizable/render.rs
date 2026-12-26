use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        Default::default(),
        super::ResizablePanelProps {
            collapsible: true,
            min_size: Some(22.0.into()),
            ..super::details()
        },
        ["Files", "Editor"],
        super::SplitStyle::PanelSize,
    )
}
