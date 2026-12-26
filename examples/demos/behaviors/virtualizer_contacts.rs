// Adapted from UI SDK's virtualizer example (Apache-2.0).
use super::virtualizer_secondary::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    virtualizer_secondary::open(Example::Contacts, window, cx)
}
