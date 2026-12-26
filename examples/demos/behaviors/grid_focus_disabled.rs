// Adapted from UI SDK's grid focus example (Apache-2.0).
use super::grid_focus_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    grid_focus_examples::open(Example::Disabled, window, cx)
}
