use super::horizontal;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldDescription, FieldLabel},
    number::{NumberFormat, NumberFormatOptions, NumberStyle},
    slider::Slider,
};

use std::sync::LazyLock;

static PERCENT: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Percent,
    ..Default::default()
});

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .max_w(px(320.))
        .child(horizontal(
            div().flex().child(FieldLabel::new().child("Volume")),
            Slider::new()
                .default_value(0.3)
                .max(1.)
                .step(0.01)
                .format(NumberFormat::Options(&PERCENT)),
            &["Volume"],
        ))
        .child(FieldDescription::new().child("How loud notifications play."))
}
