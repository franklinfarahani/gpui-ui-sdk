// Adapted from UI SDK’s Accordion keep-mounted example (Apache-2.0).
use super::{AccordionPanel, item, panel_section};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Textarea,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    super::frame().child(
        super::root()
            .default_value(["reply"])
            .child(panel_section(
                super::row("reply"),
                "Reply to this thread",
                AccordionPanel::new().keep_mounted(true),
                Field::new()
                    .child(FieldLabel::new().child("Message"))
                    .child(
                        Textarea::new()
                            .placeholder("Write a reply…")
                            .w_full()
                            .rounded_md()
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .focus_visible(styles::search_focus)
                            .p_2()
                            .h(gpui::px(65.)),
                    ),
            ))
            .child(item(
                "formatting",
                "Formatting",
                "Use **bold**, _italics_ and `code`. Links paste as previews.",
            )),
    )
}

#[cfg(test)]
#[gpui::test]
fn reply_keeps_the_draft_while_formatting_is_open(cx: &mut gpui::TestAppContext) {
    use crate::tests::{complete_key, focused, mount, press};

    let view = mount("accordion/keep-mounted", cx);
    press("tab tab", view);
    view.simulate_input("Save this draft");
    view.run_until_parked();
    assert_eq!(focused(view)["value"], "Save this draft");
    press("tab", view);
    assert_eq!(focused(view)["label"], "Formatting");
    complete_key("enter", view);
    press("shift-tab", view);
    assert_eq!(focused(view)["label"], "Reply to this thread");
    complete_key("enter", view);
    press("tab", view);
    assert_eq!(focused(view)["value"], "Save this draft");
}
