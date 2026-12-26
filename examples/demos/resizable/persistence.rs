use super::{ResizableOptions, SplitStyle, details, named_split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    named_split(
        ResizableOptions {
            auto_save_id: Some("persistent-demo".into()),
            ..Default::default()
        },
        details(),
        ["Outline", "Article"],
        SplitStyle::Plain,
    )
}
