// Adapted from UI SDK's Preferences example (Apache-2.0).
use crate::shared::core::preference_panels::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    preference_panels::open(Example::Basic, window, cx)
}
