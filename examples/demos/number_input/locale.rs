use super::{example_field, formatted};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{number::NumberStyle, number_input::NumberInput};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let mut inr = formatted(NumberStyle::Currency("INR".into()));
    inr.maximum_fraction_digits = Some(0);
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(example_field(
            "Preis",
            NumberInput::new()
                .id("price")
                .default_value(1234.5)
                .min(0.)
                .step(0.01)
                .locale("de-DE")
                .format(formatted(NumberStyle::Currency("EUR".into()))),
            Some("Formatted for de-DE."),
        ))
        .child(example_field(
            "Budget",
            NumberInput::new()
                .id("budget")
                .default_value(1234567.)
                .min(0.)
                .step(1000.)
                .locale("en-IN")
                .format(inr),
            Some("Formatted for en-IN."),
        ))
}
