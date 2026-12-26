// Adapted from UI SDK's focus recovery example (Apache-2.0).
use super::focus_recovery_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    focus_recovery_examples::open(Example::Recipients, window, cx)
}
