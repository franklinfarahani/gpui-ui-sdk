use super::{Collapsible, disclosure};
use gpui::{App, IntoElement, Styled, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    disclosure(Collapsible::new().text_right(), false, false)
}
