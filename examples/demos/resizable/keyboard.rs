use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        super::ResizableOptions {
            step: Some(5.),
            large_step: Some(25.),
            ..Default::default()
        },
        super::details(),
        ["Original", "Changes"],
        super::SplitStyle::Plain,
    )
}
