// Adapted from UI SDK's roving focus example (Apache-2.0).
use super::roving_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    roving_examples::open(Example::Reactions, window, cx)
}
