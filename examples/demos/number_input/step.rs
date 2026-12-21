use super::example_field;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::number_input::NumberInput;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    example_field("Hours", NumberInput::new().default_value(1.5).min(0.).max(24.).step(0.25).large_step(1.).small_step(0.05), Some("Shift steps by 1. Alt steps by 0.05."))
}
