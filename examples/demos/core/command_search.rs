// Adapted from UI SDK's text matching example (Apache-2.0).
use super::command_search_panel;
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    command_search_panel::open(false, window, cx)
}
