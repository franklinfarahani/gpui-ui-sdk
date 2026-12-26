// Adapted from UI SDK's Separator stats example (Apache-2.0).
use super::vertical_line;
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let stat = |value, label| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(value)
            .child(div().text_sm().child(label))
    };
    div()
        .flex()
        .items_stretch()
        .gap_3()
        .child(stat("24", "Projects"))
        .child(vertical_line())
        .child(stat("1,280", "Followers"))
        .child(vertical_line())
        .child(stat("312", "Following"))
}
