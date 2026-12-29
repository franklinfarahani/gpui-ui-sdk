// Adapted from UI SDK's Carousel Thumbnails example (Apache-2.0).
use super::fixtures::{PHOTOS, content, stack, strip, track_extent, viewport, viewport_width};
use crate::shared::styles;
use gpui::{App, ScrollHandle, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    carousel::{Carousel, CarouselItem, CarouselOptions, CarouselSlidesPerPage},
};
use std::rc::Rc;

const THUMBNAIL_GAP: f32 = 8.;

// Scroll only as far as the nearest edge of the selected thumbnail.
fn reveal(strip: &ScrollHandle, selected: usize, width: f32, item_width: f32) {
    let left = (selected - 1) as f32 * (item_width + THUMBNAIL_GAP);
    let current = -f32::from(strip.offset().x);
    let next = current.clamp((left + item_width - width).min(left), left);
    strip.set_offset(gpui::point(px(-next), px(0.)));
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let selection = window.use_state(cx, |_, _| 1);
    let page = *selection.read(cx);
    let strip_scroll = window.use_state(cx, |_, _| ScrollHandle::new());
    let strip_scroll = strip_scroll.read(cx).clone();
    let width = viewport_width(window, 384.);
    let item_width = ((width - 3. * THUMBNAIL_GAP) / 4.).max(1.);
    let shown = selection.clone();
    let thumbnails = strip_scroll.clone();
    let async_window = window.to_async(cx);

    stack()
        .child(
            Carousel::new(CarouselOptions {
                page: Some(page),
                on_page_change: Some(Rc::new(move |next, _| {
                    let shown = shown.clone();
                    let thumbnails = thumbnails.clone();
                    async_window
                        .spawn(async move |cx| {
                            let _ = cx.update(|_, cx| {
                                shown.write(cx, next);
                                reveal(&thumbnails, next, width, item_width);
                            });
                        })
                        .detach();
                })),
                ..Default::default()
            })
            .id("carousel-gallery")
            .aria_label("Photos")
            .child(
                div()
                    .debug_selector(|| "carousel-gallery-viewport".into())
                    .child(strip(PHOTOS, width, width, width)),
            ),
        )
        .child(
            Carousel::new(CarouselOptions {
                drag_free: true,
                slides_per_page: CarouselSlidesPerPage::Auto,
                ..Default::default()
            })
            .id("carousel-thumbnails")
            .aria_label("Thumbnails")
            .child(
                div()
                    .debug_selector(|| "carousel-thumbnails-viewport".into())
                    .child(
                        viewport(width, 56.)
                            .track_scroll(&strip_scroll)
                            .aria_label("Thumbnails")
                            .child(
                                content()
                                    .w(px(track_extent(item_width, THUMBNAIL_GAP, PHOTOS.len())))
                                    .gap(px(THUMBNAIL_GAP))
                                    .children(PHOTOS.into_iter().enumerate().map(
                                        |(index, photo)| {
                                            let next = index + 1;
                                            let selection = selection.clone();
                                            CarouselItem::new(format!("thumbnail-{photo}"))
                                                .aria_label(photo)
                                                .flex_none()
                                                .w(px(item_width))
                                                .h(px(56.))
                                                .py(px(4.))
                                                .child(
                                                    Button::new()
                                                        .on_click(move |_, _, cx| {
                                                            selection.write(cx, next);
                                                        })
                                                        .render(move |props, _, _, _| {
                                                            let colors = styles::colors();
                                                            props
                                                                .apply(
                                                                    div()
                                                                        .w(px(item_width))
                                                                        .h(px(48.))
                                                                        .flex()
                                                                        .items_center()
                                                                        .justify_center()
                                                                        .rounded_md()
                                                                        .border_1()
                                                                        .border_color(colors.line)
                                                                        .text_xs()
                                                                        .text_color(
                                                                            if next == page {
                                                                                colors.paper
                                                                            } else {
                                                                                colors.ink
                                                                            },
                                                                        )
                                                                        .bg(if next == page {
                                                                            colors.ink
                                                                        } else {
                                                                            colors.surface_1
                                                                        })
                                                                        .child(photo),
                                                                )
                                                                .debug_selector(move || {
                                                                    format!(
                                                                        "carousel-thumbnail-{next}"
                                                                    )
                                                                })
                                                                .aria_label(photo)
                                                                .aria_toggled((next == page).into())
                                                        }),
                                                )
                                        },
                                    )),
                            ),
                    ),
            ),
        )
}
