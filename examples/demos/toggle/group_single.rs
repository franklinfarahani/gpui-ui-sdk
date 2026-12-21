use super::group::button;
use crate::shared::styles::{text_align_center_icon, text_align_end_icon, text_align_start_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toggle::{ToggleGroup, ToggleGroupOptions};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    ToggleGroup::with_options(ToggleGroupOptions {
        default_value: vec!["start".into()],
        deselectable: false,
        ..Default::default()
    })
    .aria_label("Text alignment")
    .flex()
    .gap_1()
    .children(
        [
            ("start", "Align start", text_align_start_icon(), true),
            ("center", "Align center", text_align_center_icon(), false),
            ("end", "Align end", text_align_end_icon(), true),
        ]
        .map(|(key, label, icon, mirror)| button(key, label, icon, mirror)),
    )
}
