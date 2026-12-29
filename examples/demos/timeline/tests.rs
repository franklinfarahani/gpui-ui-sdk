use crate::shared::LOGGED;
use crate::tests::{click, focused, mount, nodes, press};
use gpui::{TestAppContext, VisualTestContext};
use gpui_ui_sdk::testing::settle;
use std::time::Duration;

#[gpui::test]
fn timeline_roadmap_navigation_stops_at_launch(cx: &mut TestAppContext) {
    let cx = mount("timeline/horizontal", cx);
    press("tab", cx);
    for (title, month) in [
        ("Kickoff", "January"),
        ("Design review", "March"),
        ("Beta", "June"),
        ("Launch", "September"),
    ] {
        let item = focused(cx);
        assert_eq!(item["label"], title);
        assert_eq!(item["description"], month);
        press("right", cx);
    }
    assert_eq!(focused(cx)["label"], "Launch");
    press("left", cx);
    assert_eq!(focused(cx)["label"], "Beta");
    press("home left", cx);
    assert_eq!(focused(cx)["label"], "Kickoff");
}

#[gpui::test]
fn timeline_status_button_focuses_shipped(cx: &mut TestAppContext) {
    let cx = mount("timeline/status", cx);
    click("timeline-status-current", cx);
    let item = focused(cx);
    assert_eq!(item["label"], "Shipped");
    assert_eq!(item["description"], "Nov 3, On its way with the carrier.");
    press("down", cx);
    assert_eq!(focused(cx)["label"], "Delivered");
}

#[gpui::test]
fn timeline_details_expands_only_the_clicked_version(cx: &mut TestAppContext) {
    let cx = mount("timeline/details", cx);
    let expanded = |cx: &mut VisualTestContext| {
        nodes("Button", cx)
            .iter()
            .filter(|button| button["label"] == "What Changed" && button["expanded"] == true)
            .count()
    };
    assert_eq!(expanded(cx), 0);
    click("timeline-details-Version 2.4", cx);
    assert_eq!(expanded(cx), 1);
    click("timeline-details-Version 2.3", cx);
    assert_eq!(expanded(cx), 2);
    click("timeline-details-Version 2.4", cx);
    assert_eq!(expanded(cx), 1);
}

fn assert_feed(cx: &mut VisualTestContext, count: usize, button: &str) {
    assert!(
        nodes("Feed", cx)
            .iter()
            .any(|feed| feed["label"] == "Team updates")
    );
    assert!(
        nodes("Button", cx)
            .iter()
            .any(|node| node["label"] == button)
    );
    let mut articles = nodes("Article", cx);
    articles.sort_unstable_by_key(|article| article["position_in_set"].as_u64().unwrap());
    assert_eq!(articles.len(), count);
    let authors = [
        "Ada", "Grace", "Linus", "Margaret", "Ada", "Grace", "Linus", "Margaret", "Ada",
    ];
    for (index, article) in articles.iter().enumerate() {
        assert_eq!(article["label"], authors[index]);
        assert_eq!(article["position_in_set"], index + 1);
        assert_eq!(article["size_of_set"], count);
    }
}

#[gpui::test]
fn timeline_feed_marks_busy_and_appends_three_events(cx: &mut TestAppContext) {
    let cx = mount("timeline/feed", cx);
    assert_feed(cx, 3, "Load More");
    for count in [3, 6] {
        click("timeline-feed-load", cx);
        cx.update(|window, app| window.draw(app).clear(app));
        cx.run_until_parked();
        assert_feed(cx, count, "Loading…");
        click("timeline-feed-load", cx);
        cx.executor().advance_clock(Duration::from_millis(599));
        cx.run_until_parked();
        assert_feed(cx, count, "Loading…");
        cx.executor().advance_clock(Duration::from_millis(1));
        settle(cx);
        assert_feed(cx, count + 3, "Load More");
        assert_eq!(LOGGED.take(), ["Loaded 3 more updates"]);
    }
    click("timeline-feed-load", cx);
    cx.executor().advance_clock(Duration::from_millis(600));
    settle(cx);
    assert_feed(cx, 9, "Load More");
    assert!(LOGGED.take().is_empty());
}
