use super::{ScrollArea, area};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    area(ScrollArea::new().rtl(true), true, false, true)
}
