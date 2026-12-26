use gpui::{App, IntoElement, Window, div, prelude::*};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child("Danger Zone")
        .child(super::hold_examples::confirm(
            window,
            cx,
            super::hold_examples::Confirmation {
                key: "reset",
                title: "Reset analytics",
                description: "Clear every chart and start counting from zero.",
                label: "Hold to Reset",
                done: "Analytics were reset.",
                duration: Duration::from_secs(1),
            },
        ))
        .child(super::hold_examples::confirm(
            window,
            cx,
            super::hold_examples::Confirmation {
                key: "archive",
                title: "Archive project",
                description: "Hide it from the dashboard and pause deployments.",
                label: "Hold to Archive",
                done: "Launch Site is archived.",
                duration: Duration::from_secs(1),
            },
        ))
        .child(super::hold_examples::confirm(
            window,
            cx,
            super::hold_examples::Confirmation {
                key: "delete",
                title: "Delete project",
                description: "Remove Launch Site and its 12 deployments.",
                label: "Hold to Delete",
                done: "Launch Site will be deleted in 30 days.",
                duration: Duration::from_secs(2),
            },
        ))
}
