use super::{Collapsible, CollapsiblePanel, card};
use crate::shared::styles;
use gpui::{App, IntoElement, Window, div, prelude::*};
use gpui_ui_sdk::input::Input;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    card(
        Collapsible::new(),
        "Add a delivery note",
        None,
        CollapsiblePanel::new().keep_mounted(true).child(
            div()
                .id("delivery-note-editor")
                .debug_selector(|| "delivery-note-editor".into())
                .child(
                    Input::new()
                        .aria_label("Delivery note")
                        .placeholder("Where should we leave the order?")
                        .m_2()
                        .p_2()
                        .border_1()
                        .border_color(styles::colors().line),
                ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, focused, mount, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn closed_delivery_note_panel_preserves_native_editor_state(cx: &mut TestAppContext) {
        let view = mount("collapsible/keep-mounted", cx);
        press("tab enter", view);
        click("delivery-note-editor", view);
        assert_eq!(focused(view)["label"], "Delivery note");
        view.simulate_input("Porch");
        view.run_until_parked();
        assert_eq!(focused(view)["value"], "Porch");
        press("shift-tab enter enter", view);
        click("delivery-note-editor", view);
        assert_eq!(focused(view)["value"], "Porch");
    }
}
