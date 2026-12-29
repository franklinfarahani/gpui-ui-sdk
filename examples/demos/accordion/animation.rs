// Adapted from UI SDK’s Accordion animation example (Apache-2.0).
use super::{AccordionPanel, panel_section};
use gpui::{App, Window, prelude::*};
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
    super::frame().child(super::root().default_value(["one"]).children(items.map(
        |(key, label, body)| {
            panel_section(
                super::row(key),
                label,
                AccordionPanel::with_props(AccordionPanelProps {
                    motion: Some(Default::default()),
                    ..Default::default()
                }),
                body,
            )
        },
    )))
}
