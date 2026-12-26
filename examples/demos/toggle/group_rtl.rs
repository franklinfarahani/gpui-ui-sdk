use super::group::button;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toggle::{ToggleGroup, ToggleGroupOptions};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    ToggleGroup::with_options(ToggleGroupOptions {
        multiple: true,
        rtl: true,
        ..Default::default()
    })
    .aria_label("تنسيق النص")
    .flex()
    .flex_row_reverse()
    .gap_1()
    .child(button("bold", "عريض", "B", false))
    .child(button("italic", "مائل", "I", false))
    .child(button("underline", "تسطير", "U", false))
}
