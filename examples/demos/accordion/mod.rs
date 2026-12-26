use crate::shared::styles;
use gpui::{div, prelude::*};
use gpui_ui_sdk::accordion::{
    Accordion, AccordionHeader, AccordionItem, AccordionPanel, AccordionTrigger,
};

demos!(
    animation,
    basic,
    collapsible,
    controlled,
    deep_link,
    disabled,
    expand_all,
    find_in_page,
    keep_mounted,
    multiple,
    nested,
    render,
    rtl,
    search
);

fn item(key: &'static str, label: &'static str, text: &'static str) -> AccordionItem {
    section(
        AccordionItem::new().value(key),
        label,
        div().p_2().text_sm().child(text),
    )
}

fn section(row: AccordionItem, label: &'static str, content: impl IntoElement) -> AccordionItem {
    panel_section(row, label, AccordionPanel::new(), content)
}

fn panel_section(
    row: AccordionItem,
    label: &'static str,
    panel: AccordionPanel,
    content: impl IntoElement,
) -> AccordionItem {
    let colors = styles::colors();
    row.child(
        AccordionHeader::new().child(
            AccordionTrigger::new()
                .w_full()
                .flex()
                .justify_between()
                .p_2()
                .border_b_1()
                .border_color(colors.line)
                .focus_visible(move |style| style.bg(colors.surface_2))
                .with_state(move |trigger, state| {
                    trigger
                        .child(label)
                        .child(if state.open { "−" } else { "+" })
                }),
        ),
    )
    .child(panel.w_full().child(content))
}
