// Adapted from UI SDK's Carousel example (Apache-2.0).
use super::fixtures::{SLIDES, side_controls, stack, strip, viewport_width};
use gpui::{App, IntoElement, Window, prelude::*};
use gpui_ui_sdk::carousel::{Carousel, CarouselOptions};

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions {
            default_page: 3,
            ..Default::default()
        })
        .aria_label("Featured")
        .child(side_controls(strip(SLIDES, width, width, width), "slide")),
    )
}
