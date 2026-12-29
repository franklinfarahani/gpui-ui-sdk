// Adapted from UI SDK's Carousel Progress example (Apache-2.0).
use super::fixtures::{SLIDES, side_controls, stack, strip, viewport_width};
use crate::shared::{log, styles};
use gpui::{App, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::carousel::{Carousel, CarouselOptions, create_carousel_controller};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window.use_state(cx, |_, _| create_carousel_controller());
    let controller = controller.read(cx).clone();
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions {
            controller: Some(controller.clone()),
            on_page_change_complete: Some(Rc::new(|page| log(format!("Rested on slide {page}")))),
            ..Default::default()
        })
        .aria_label("Featured")
        .with_state(move |root, _| {
            let progress = controller.get_progress();
            let colors = styles::colors();
            root.child(
                stack()
                    .child(side_controls(strip(SLIDES, width, width, width), "slide"))
                    .child(
                        div()
                            .id("carousel-progress")
                            .debug_selector(|| "carousel-progress".into())
                            .role(Role::ProgressIndicator)
                            .aria_label("Scroll progress")
                            .aria_min_numeric_value(0.)
                            .aria_max_numeric_value(100.)
                            .aria_numeric_value(f64::from(progress) * 100.)
                            .w(px(width))
                            .h(px(4.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(colors.line)
                            .child(
                                div()
                                    .debug_selector(|| "carousel-progress-value".into())
                                    .w(px(width * progress))
                                    .h_full()
                                    .bg(colors.ink),
                            ),
                    ),
            )
        }),
    )
}
