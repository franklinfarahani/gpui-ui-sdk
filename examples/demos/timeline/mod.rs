use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    collapsible::{Collapsible, CollapsiblePanel, CollapsibleTrigger},
    timeline::{
        Timeline, TimelineConnector, TimelineDescription, TimelineItem, TimelineMarker,
        TimelineOrientation, TimelineStatus, TimelineTime, TimelineTitle,
        create_timeline_controller,
    },
};
use std::time::Duration;

const EXAMPLES: &[(&str, Example)] = &[
    ("demo", activity),
    ("details", details),
    ("feed", feed),
    ("horizontal", horizontal),
    ("status", status),
];

pub(crate) fn names() -> Vec<String> {
    EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
}

pub(crate) fn example(name: &str) -> Option<Example> {
    EXAMPLES
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, example)| *example)
}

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

const UPDATES: &[(&str, &str, &str)] = &[
    ("Ada", "Nov 10", "Shipped the new onboarding flow."),
    ("Grace", "Nov 10", "Fixed the flaky upload test."),
    ("Linus", "Nov 9", "Moved the docs to the new theme."),
    ("Margaret", "Nov 9", "Wrote the launch checklist."),
    ("Ada", "Nov 8", "Cut search latency in half."),
    ("Grace", "Nov 7", "Added keyboard shortcuts to the editor."),
    ("Linus", "Nov 6", "Cleaned up the old billing code."),
    ("Margaret", "Nov 5", "Ran the accessibility review."),
    ("Ada", "Nov 4", "Started the mobile layout."),
];

