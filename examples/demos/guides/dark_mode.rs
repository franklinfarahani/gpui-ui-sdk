use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    crate::shared::behaviors::appearance::open(crate::shared::behaviors::appearance::Example::Guide, window, cx)
}
