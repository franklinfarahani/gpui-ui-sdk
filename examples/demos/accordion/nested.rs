// Adapted from UI SDK’s Accordion nested example (Apache-2.0).
use super::{item, section};
use gpui::{App, Window, prelude::*};
pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::frame().child(
        super::root()
            .default_value(["notifications"])
            .child(item(
                "profile",
                "Profile",
                "Your name, photo and the email address people see.",
            ))
            .child(section(
                super::row("notifications"),
                "Notifications",
                super::root()
                    .id("notifications")
                    .border_t_0()
                    .multiple(true)
                    .child(item(
                        "email",
                        "Email",
                        "A weekly digest, and mentions as they happen.",
                    ))
                    .child(
                        item(
                            "push",
                            "Push",
                            "Direct messages and replies to your comments.",
                        )
                        .border_b_0(),
                    ),
            ))
            .child(section(
                super::row("billing"),
                "Billing",
                super::root()
                    .id("billing")
                    .border_t_0()
                    .multiple(true)
                    .child(item(
                        "payment",
                        "Payment methods",
                        "A Visa card ending in 4242, used for every renewal.",
                    ))
                    .child(
                        item(
                            "invoices",
                            "Invoices",
                            "Download a PDF of any invoice from the last two years.",
                        )
                        .border_b_0(),
                    ),
            )),
    )
}
