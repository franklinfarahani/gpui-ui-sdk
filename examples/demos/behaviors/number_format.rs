// Adapted from UI SDK's utility demonstration (Apache-2.0).
use super::number_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    number_examples::open(Example::Format, window, cx)
}
