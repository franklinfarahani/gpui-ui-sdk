use super::example_field;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::number_input::NumberInput;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    example_field("Guests", NumberInput::new().default_value(2.).min(1.).max(8.), Some("From 1 to 8 guests."))
}
