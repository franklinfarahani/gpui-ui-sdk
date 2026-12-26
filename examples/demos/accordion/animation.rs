// Adapted from UI SDK’s Accordion animation example (Apache-2.0).
use super::{Accordion, AccordionItem, AccordionPanel, panel_section};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::accordion::AccordionPanelProps;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let items = [
        (
            "one",
            "Why animate the height?",
            "So the content below slides instead of jumping.",
        ),
        (
            "two",
            "Where does the height come from?",
            "The panel measures its content and clips it to the animated height.",
        ),
        (
            "three",
            "Does it animate on first paint?",
            "No. Panels open on mount show at once.",
        ),
    ];
    Accordion::new()
        .default_value(["one"])
        .children(items.map(|(key, label, body)| {
            panel_section(
                AccordionItem::new().value(key),
                label,
                AccordionPanel::with_props(AccordionPanelProps {
                    motion: Some(Default::default()),
                    ..Default::default()
                }),
                div().p_2().child(body),
            )
        }))
}
