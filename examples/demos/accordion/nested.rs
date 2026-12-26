// Adapted from UI SDK’s Accordion nested example (Apache-2.0).
use super::{Accordion, AccordionItem, item, section};
use gpui::{App, Window, prelude::*};
pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new()
        .default_value(["notifications"])
        .child(item(
            "profile",
            "Profile",
            "Your name, photo and the email address people see.",
        ))
        .child(section(
            AccordionItem::new().value("notifications"),
            "Notifications",
            Accordion::new()
                .id("notifications")
                .pl_3()
                .child(item(
                    "email",
                    "Email",
                    "A weekly digest, and mentions as they happen.",
                ))
                .child(item(
                    "push",
                    "Push",
                    "Direct messages and replies to your comments.",
                )),
        ))
        .child(section(
            AccordionItem::new().value("billing"),
            "Billing",
            Accordion::new()
                .id("billing")
                .pl_3()
                .child(item(
                    "payment",
                    "Payment methods",
                    "A Visa card ending in 4242, used for every renewal.",
                ))
                .child(item(
                    "invoices",
                    "Invoices",
                    "Download a PDF of any invoice from the last two years.",
                )),
        ))
}
