use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        Default::default(),
        super::ResizablePanelProps {
            min_size: Some(gpui::px(160.).into()),
            max_size: Some(gpui::px(320.).into()),
            ..super::details()
        },
        ["Docs", "Introduction"],
        super::SplitStyle::Plain,
    )
}
