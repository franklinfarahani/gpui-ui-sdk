use super::slider;
use crate::shared::styles;
use gpui::{App, Div, IntoElement, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    number::{NumberFormat, NumberFormatOptions},
    slider::Slider,
};
use std::sync::LazyLock;

static YEAR: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    grouping: false,
    ..Default::default()
});

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(slider_with_ticks(
            "Year",
            Slider::new()
                .min(1990.)
                .max(2030.)
                .step(5.)
                .default_value(2010.)
                .format(NumberFormat::Options(&YEAR)),
            9,
        ))
        .child(slider_with_ticks(
            "Opacity",
            Slider::new().max(1.).step(0.05).default_value(0.5),
            21,
        ))
}

fn slider_with_ticks(label: &'static str, root: Slider, count: usize) -> Div {
    let line = styles::colors().line;
    div()
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(320.))
        .child(slider(label, root, &[label]))
        .child(
            div()
                .flex()
                .mt(px(-4.))
                .justify_between()
                .h(px(5.))
                .children((0..count).map(|_| div().w(px(1.)).h_full().bg(line))),
        )
}
