use super::{control, field, formatted};
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::{number::NumberStyle, number_input::{NumberInput, NumberInputDecrement, NumberInputGroup, NumberInputIncrement}};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    field(
        "Temperature",
        NumberInput::new().default_value(-2.).min(-20.).max(40.)
            .format(formatted(NumberStyle::Unit("celsius".into())))
            .child(
                NumberInputGroup::new().flex().gap(px(8.))
                    .child(NumberInputDecrement::new().aria_label("Colder")
                        .with_state(|button, state| button.child(if state.at_bound { "Min" } else { "−" })))
                    .child(control("Temperature"))
                    .child(NumberInputIncrement::new().aria_label("Warmer")
                        .with_state(|button, state| button.child(if state.at_bound { "Max" } else { "+" }))),
            ),
        None,
    )
}
