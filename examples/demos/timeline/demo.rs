use super::shared::{event, vertical};
use gpui::{AnyElement, App, Window, prelude::*};

const ACTIVITY: &[(&str, &str, &str)] = &[
    (
        "Deployed to production",
        "Today, 2:32 PM",
        "Version 2.4.1 is live in every region.",
    ),
    (
        "Checks passed",
        "Today, 2:20 PM",
        "312 tests and the bundle size budget.",
    ),
    (
        "Pull request merged",
        "Today, 1:58 PM",
        "Ada merged Cache search results into main.",
    ),
    (
        "Review requested",
        "Yesterday, 5:05 PM",
        "Grace and Linus were asked to review.",
    ),
];

pub(super) fn example(window: &mut Window, _: &mut App) -> AnyElement {
    vertical(window, false, "Activity")
        .children(ACTIVITY.iter().map(|&(title, time, description)| {
            event(title, title, time, Some(description), None, false)
        }))
        .into_any_element()
}
