// Adapted from UI SDK's pointer drag example (Apache-2.0).
use super::drag_pointer_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_pointer_examples::open(Example::Collapse, window, cx)
}
