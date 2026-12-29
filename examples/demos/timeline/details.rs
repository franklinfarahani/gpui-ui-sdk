use super::shared::{event, vertical};
use crate::shared::styles;
use gpui::{AnyElement, App, Window, div, prelude::*, px};
use gpui_ui_sdk::collapsible::{Collapsible, CollapsiblePanel, CollapsibleTrigger};

pub(super) fn example(window: &mut Window, _: &mut App) -> AnyElement {
    const RELEASES: &[(&str, &str, &str, [&str; 2])] = &[
        (
            "Version 2.4",
            "October 28",
            "Faster search and resumable uploads.",
            [
                "Search now matches file contents, not only names.",
                "Uploads resume after the connection drops.",
            ],
        ),
        (
            "Version 2.3",
            "September 30",
            "Shared links and a new sidebar.",
            [
                "Shared links remember the folder they were opened from.",
                "The sidebar collapses to icons on narrow screens.",
            ],
        ),
        (
            "Version 2.2",
            "August 26",
            "Dark mode follows your system.",
            [
                "Dark mode follows the system setting.",
                "Avatars are sharper.",
            ],
        ),
    ];
    vertical(window, false, "Changelog")
        .children(RELEASES.iter().map(|&(title, time, summary, changes)| {
            event(title, title, time, Some(summary), None, false).child(
                Collapsible::new()
                    .mt_2()
                    .mt_2()
                    .child(
                        CollapsibleTrigger::new()
                            .px(px(6.))
                            .bg(styles::colors().paper)
                            .flex()
                            .items_center()
                            .gap_1()
                            .rounded_md()
                            .focus_visible(styles::search_focus)
                            .aria_label("What Changed")
                            .child(
                                div()
                                    .debug_selector(move || format!("timeline-details-{title}"))
                                    .child("What Changed"),
                            )
                            .with_state(|trigger, state| {
                                trigger.child(if state.open {
                                    styles::chevron_up_icon()
                                } else {
                                    styles::chevron_down_icon()
                                })
                            }),
                    )
                    .child(
                        CollapsiblePanel::new().child(
                            styles::stack()
                                .gap_1()
                                .children(changes.map(|line| div().child(line))),
                        ),
                    ),
            )
        }))
        .into_any_element()
}
