// Adapted from UI SDK's Accordion render example (Apache-2.0).
use super::{AccordionHeader, AccordionPanel, frame, panel_content, root, row, trigger};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    frame().child(
        root().multiple(true).default_value(["install"]).children(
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
            .map(|(key, label, text)| {
                let colors = styles::colors();
                row(key)
                    .child(AccordionHeader::new().child(trigger(label).with_state(
                        move |trigger, state| {
                            trigger
                                .when(state.index >= 0, |trigger| {
                                    trigger.child(
                                        div()
                                            .text_color(colors.muted)
                                            .child(format!("{:02}", state.index + 1)),
                                    )
                                })
                                .child(div().flex_1().child(label))
                                .child(div().text_color(colors.muted).child(if state.open {
                                    "Hide"
                                } else {
                                    "Show"
                                }))
                        },
                    )))
                    .child(AccordionPanel::new().child(panel_content(text, false)))
            }),
        ),
    )
}
