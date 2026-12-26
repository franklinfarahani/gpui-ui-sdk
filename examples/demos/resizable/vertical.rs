use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        super::ResizableOptions {
            orientation: super::ResizableOrientation::Vertical,
            ..Default::default()
        },
        super::details(),
        ["Inbox", "Quarterly report"],
        super::SplitStyle::Plain,
    )
}