fn event(
    key: impl Into<gpui::SharedString>,
    title: &'static str,
    time: &'static str,
    description: Option<&'static str>,
    status: Option<TimelineStatus>,
    horizontal: bool,
) -> TimelineItem {
    let colors = styles::colors();
    let mark = TimelineMarker::new().text_color(colors.ink).child(
        if status == Some(TimelineStatus::Complete) {
            "✓"
        } else {
            "●"
        },
    );
    let rail = TimelineConnector::new().bg(colors.line);
    TimelineItem::new()
        .value(key)
        .relative()
        .when_some(status, |item, status| item.status(status))
        .flex()
        .flex_col()
        .gap(px(3.))
        .when(horizontal, |item| item.min_w(px(100.)).pt(px(20.)))
        .when(!horizontal, |item| item.pl(px(25.)).pb(px(10.)))
        .child(mark.absolute().left_0().top_0())
        .child(
            rail.absolute()
                .when(horizontal, |rail| {
                    rail.left(px(16.)).top(px(9.)).w_full().h(px(1.))
                })
                .when(!horizontal, |rail| {
                    rail.left(px(6.))
                        .top(px(16.))
                        .w(px(1.))
                        .h(gpui::relative(0.68))
                }),
        )
        .child(
            TimelineTitle::new()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(TimelineTime::new().text_color(colors.muted).child(time))
        .children(description.map(|text| TimelineDescription::new().child(text)))
}

fn vertical(label: &'static str) -> Timeline {
    Timeline::new()
        .aria_label(label)
        .flex()
        .flex_col()
        .gap(px(8.))
}

fn activity(_: &mut Window, _: &mut App) -> AnyElement {
    vertical("Activity")
        .children(ACTIVITY.iter().map(|&(title, time, description)| {
            event(title, title, time, Some(description), None, false)
        }))
        .into_any_element()
}

fn horizontal(_: &mut Window, _: &mut App) -> AnyElement {
    Timeline::new()
        .aria_label("Roadmap")
        .orientation(TimelineOrientation::Horizontal)
        .r#loop(false)
        .flex()
        .gap(px(12.))
        .children(
            [
                ("Design review", "March"),
                ("Beta", "June"),
                ("Launch", "September"),
            ]
            .map(|(title, date)| event(title, title, date, None, None, true)),
        )
        .into_any_element()
}

fn details(_: &mut Window, _: &mut App) -> AnyElement {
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
    vertical("Changelog")
        .children(RELEASES.iter().map(|&(title, time, summary, changes)| {
            event(title, title, time, Some(summary), None, false).child(
                Collapsible::new()
                    .child(CollapsibleTrigger::new().px(px(6.)).child("What Changed"))
                    .child(
                        CollapsiblePanel::new()
                            .child(styles::stack().children(changes.map(|line| div().child(line)))),
                    ),
            )
        }))
        .into_any_element()
}

fn status(window: &mut Window, cx: &mut App) -> AnyElement {
    use TimelineStatus::*;
    let controller = window
        .use_keyed_state("timeline-orders", cx, |_, _| create_timeline_controller())
        .read(cx)
        .clone();
    let jump = controller.clone();
    styles::stack()
        .child(
            styles::button(Button::new(), false)
                .child("Go to Current Step")
                .on_click(move |_, window, cx| {
                    jump.focus(Some("shipped".into()), window, cx);
                }),
        )
        .child(
            vertical("Order status").controller(controller).children(
                [
                    (
                        "placed",
                        "Order placed",
                        "Nov 1",
                        "We received your order.",
                        Complete,
                    ),
                    (
                        "packed",
                        "Packed",
                        "Nov 2",
                        "Your items left the shelf.",
                        Complete,
                    ),
                    (
                        "shipped",
                        "Shipped",
                        "Nov 3",
                        "On its way with the carrier.",
                        Current,
                    ),
                    (
                        "delivered",
                        "Delivered",
                        "Nov 5",
                        "Expected by Thursday.",
                        Upcoming,
                    ),
                ]
                .map(|(key, title, time, description, status)| {
                    event(key, title, time, Some(description), Some(status), false)
                }),
            ),
        )
        .into_any_element()
}

fn feed(window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state("timeline-team-feed", cx, |_, _| (3_usize, false));
    let (count, busy) = *state.read(cx);
    let label = if busy { "Loading…" } else { "Load More" };
    styles::stack()
        .child(
            styles::button(Button::new(), false)
                .disabled(busy || count >= UPDATES.len())
                .aria_label(label)
                .child(
                    div()
                        .debug_selector(|| "timeline-feed-load".into())
                        .child(label),
                )
                .on_click(move |_, window, cx| {
                    state.update(cx, |state, cx| {
                        state.1 = true;
                        cx.notify();
                    });
                    let delay = cx.background_executor().timer(Duration::from_millis(600));
                    let state = state.clone();
                    window
                        .spawn(cx, async move |cx| {
                            delay.await;
                            _ = cx.update(|_, cx| {
                                state.update(cx, |state, cx| {
                                    state.0 = (state.0 + 3).min(UPDATES.len());
                                    state.1 = false;
                                    log("Loaded 3 more updates");
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                }),
        )
        .child(
            vertical("Team updates").feed(true).busy(busy).children(
                UPDATES.iter().take(count).enumerate().map(
                    |(index, &(author, time, description))| {
                        event(
                            format!("update-{}", index + 1),
                            author,
                            time,
                            Some(description),
                            None,
                            false,
                        )
                    },
                ),
            ),
        )
        .into_any_element()
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;
    use std::time::Duration;

    #[gpui::test]
    fn timeline_roadmap_navigation_stops_at_launch(cx: &mut TestAppContext) {
        let cx = mount("timeline/horizontal", cx);
        press("tab right right right", cx);
        assert_eq!(focused(cx)["label"], "Launch");
    }

    #[gpui::test]
    fn timeline_feed_marks_busy_and_appends_three_events(cx: &mut TestAppContext) {
        let cx = mount("timeline/feed", cx);
        assert_eq!(nodes("Article", cx).len(), 3);
        crate::tests::click("timeline-feed-load", cx);
        gpui_ui_sdk::testing::settle(cx);
        assert!(
            nodes("Button", cx)
                .iter()
                .any(|button| button["label"] == "Loading…")
        );
        assert_eq!(nodes("Article", cx).len(), 3);
        cx.executor().advance_clock(Duration::from_millis(600));
        gpui_ui_sdk::testing::settle(cx);
        assert!(
            nodes("Button", cx)
                .iter()
                .any(|button| button["label"] == "Load More")
        );
        let articles = nodes("Article", cx);
        assert_eq!(articles.len(), 6);
        assert!(
            articles
                .iter()
                .any(|article| article["label"] == "Margaret")
        );
    }
}
