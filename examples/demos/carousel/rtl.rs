// Adapted from UI SDK's Carousel RTL example (Apache-2.0).
use super::fixtures::{
    CONTROL, GAP, SLIDES, content, controls, indicator, item, next, previous, stack, track_extent,
    viewport, viewport_width,
};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::carousel::{Carousel, CarouselIndicatorGroup, CarouselOptions};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions {
            rtl: true,
            // Log the mirrored viewport actions in the standalone example.
            on_page_change: Some(Rc::new(|page, _| log(format!("Slide {page}")))),
            ..Default::default()
        })
        .aria_label("مميز")
        .child(
            stack()
                .child(
                    div()
                        .debug_selector(|| "rtl-carousel-viewport".into())
                        .child(
                            viewport(width, width).aria_label("الشرائح").child(
                                content()
                                    .w(px(track_extent(width, GAP, SLIDES.len())))
                                    .children(
                                        SLIDES
                                            .into_iter()
                                            .rev()
                                            .map(|slide| item(slide, width, width)),
                                    ),
                            ),
                        ),
                )
                .child(
                    controls()
                        .flex_row_reverse()
                        .child(previous("الشريحة السابقة", "‹").w(px(CONTROL)))
                        .child(
                            CarouselIndicatorGroup::new()
                                .aria_label("اختر شريحة")
                                .flex()
                                .flex_row_reverse()
                                .items_center()
                                .gap_2()
                                .children(SLIDES.into_iter().enumerate().map(|(index, slide)| {
                                    indicator(index + 1, format!("الشريحة {slide}"))
                                })),
                        )
                        .child(next("الشريحة التالية", "›").w(px(CONTROL))),
                ),
        ),
    )
}
