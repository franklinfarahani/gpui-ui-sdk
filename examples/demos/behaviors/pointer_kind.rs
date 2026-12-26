// Adapted from UI SDK's mobile utility demonstration (Apache-2.0).
use super::mobile_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    mobile_examples::open(Example::Pointer, window, cx)
}
