// Adapted from UI SDK’s date-locale example (Apache-2.0).
use crate::shared::behaviors::date_examples::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    date_examples::open(Example::Locale, window, cx)
}
