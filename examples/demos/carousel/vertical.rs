// Adapted from UI SDK's Carousel Vertical example (Apache-2.0).
use super::fixtures::{
    GAP, SLIDES, content, controls, item, next, previous, stack, track_extent, viewport,
    viewport_width,
};
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::carousel::{Carousel, CarouselOptions, CarouselOrientation};

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    let height = 192.;
    let item_height = (height - GAP) / 2.;
    stack().child(
        Carousel::new(CarouselOptions {
            orientation: CarouselOrientation::Vertical,
            ..Default::default()
        })
        .aria_label("Featured")
        .child(
            stack()
                .child(
                    viewport(width, height).child(
                        content()
                            .flex_col()
                            .h(px(track_extent(item_height, GAP, SLIDES.len())))
                            .children(SLIDES.map(|slide| item(slide, width, item_height))),
                    ),
                )
                .child(
                    controls()
                        .child(previous("Previous slide", "↑"))
                        .child(next("Next slide", "↓")),
                ),
        ),
    )
}
