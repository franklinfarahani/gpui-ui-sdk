// Adapted from UI SDK's reorder example (Apache-2.0).
use super::reorder_preview::{self, QueueKind};
use gpui::{App, IntoElement, Window};

pub(super) const SEASONS: [&str; 4] = ["Spring", "Summer", "Autumn", "Winter"];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(QueueKind::Ranking, window, cx)
}
