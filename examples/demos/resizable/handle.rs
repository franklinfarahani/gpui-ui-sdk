use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::named_split(
        Default::default(),
        super::details(),
        ["Channels", "General"],
        super::SplitStyle::Grip,
    )
}
