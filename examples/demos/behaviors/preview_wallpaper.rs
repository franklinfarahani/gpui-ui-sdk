use super::preview_examples::{Example, preview};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preview(window, cx, Example::Wallpaper)
}
