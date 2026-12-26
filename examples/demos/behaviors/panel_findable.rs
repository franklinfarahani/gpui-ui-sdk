// Adapted from UI SDK's bind-panel example (Apache-2.0).
use super::panel_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    panel_examples::open(Example::Findable, window, cx)
}
