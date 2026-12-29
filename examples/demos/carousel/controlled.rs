// Adapted from UI SDK's Carousel Controlled example (Apache-2.0).
use super::fixtures::{SLIDES, side_controls, stack, strip, viewport_width};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::carousel::{Carousel, CarouselOptions, CarouselPageChangeReason};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let page = window.use_state(cx, |_, _| 1);
    let current_page = *page.read(cx);
    let async_window = window.to_async(cx);
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions {
            page: Some(current_page),
            on_page_change: Some(Rc::new(move |next, details| {
                use CarouselPageChangeReason as Reason;
                let reason = match details.reason {
                    Reason::Imperative => "imperative",
                    Reason::ItemPress => "item-press",
                    Reason::ListNavigation => "list-navigation",
                    Reason::NextPress => "next-press",
                    Reason::PreviousPress => "previous-press",
                    Reason::Scroll => "scroll",
                    Reason::Swipe => "swipe",
                    Reason::ContentResize => "content-resize",
                    Reason::Timeout => "timeout",
                };
                log(format!("Page {next} ({reason})"));
                let page = page.clone();
                async_window
                    .spawn(async move |cx| {
                        let _ = cx.update(|_, cx| page.write(cx, next));
                    })
                    .detach();
            })),
            ..Default::default()
        })
        .aria_label("Featured")
        .child(side_controls(strip(SLIDES, width, width, width), "slide")),
    )
}
