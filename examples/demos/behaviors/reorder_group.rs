// Adapted from UI SDK's drag movement example (Apache-2.0).
use super::drag_movement_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_movement_examples::open(Example::Backlog, window, cx)
}
