// Upstream `test/announce-clears.test.ts`.
use super::*;
use gpui::{Context, Render, TestAppContext, Window};

struct Announcer;

impl Render for Announcer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        prepare_announcements(window, cx)
    }
}

fn target(window: AnyWindowHandle) -> AnnounceOptions {
    AnnounceOptions {
        window: Some(window),
        ..AnnounceOptions::default()
    }
}

#[gpui::test]
fn announcements_in_another_window_leave_this_ones_to_wait_and_empty(cx: &mut TestAppContext) {
    let mut first = crate::testing::mount(cx, |_, _| Announcer);
    let mut second = crate::testing::mount(cx, |_, _| Announcer);
    let first_window = first.read(|_, window, _| window.window_handle());
    let second_window = second.read(|_, window, _| window.window_handle());
    cx.update(|cx| {
        first_window
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        announce("Saved first", AnnounceOptions::default(), cx);
        second_window
            .update(cx, |_, _, cx| {
                announce("Sent second", target(second_window), cx)
            })
            .unwrap();
    });
    after(cx, 100);
    let first_tree = first.accessibility_tree().unwrap().to_string();
    let second_tree = second.accessibility_tree().unwrap().to_string();
    assert!(first_tree.contains("Saved first"), "{first_tree}");
    assert!(!first_tree.contains("Sent second"), "{first_tree}");
    assert!(second_tree.contains("Sent second"), "{second_tree}");
    assert!(!second_tree.contains("Saved first"), "{second_tree}");

    after(cx, 3000);
    cx.update(|cx| announce("Sent second again", target(second_window), cx));
    after(cx, 4000);
    let first_tree = first.accessibility_tree().unwrap().to_string();
    let second_tree = second.accessibility_tree().unwrap().to_string();
    assert!(!first_tree.contains("Saved first"), "{first_tree}");
    assert!(!first_tree.contains("Sent second again"), "{first_tree}");
    assert!(second_tree.contains("Sent second again"), "{second_tree}");
}

fn after(cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

fn said(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    priority: AnnouncePriority,
) -> SharedString {
    cx.update(|cx| announced(window, priority, cx))
}

#[gpui::test]
fn the_live_region_empties_once_its_message_had_time_to_be_read(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| Announcer).into();
    cx.update(|cx| announce("Saved", target(window), cx));
    after(cx, 100);
    assert_eq!(said(cx, window, AnnouncePriority::Polite), "Saved");
    after(cx, 6900);
    assert_eq!(said(cx, window, AnnouncePriority::Polite), "Saved");
    after(cx, 100);
    assert_eq!(said(cx, window, AnnouncePriority::Polite), "");
}

#[gpui::test]
fn a_newer_message_stays_its_own_seven_seconds(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| Announcer).into();
    let assertive = AnnounceOptions {
        priority: AnnouncePriority::Assertive,
        ..target(window)
    };
    cx.update(|cx| announce("Saved", assertive, cx));
    after(cx, 5000);
    cx.update(|cx| announce("Sent", assertive, cx));
    after(cx, 100);
    assert_eq!(said(cx, window, AnnouncePriority::Assertive), "Sent");
    after(cx, 6000);
    assert_eq!(said(cx, window, AnnouncePriority::Assertive), "Sent");
    after(cx, 1000);
    assert_eq!(said(cx, window, AnnouncePriority::Assertive), "");
}

// This port's own.

#[gpui::test]
fn the_same_text_twice_is_cleared_first_so_it_is_read_twice(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| Announcer).into();
    cx.update(|cx| announce("Saved", target(window), cx));
    after(cx, 100);
    cx.update(|cx| announce("Saved", target(window), cx));
    assert_eq!(said(cx, window, AnnouncePriority::Polite), "");
    after(cx, 100);
    assert_eq!(said(cx, window, AnnouncePriority::Polite), "Saved");
}

#[gpui::test]
fn closing_the_target_discards_its_regions_and_never_retargets_pending_text(
    cx: &mut TestAppContext,
) {
    let closing: AnyWindowHandle = cx.add_window(|_, _| Announcer).into();
    let fresh: AnyWindowHandle = cx.add_window(|_, _| Announcer).into();
    cx.update(|cx| {
        announce("Pending", target(closing), cx);
        closing
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        fresh
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
    });
    after(cx, 100);
    cx.update(|cx| {
        assert!(
            !cx.global::<WindowRegions>()
                .0
                .contains_key(&closing.window_id())
        );
        announce("Stale", target(closing), cx);
    });
    after(cx, 100);
    assert_eq!(said(cx, fresh, AnnouncePriority::Polite), "");
}

#[gpui::test]
fn shortcuts_follow_the_platform_set_for_them(cx: &mut TestAppContext) {
    use crate::platform::{ShortcutPlatform, initial_apple, is_apple, set_platform};
    cx.update(|cx| {
        assert!(!initial_apple(cx));
        set_platform(cx, ShortcutPlatform::Apple);
        assert!(is_apple(cx));
        assert!(initial_apple(cx));
        set_platform(cx, ShortcutPlatform::Other);
        assert!(!is_apple(cx));
        assert!(!initial_apple(cx));
    });
}

#[test]
fn announcement_nodes_are_atomic_and_set_their_live_priority() {
    use gpui::Element;
    for (role, live) in [(Role::Status, Live::Polite), (Role::Alert, Live::Assertive)] {
        let region = live_region("region", role, "Loading".into());
        let mut node = Node::new(region.a11y_role().unwrap());
        region.write_a11y_info(&mut node);
        // The GPUI debug tree omits live properties. Apply the prepaint hook directly.
        set_region_liveness(&mut node);
        assert_eq!(node.role(), role);
        assert_eq!(node.label(), Some("Loading"));
        assert_eq!(node.live(), Some(live));
        assert!(node.is_live_atomic());
    }
}
