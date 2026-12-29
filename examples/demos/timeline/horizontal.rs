use super::shared::event;
use gpui::{AnyElement, App, Window, prelude::*};
use gpui_ui_sdk::timeline::{Timeline, TimelineOrientation};

pub(super) fn example(_: &mut Window, _: &mut App) -> AnyElement {
    Timeline::new()
        .aria_label("Roadmap")
        .orientation(TimelineOrientation::Horizontal)
        .r#loop(false)
        .flex()
        .w_full()
        .children(
            [
                ("Kickoff", "January"),
                ("Design review", "March"),
                ("Beta", "June"),
                ("Launch", "September"),
            ]
            .map(|(title, date)| event(title, title, date, None, None, true)),
        )
        .into_any_element()
}
