// Adapted from UI SDK's Field Set example (Apache-2.0).
use super::{Input, text_field};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::field::{FieldGroup, FieldSet, FieldSetDescription, FieldSetLegend};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    FieldSet::new()
        .flex()
        .flex_col()
        .gap_2()
        .child(FieldSetLegend::new().child("Address"))
        .child(
            FieldSetDescription::new()
                .text_sm()
                .child("We need your address to deliver your order."),
        )
        .child(
            FieldGroup::new()
                .flex()
                .flex_col()
                .gap_2()
                .child(text_field("street", "Street address", Input::new()))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(text_field("city", "City", Input::new()))
                        .child(text_field("postal-code", "Postal code", Input::new())),
                ),
        )
}
