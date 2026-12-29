// Adapted from UI SDK's Carousel Indicators example (Apache-2.0).
use super::fixtures::{PHOTOS, indicator, stack, strip, viewport_width};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::carousel::{Carousel, CarouselIndicatorGroup, CarouselOptions};

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions::default())
            .aria_label("Photos")
            .child(
                stack().child(strip(PHOTOS, width, width, width)).child(
                    CarouselIndicatorGroup::new()
                        .aria_label("Choose a photo")
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(
                            PHOTOS
                                .into_iter()
                                .enumerate()
                                .map(|(index, photo)| indicator(index + 1, photo)),
                        ),
                ),
            ),
    )
}
