// Adapted from UI SDK's typeahead example (Apache-2.0).
use crate::shared::core::typeahead_panel::{self, Example};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    typeahead_panel::open(Example::FruitVirtual, window, cx)
}
