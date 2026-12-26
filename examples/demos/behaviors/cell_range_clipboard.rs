use super::range_examples::{Example, example as range};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    range(Example::Clipboard, window, cx)
}
