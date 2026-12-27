// Adapted from UI SDK's reorder-messages example (Apache-2.0).
use super::reorder_preview::{self, QueueKind};
use gpui::{App, IntoElement, Window};

pub(super) const TRACKS: &[(&str, &str, &str)] = &[
    ("intro", "Intro", "Pinned"),
    ("tides", "Tides", "3:12"),
    ("ember", "Ember", "4:05"),
    ("static", "Static", "2:37"),
];

pub(super) fn track(key: &str) -> (&'static str, &'static str) {
    let &(_, title, hint) = TRACKS.iter().find(|row| row.0 == key).expect("known track");
    (title, hint)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(QueueKind::Tracks, window, cx)
}
