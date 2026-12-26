// Adapted from UI SDK's tree reorder example (Apache-2.0).
use super::drag_tree_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_tree_examples::open(Example::Folders, window, cx)
}
