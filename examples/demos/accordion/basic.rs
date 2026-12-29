// Adapted from UI SDK’s Accordion basic example (Apache-2.0).
use super::{frame, item, root, row, section};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    frame().child(root().default_value(["shipping"]).children([
        section(
            row("shipping"),
            "What are your shipping options?",
            styles::stack()
                .child("We offer standard (5 to 7 days), express (2 to 3 days) and overnight shipping.")
                .child("Every order ships with tracking, and orders over $50 ship free."),
        ),
        item(
            "returns",
            "What is your return policy?",
            "Return any unused item in its original packaging within 30 days. Refunds arrive within 5 to 7 business days.",
        ),
        item(
            "support",
            "How can I reach support?",
            "Write to us by email or chat, or call us. We answer within 24 hours on business days.",
        ),
    ]))
}
