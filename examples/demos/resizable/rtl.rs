use super::{SplitStyle, details, styled_split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    styled_split(Default::default(), details(), SplitStyle::Reversed)
}
