use super::group::button;
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_row_reverse()
        .items_center()
        .gap_2()
        .child(button("pin", "تثبيت", "📌", false))
        .child("تثبيت العنصر")
}
