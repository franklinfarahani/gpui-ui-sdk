// Adapted from UI SDK’s Accordion keep-mounted example (Apache-2.0).
use super::{Accordion, AccordionItem, AccordionPanel, item, panel_section};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Textarea,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new()
        .default_value(["reply"])
        .child(panel_section(
            AccordionItem::new().value("reply"),
            "Reply to this thread",
            AccordionPanel::new().keep_mounted(true),
            Field::new()
                .child(FieldLabel::new().child("Message"))
                .child(
                    Textarea::new()
                        .placeholder("Write a reply…")
                        .h(gpui::px(65.)),
                ),
        ))
        .child(item(
            "formatting",
            "Formatting",
            "Use **bold**, _italics_ and `code`. Links paste as previews.",
        ))
}
