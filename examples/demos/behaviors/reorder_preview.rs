// Adapted from UI SDK's drag preview example (Apache-2.0).
use super::drag_preview_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_preview_examples::open(Example::Reorder, window, cx)
}
