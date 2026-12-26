// Adapted from UI SDK's Accordion render example (Apache-2.0).
use super::{Accordion, AccordionHeader, AccordionItem, AccordionPanel, AccordionTrigger};
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Accordion::new()
        .multiple(true)
        .default_value(["install"])
        .children(
            [
                (
                    "install",
                    "Install the package",
                    "Add gpui-ui-sdk to your Cargo dependencies.",
                ),
                (
                    "import",
                    "Import the parts",
                    "Import the accordion parts you need from the package.",
                ),
                (
                    "style",
                    "Style it",
                    "Use the state each part exposes to style it.",
                ),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (key, label, text))| {
                AccordionItem::new()
                    .value(key)
                    .child(
                        AccordionHeader::new().child(
                            AccordionTrigger::new()
                                .w_full()
                                .flex()
                                .justify_between()
                                .p_2()
                                .with_state(move |trigger, state| {
                                    trigger
                                        .child(format!("{}. {label}", index + 1))
                                        .child(if state.open { "Hide" } else { "Show" })
                                }),
                        ),
                    )
                    .child(AccordionPanel::new().child(div().p_2().child(text)))
            }),
        )
}
