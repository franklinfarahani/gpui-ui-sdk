// Adapted from UI SDK's Core guide example (Apache-2.0).
use crate::shared::core::kernel_recipes::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    kernel_recipes::open(Example::Dispatch, window, cx)
}
