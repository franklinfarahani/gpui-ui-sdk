// Adapted from UI SDK's color-scheme example (Apache-2.0).
use super::appearance::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    appearance::open(Example::Appearance, window, cx)
}
