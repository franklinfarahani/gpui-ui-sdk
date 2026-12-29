// Adapted from UI SDK’s Accordion collapsible example (Apache-2.0).
use super::item;
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::frame().child(
        super::root()
            .collapsible(false)
            .default_value(["overview"])
            .children([
                item(
                    "overview",
                    "Overview",
                    "A summary of the project, its goals and its owners.",
                ),
                item(
                    "timeline",
                    "Timeline",
                    "Kickoff in March, beta in June and launch in September.",
                ),
                item(
                    "budget",
                    "Budget",
                    "Approved for two engineers and one designer for six months.",
                ),
            ]),
    )
}
