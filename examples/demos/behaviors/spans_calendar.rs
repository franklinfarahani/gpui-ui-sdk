use super::span_examples::{Example, track};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    track(window, cx, Example::Calendar)
}
