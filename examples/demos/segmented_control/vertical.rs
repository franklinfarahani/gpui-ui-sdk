// Adapted from UI SDK's vertical Segmented Control example (Apache-2.0).
use super::{SegmentedControlOrientation, choices, options};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::field::{Field, FieldLabel};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let mut options = options("middle");
    options.orientation = SegmentedControlOrientation::Vertical;
    Field::new()
        .flex()
        .flex_col()
        .gap_1()
        .child(FieldLabel::new().child("Vertical alignment"))
        .child(choices(
            options,
            "Vertical alignment",
            &[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")],
            None,
        ))
}
