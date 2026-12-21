use super::example_field;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::number_input::NumberInput;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    example_field("Tickets", NumberInput::new().default_value(2.).min(1.), Some("One ticket per person."))
}
