use crate::shared::styles;
use gpui::{App, IntoElement, Window, div, prelude::*};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let early = window.use_keyed_state("danger-early", cx, |_, _| None);
    let colors = styles::colors();
    div()
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(colors.danger)
        .bg(colors.surface_1)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .px_4()
                .py_3()
                .bg(colors.tint)
                .child("Danger Zone")
                .child(
                    styles::hint().child("These actions affect everyone who works on Launch Site."),
                ),
        )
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
            Some(&early),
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
            Some(&early),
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
            Some(&early),
        ))
}
