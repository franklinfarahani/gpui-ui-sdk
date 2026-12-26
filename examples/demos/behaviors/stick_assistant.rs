// Adapted from UI SDK's collection behavior example (Apache-2.0).
use super::stick_stream_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    stick_stream_examples::open(Example::Assistant, window, cx)
}
