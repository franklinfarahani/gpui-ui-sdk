// Adapted from UI SDK's spatial movement example (Apache-2.0).
use super::spatial_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    spatial_examples::open(Example::Shelves, window, cx)
}
