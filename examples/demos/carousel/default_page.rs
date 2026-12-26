// Adapted from UI SDK's carousel example (Apache-2.0).
use super::fixtures::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    fixtures::open(Example::DefaultPage, window, cx)
}
