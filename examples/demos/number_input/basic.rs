use super::input_group;
use crate::shared::log;
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    number_input::{NumberInput, NumberInputScrubArea, NumberInputScrubAreaCursor},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new().child(
        NumberInput::new()
            .default_value(1.)
            .min(1.)
            .flex().flex_col().gap(px(6.))
            .on_value_commit(|value, _| {
                log(format!("Quantity {}", value.map_or_else(|| "empty".into(), |value| value.to_string())));
            })
            .child(
                NumberInputScrubArea::new()
                    .pixels_per_step(4.)
                    .child(FieldLabel::new().child("Quantity"))
                    .child(NumberInputScrubAreaCursor::new().absolute().size_0()),
            )
            .child(input_group("Quantity")),
    )
}
