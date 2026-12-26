use super::line;
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .max_w(gpui::px(320.))
        .text_right()
        .child("الحساب")
        .child(line())
        .child("الإعدادات")
}
