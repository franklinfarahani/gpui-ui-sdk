// Shared layout and styling for the pinned Carousel examples.
use crate::shared::styles;
use gpui::{Div, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    carousel::{
        CarouselContent, CarouselIndicator, CarouselItem, CarouselNext, CarouselPrevious,
        CarouselViewport,
    },
    parts::{PartElement, PartSpec},
};

pub(super) const PHOTOS: [&str; 6] = ["Dunes", "Forest", "Glacier", "Canyon", "Meadow", "Harbor"];
pub(super) const SLIDES: [&str; 5] = ["1", "2", "3", "4", "5"];
pub(super) const GAP: f32 = 16.;
pub(super) const CONTROL: f32 = 32.;
const CONTROL_GAP: f32 = 8.;

pub(super) fn width(window: &Window, max: f32) -> f32 {
    (f32::from(window.viewport_size().width) - 16.).clamp(0., max)
}

pub(super) fn viewport_width(window: &Window, max: f32) -> f32 {
    (width(window, max) - 2. * (CONTROL + CONTROL_GAP)).max(1.)
}

pub(super) fn stack() -> Div {
    styles::stack().items_center()
}

pub(super) fn controls() -> Div {
    styles::row().justify_center()
}

pub(super) fn control<P: PartSpec>(part: PartElement<P>) -> PartElement<P> {
    let colors = styles::colors();
    part.flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(CONTROL))
        .px_2()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.surface_1)
}

pub(super) fn previous(label: &'static str, icon: &'static str) -> CarouselPrevious {
    control(CarouselPrevious::new())
        .aria_label(label)
        .child(icon)
}

pub(super) fn next(label: &'static str, icon: &'static str) -> CarouselNext {
    control(CarouselNext::new()).aria_label(label).child(icon)
}

pub(super) fn side_controls(viewport: CarouselViewport, unit: &'static str) -> Div {
    let (prev, next_label) = if unit == "page" {
        ("Previous page", "Next page")
    } else {
        ("Previous slide", "Next slide")
    };
    controls()
        .child(previous(prev, "‹").w(px(CONTROL)))
        .child(viewport)
        .child(next(next_label, "›").w(px(CONTROL)))
}

pub(super) fn content() -> CarouselContent {
    CarouselContent::new().flex().flex_none().gap(px(GAP))
}

pub(super) fn track_extent(item: f32, gap: f32, count: usize) -> f32 {
    item * count as f32 + gap * count.saturating_sub(1) as f32
}

pub(super) fn viewport(width: f32, height: f32) -> CarouselViewport {
    CarouselViewport::new()
        .debug_selector(|| "carousel-viewport".to_owned())
        .aria_label("Slides")
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded_md()
}

pub(super) fn tile(label: &'static str) -> Div {
    let colors = styles::colors();
    div()
        .relative()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.surface_2)
        .text_size(px(32.))
        .line_height(px(34.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(label)
}

pub(super) fn item(label: &'static str, width: f32, height: f32) -> CarouselItem {
    CarouselItem::new(label)
        .aria_label(label)
        .flex_none()
        .w(px(width))
        .h(px(height))
        .with_state(move |item, state| {
            item.child(tile(label).opacity(if state.in_view { 1. } else { 0.4 }))
        })
}

pub(super) fn strip<const N: usize>(
    labels: [&'static str; N],
    width: f32,
    item_width: f32,
    height: f32,
) -> CarouselViewport {
    viewport(width, height).child(
        content().w(px(track_extent(item_width, GAP, N))).children(
            labels
                .into_iter()
                .map(|label| item(label, item_width, height)),
        ),
    )
}

pub(super) fn indicator(page: usize, label: impl Into<gpui::SharedString>) -> CarouselIndicator {
    CarouselIndicator::new()
        .page(page)
        .aria_label(label)
        .with_state(|indicator, state| {
            let colors = styles::colors();
            indicator
                .flex_none()
                .h(px(8.))
                .w(px(if state.selected { 20. } else { 8. }))
                .rounded_full()
                .border_1()
                .border_color(if state.selected {
                    colors.ink
                } else {
                    colors.line
                })
                .bg(if state.selected {
                    colors.ink
                } else {
                    colors.surface_1
                })
        })
}
