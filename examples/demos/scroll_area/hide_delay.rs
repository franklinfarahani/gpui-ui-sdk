use super::{ScrollArea, area};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::scroll_area::ScrollAreaType;
use std::time::Duration;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .children(
            [("No delay", 0), ("2 seconds", 2000)].map(|(label, delay)| {
                div().child(label).child(area(
                    ScrollArea::new()
                        .id(label)
                        .r#type(ScrollAreaType::Scroll)
                        .scroll_hide_delay(Duration::from_millis(delay)),
                    false,
                    true,
                    true,
                ))
            }),
        )
}
