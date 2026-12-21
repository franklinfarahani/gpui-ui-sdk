use super::control;
use crate::shared::log;
use gpui::{App, Window, Role, div, prelude::*, px};
use gpui_ui_sdk::number_input::{NumberInput, NumberInputGroup, NumberInputScrubArea};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div().id("number-scrub-fields").role(Role::Group).aria_label("Position and size").flex().flex_col().gap(px(6.))
        .child("Position and size")
        .children([
            ("X position", "X", 120., None),
            ("Y position", "Y", 48., None),
            ("Width", "W", 320., Some(0.)),
            ("Height", "H", 240., Some(0.)),
        ].map(|(label, handle, value, min)| {
            let input = NumberInput::new().id(label).default_value(value).on_value_commit(move |value, _| {
                log(format!("{label} {}", value.map_or_else(|| "empty".into(), |value| value.to_string())));
            });
            let input = if let Some(min) = min { input.min(min) } else { input };
            input.child(NumberInputGroup::new().flex().items_center().child(
                NumberInputScrubArea::new().w(px(30.)).pixels_per_step(1.).child(handle)
            ).child(control(label)))
        }))
}
