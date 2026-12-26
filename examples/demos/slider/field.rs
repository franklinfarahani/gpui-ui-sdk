use super::slider;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldDescription, FieldLabel},
    slider::Slider,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .flex()
        .flex_col()
        .gap_1()
        .child(FieldLabel::new().child("Volume"))
        .child(slider(
            "Setting",
            Slider::new().default_value(0.3).max(1.).step(0.01).format(
                gpui_ui_sdk::number::NumberFormat::Custom(&|value| format!("{:.0}%", value * 100.)),
            ),
            &["Volume"],
        ))
        .child(FieldDescription::new().child("Adjust the output volume."))
}
