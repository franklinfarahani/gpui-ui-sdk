// Adapted from UI SDK's Carousel Autoplay example (Apache-2.0).
use super::fixtures::{PHOTOS, control, side_controls, stack, strip, viewport_width};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::carousel::{
    Carousel, CarouselOptions, CarouselPlayToggle, CarouselPlayingChangeReason,
};
use std::{rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, _: &mut App) -> impl IntoElement {
    let width = viewport_width(window, 384.);
    stack().child(
        Carousel::new(CarouselOptions {
            default_playing: true,
            interval: Duration::from_secs(4),
            on_playing_change: Some(Rc::new(|playing, details| {
                use CarouselPlayingChangeReason as Reason;
                let reason = match details.reason {
                    Reason::Imperative => "imperative",
                    Reason::ItemPress => "item-press",
                    Reason::ListNavigation => "list-navigation",
                    Reason::NextPress => "next-press",
                    Reason::PreviousPress => "previous-press",
                    Reason::Scroll => "scroll",
                    Reason::Swipe => "swipe",
                    Reason::FocusIn => "focus-in",
                    Reason::TogglePress => "toggle-press",
                };
                let action = if playing { "Playing" } else { "Stopped" };
                log(format!("{action} ({reason})"));
            })),
            ..Default::default()
        })
        .aria_label("Photos")
        .child(
            stack()
                .child(div().debug_selector(|| "carousel-play".into()).child(
                    control(CarouselPlayToggle::new()).with_state(|toggle, state| {
                        toggle.child(if state.playing { "Pause" } else { "Play" })
                    }),
                ))
                .child(side_controls(strip(PHOTOS, width, width, width), "slide")),
        ),
    )
}
