// Adapted from UI SDK's collection behavior example (Apache-2.0).
use super::tree_collection_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    tree_collection_examples::open(Example::Strategies, window, cx)
}
