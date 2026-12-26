// Adapted from UI SDK's keep-focus example (Apache-2.0).
use super::keep_focus_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    keep_focus_examples::open(Example::Priorities, window, cx)
}
