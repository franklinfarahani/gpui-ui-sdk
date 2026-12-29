use super::shared::{event, vertical};
use crate::shared::styles;
use gpui::{AnyElement, App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    timeline::{TimelineStatus, create_timeline_controller},
};

pub(super) fn example(window: &mut Window, cx: &mut App) -> AnyElement {
    use TimelineStatus::*;
    let controller = window
        .use_keyed_state("timeline-orders", cx, |_, _| create_timeline_controller())
        .read(cx)
        .clone();
    let jump = controller.clone();
    styles::stack()
        .gap_4()
        .child(
            styles::button(Button::new(), false)
                .self_center()
                .aria_label("Go to Current Step")
                .child(
                    div()
                        .debug_selector(|| "timeline-status-current".into())
                        .child("Go to Current Step"),
                )
                .on_click(move |_, window, cx| {
                    jump.focus(Some("shipped".into()), window, cx);
                }),
        )
        .child(
            vertical(window, true, "Order status")
                .controller(controller)
                .children(
                    [
                        (
                            "placed",
                            "Order placed",
                            "Nov 1",
                            "We received your order.",
                            Complete,
                        ),
                        (
                            "packed",
                            "Packed",
                            "Nov 2",
                            "Your items left the shelf.",
                            Complete,
                        ),
                        (
                            "shipped",
                            "Shipped",
                            "Nov 3",
                            "On its way with the carrier.",
                            Current,
                        ),
                        (
                            "delivered",
                            "Delivered",
                            "Nov 5",
                            "Expected by Thursday.",
                            Upcoming,
                        ),
                    ]
                    .map(|(key, title, time, description, status)| {
                        event(key, title, time, Some(description), Some(status), false)
                    }),
                ),
        )
        .into_any_element()
}
