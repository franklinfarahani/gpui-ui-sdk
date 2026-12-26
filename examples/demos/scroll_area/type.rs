use super::{ScrollArea, area};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::scroll_area::ScrollAreaType;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    div().flex().flex_wrap().gap_3().children(
        [
            ("Auto", ScrollAreaType::Auto),
            ("Hover", ScrollAreaType::Hover),
            ("Scroll", ScrollAreaType::Scroll),
            ("Always", ScrollAreaType::Always),
        ]
        .map(|(label, kind)| {
            div().child(label).child(area(
                ScrollArea::new().id(label).r#type(kind),
                false,
                true,
                true,
            ))
        }),
    )
}
