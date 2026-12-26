use super::swipe_examples::{Demo, rows};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    rows(window, cx, Demo::Groceries)
}
