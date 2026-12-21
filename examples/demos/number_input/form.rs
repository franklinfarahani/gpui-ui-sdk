use super::{example_field, formatted};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    form::Form,
    number::NumberStyle,
    number_input::NumberInput,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div().flex().flex_col().gap(px(8.))
        .child(
            Form::new().id("order").flex().flex_col().gap(px(8.))
                .on_submit(|data, _, _| {
                    let entries = data.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>();
                    log(format!("Submitted {}", entries.join("&")));
                })
                .child(example_field("Quantity", NumberInput::new().id("quantity").name("quantity").default_value(2.).min(1.), None))
                .child(example_field("Tip", NumberInput::new().id("tip").name("tip").default_value(4.5).min(0.).step(0.5).format(formatted(NumberStyle::Currency("USD".into()))), None)),
        )
        .child(example_field("Gift cards", NumberInput::new().id("gift-cards").name("gift-cards").form("order").default_value(0.).min(0.), None))
        .child(div().flex().gap(px(8.))
            .child(styles::button(Button::new().r#type(ButtonType::Reset).form("order"), false).child("Reset"))
            .child(styles::button(Button::new().r#type(ButtonType::Submit).form("order"), true).child("Save")))
}
