// Adapted from UI SDK's canvas example (Apache-2.0).
use super::canvas_viewport_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    canvas_viewport_examples::open(Example::Whiteboard, window, cx)
}
