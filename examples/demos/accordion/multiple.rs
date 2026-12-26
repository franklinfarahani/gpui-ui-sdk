// Adapted from UI SDK’s Accordion multiple example (Apache-2.0).
use super::{Accordion, item};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new()
        .multiple(true)
        .default_value(["notifications"])
        .w_full()
        .children([
            item(
                "notifications",
                "Notification settings",
                "Choose what we email you about, and how often.",
            ),
            item(
                "privacy",
                "Privacy and security",
                "Turn on two-factor authentication and review signed-in devices.",
            ),
            item(
                "billing",
                "Billing and subscription",
                "Update your payment method and download past invoices.",
            ),
        ])
}
