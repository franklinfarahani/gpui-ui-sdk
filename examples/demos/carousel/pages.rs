// Adapted from UI SDK's Carousel Pages example (Apache-2.0).
use super::fixtures::{GAP, indicator, side_controls, stack, strip, viewport_width};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::carousel::{
    Carousel, CarouselIndicatorGroup, CarouselOptions, CarouselSlidesPerPage,
};

const PRODUCTS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 512.);
    let item = ((width - 2. * GAP) / 3.).max(1.);
    stack().child(
        Carousel::new(CarouselOptions {
            slides_per_page: CarouselSlidesPerPage::Fixed(3),
            ..Default::default()
        })
        .aria_label("Products")
        .child(
            stack()
                .child(side_controls(strip(PRODUCTS, width, item, item), "page"))
                .child(
                    CarouselIndicatorGroup::new()
                        .aria_label("Choose a page")
                        .with_state(|group, state| {
                            group.flex().items_center().gap_2().children(
                                (1..=state.page_count.unwrap_or(3))
                                    .map(|page| indicator(page, format!("Page {page}"))),
                            )
                        }),
                ),
        ),
    )
}
