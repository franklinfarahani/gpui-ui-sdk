// Adapted from UI SDK’s Accordion disabled example (Apache-2.0).
use super::{Accordion, item};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new().w_full().children([
        item(
            "access",
            "Can I access my account history?",
            "Yes. Every order and payment from the last five years is in your account.",
        ),
        super::section(
            super::AccordionItem::new().value("premium").disabled(true),
            "Premium feature information",
            "Premium includes priority support and early access to new features.",
        ),
        item(
            "email",
            "How do I update my email address?",
            "Open Settings, then Account, and change it there. We'll send a confirmation link.",
        ),
    ])
}
