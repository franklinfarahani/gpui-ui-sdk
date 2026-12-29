// Adapted from UI SDK's Carousel Align example (Apache-2.0).
use super::fixtures::{PHOTOS, controls, side_controls, stack, strip, viewport_width};
use crate::shared::styles;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::carousel::{Carousel, CarouselAlign, CarouselOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let selection = window.use_state(cx, |_, _| SharedString::from("Center"));
    let align = match selection.read(cx).as_ref() {
        "Start" => CarouselAlign::Start,
        "End" => CarouselAlign::End,
        _ => CarouselAlign::Center,
    };
    let width = viewport_width(window, 384.);
    let item = width * 0.7;
    stack()
        .child(controls().child(styles::select_control(
            "Align",
            &["Start", "Center", "End"],
            selection,
            cx,
        )))
        .child(
            Carousel::new(CarouselOptions {
                align,
                default_page: 2,
                ..Default::default()
            })
            .aria_label("Photos")
            .child(side_controls(strip(PHOTOS, width, item, item), "slide")),
        )
}
