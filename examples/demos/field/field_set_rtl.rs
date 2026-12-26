use super::contact;
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    contact(true)
}
