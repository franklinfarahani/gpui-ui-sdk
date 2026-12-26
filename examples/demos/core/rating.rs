// Adapted from UI SDK's Core guide example (Apache-2.0).
use super::rating_recipes::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    rating_recipes::open(Example::Rating, window, cx)
}
