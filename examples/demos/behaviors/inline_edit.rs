use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_list::example(window, cx, false)
}
