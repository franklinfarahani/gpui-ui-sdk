// Adapted from UI SDK's gesture example (Apache-2.0).
use super::gesture_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    gesture_examples::open(Example::Refresh, window, cx)
}
