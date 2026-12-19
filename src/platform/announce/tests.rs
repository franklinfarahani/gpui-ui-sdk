// Upstream `test/announce-clears.test.ts`. Its third test, a message in another
// document, has no counterpart: an app has one set of regions.
use super::*;
use gpui::TestAppContext;

fn after(cx: &mut TestAppContext, millis: u64) {
    cx.executor().advance_clock(Duration::from_millis(millis));
    cx.run_until_parked();
}

fn said(cx: &mut TestAppContext, priority: AnnouncePriority) -> SharedString {
    cx.update(|cx| announced(priority, cx))
}

#[gpui::test]
fn the_live_region_empties_once_its_message_had_time_to_be_read(cx: &mut TestAppContext) {
    cx.update(|cx| announce("Saved", AnnounceOptions::default(), cx));
    after(cx, 100);
    assert_eq!(said(cx, AnnouncePriority::Polite), "Saved");
    after(cx, 6900);
    assert_eq!(said(cx, AnnouncePriority::Polite), "Saved");
    after(cx, 100);
    assert_eq!(said(cx, AnnouncePriority::Polite), "");
}

#[gpui::test]
fn a_newer_message_stays_its_own_seven_seconds(cx: &mut TestAppContext) {
    let assertive = AnnounceOptions {
        priority: AnnouncePriority::Assertive,
    };
    cx.update(|cx| announce("Saved", assertive, cx));
    after(cx, 5000);
    cx.update(|cx| announce("Sent", assertive, cx));
    after(cx, 100);
    assert_eq!(said(cx, AnnouncePriority::Assertive), "Sent");
    after(cx, 6000);
    assert_eq!(said(cx, AnnouncePriority::Assertive), "Sent");
    after(cx, 1000);
    assert_eq!(said(cx, AnnouncePriority::Assertive), "");
}

// This port's own.

#[gpui::test]
fn the_same_text_twice_is_cleared_first_so_it_is_read_twice(cx: &mut TestAppContext) {
    cx.update(|cx| announce("Saved", AnnounceOptions::default(), cx));
    after(cx, 100);
    cx.update(|cx| announce("Saved", AnnounceOptions::default(), cx));
    assert_eq!(said(cx, AnnouncePriority::Polite), "");
    after(cx, 100);
    assert_eq!(said(cx, AnnouncePriority::Polite), "Saved");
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
