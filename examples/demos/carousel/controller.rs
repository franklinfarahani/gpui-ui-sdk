// Adapted from UI SDK's Carousel Controller example (Apache-2.0).
use super::fixtures::{SLIDES, controls, next, previous, stack, strip, viewport_width};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    carousel::{Carousel, CarouselOptions, CarouselPageOptions, create_carousel_controller},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window.use_state(cx, |_, _| create_carousel_controller());
    let controller = controller.read(cx).clone();
    let width = viewport_width(window, 384.);
    let last = controller.clone();
    stack()
        .child(
            controls()
                .child(previous("Previous slide", "‹").controller(controller.clone()))
                .child(next("Next slide", "›").controller(controller.clone()))
                .child(
                    div().debug_selector(|| "carousel-last-slide".into()).child(
                        styles::button(Button::new(), false)
                            .child("Show the Last Slide")
                            .on_click(move |_, _, cx| {
                                let _ = last.set_page(5, CarouselPageOptions::default(), cx);
                            }),
                    ),
                ),
        )
        .child(
            Carousel::new(CarouselOptions {
                controller: Some(controller),
                drag: false,
                ..Default::default()
            })
            .aria_label("Featured")
            .child(strip(SLIDES, width, width, width)),
        )
}
