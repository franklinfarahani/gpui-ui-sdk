use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::hold_examples::voice(window, cx)
}
