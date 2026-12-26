// Adapted from UI SDK's utility demonstration (Apache-2.0).
use super::color_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    color_examples::open(Example::Contrast, window, cx)
}
