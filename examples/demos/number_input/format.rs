use super::{example_field, formatted};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{number::NumberStyle, number_input::NumberInput};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div().flex().flex_col().gap(px(10.)).children([
        ("Price", 19.99, 0.01, NumberStyle::Currency("USD".into())),
        ("Discount", 0.15, 0.01, NumberStyle::Percent),
        ("Weight", 2.5, 0.1, NumberStyle::Unit("kilogram".into())),
    ].map(|(label, value, step, style)| {
        example_field(label, NumberInput::new().id(label).default_value(value).min(0.).step(step).format(formatted(style)), None)
    }))
}
