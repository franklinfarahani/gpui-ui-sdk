// Adapted from UI SDK's animate-in example (Apache-2.0).
use super::animated_items::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    animated_items::open(Example::Newsletter, window, cx)
}
