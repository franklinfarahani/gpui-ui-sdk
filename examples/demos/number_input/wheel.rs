use super::example_field;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::number_input::NumberInput;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    example_field("Font size", NumberInput::new().default_value(16.).min(8.).max(72.).wheel(true), Some("Scroll over the focused field to change the size."))
}
