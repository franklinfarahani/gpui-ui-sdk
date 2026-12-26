// Adapted from UI SDK's collection behavior example (Apache-2.0).
use super::scroll_picker_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    scroll_picker_examples::open(Example::Birthday, window, cx)
}
