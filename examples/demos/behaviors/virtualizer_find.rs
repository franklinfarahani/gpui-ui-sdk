use super::virtualizer_examples;
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    virtualizer_examples::invoices(window, cx)
}
