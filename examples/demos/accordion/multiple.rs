// Adapted from UI SDK’s Accordion multiple example (Apache-2.0).
use super::item;
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::frame().child(
        super::root()
            .multiple(true)
            .default_value(["notifications"])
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
            ]),
    )
}
