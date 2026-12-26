// Adapted from UI SDK's Segmented Control example (Apache-2.0).
use super::{choices, options};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::field::{Field, FieldLabel};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .flex()
        .flex_col()
        .gap_1()
        .child(FieldLabel::new().child("View"))
        .child(choices(
            options("list"),
            "View",
            &[("list", "List"), ("grid", "Grid"), ("board", "Board")],
            None,
        ))
}
