// Adapted from UI SDK's Carousel RTL example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::carousel::{
    Carousel, CarouselContent, CarouselIndicator, CarouselIndicatorGroup, CarouselItem,
    CarouselNext, CarouselOptions, CarouselPrevious, CarouselViewport,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Carousel::new(CarouselOptions {
        rtl: true,
        on_page_change: Some(std::rc::Rc::new(|page, _| {
            crate::shared::log(format!("Slide {page}"));
        })),
        ..Default::default()
    })
    .aria_label("مميز")
    .child(
        CarouselViewport::new()
            .debug_selector(|| "rtl-carousel-viewport".into())
            .aria_label("الشرائح")
            .w(px(280.))
            .h(px(72.))
            .child(
                CarouselContent::new()
                    .flex()
                    .flex_none()
                    .w(px(1400.))
                    .children((1..=5).rev().map(|number| {
                        CarouselItem::new(number.to_string())
                            .flex_none()
                            .w(px(280.))
                            .h(px(72.))
                            .aria_label(format!("الشريحة {number}"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w_full()
                                    .h(px(72.))
                                    .rounded_md()
                                    .bg(colors.surface_2)
                                    .child(number.to_string()),
                            )
                    })),
            ),
    )
    .child(
        styles::row()
            .flex_row_reverse()
            .child(
                CarouselPrevious::new()
                    .aria_label("الشريحة السابقة")
                    .px_2()
                    .child("‹"),
            )
            .child(
                CarouselIndicatorGroup::new()
                    .aria_label("اختر شريحة")
                    .flex()
                    .flex_row_reverse()
                    .gap_2()
                    .children((1..=5).map(|page| {
                        CarouselIndicator::new()
                            .page(page)
                            .aria_label(format!("الشريحة {page}"))
                            .px_1()
                            .child(page.to_string())
                    })),
            )
            .child(
                CarouselNext::new()
                    .aria_label("الشريحة التالية")
                    .px_2()
                    .child("›"),
            ),
    )
}
