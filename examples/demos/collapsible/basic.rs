use super::{Collapsible, CollapsiblePanel, card};
use gpui::{App, IntoElement, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    card(
        Collapsible::new(),
        "Order #4189",
        Some("3 items, $84.00"),
        CollapsiblePanel::new().children(
            [
                ("Linen shirt", "$48.00"),
                ("Canvas tote", "$18.00"),
                ("Wool socks", "$18.00"),
            ]
            .map(|(name, price)| {
                div()
                    .flex()
                    .justify_between()
                    .p_2()
                    .child(name)
                    .child(price)
            }),
        ),
    )
}
