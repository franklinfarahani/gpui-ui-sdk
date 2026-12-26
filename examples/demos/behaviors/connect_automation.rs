// Adapted from UI SDK's canvas example (Apache-2.0).
use super::canvas_connect_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    canvas_connect_examples::open(Example::Automation, window, cx)
}
