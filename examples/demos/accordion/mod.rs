use crate::shared::styles;
use gpui::{Div, FontWeight, div, prelude::*, px};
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

fn frame() -> Div {
    div()
        .w_full()
        .max_w(px(448.))
        .mx_auto()
        .flex()
        .flex_col()
        .gap_2()
}

#[track_caller]
fn root() -> Accordion {
    Accordion::new()
        .w_full()
        .border_t_1()
        .border_color(styles::colors().line_faint)
}

fn row(key: &'static str) -> AccordionItem {
    AccordionItem::new()
        .value(key)
        .border_b_1()
        .border_color(styles::colors().line_faint)
}

fn item(key: &'static str, label: &'static str, text: &'static str) -> AccordionItem {
    section(row(key), label, text)
}

fn section(row: AccordionItem, label: &'static str, content: impl IntoElement) -> AccordionItem {
    panel_section(row, label, AccordionPanel::new(), content)
}

fn trigger(label: &'static str) -> AccordionTrigger {
    AccordionTrigger::new()
        .aria_label(label)
        .w_full()
        .flex()
        .items_start()
        .gap_2()
        .px(px(2.))
        .py(px(11.))
        .rounded_sm()
        .bg(styles::colors().paper)
        .font_weight(FontWeight::SEMIBOLD)
        .focus_visible(styles::search_focus)
}

fn labeled_trigger(
    label: &'static str,
    text: impl IntoElement + 'static,
    rtl: bool,
) -> AccordionTrigger {
    trigger(label)
        .when(rtl, |trigger| trigger.flex_row_reverse().text_right())
        .with_state(move |trigger, state| {
            let colors = styles::colors();
            let icon = match (state.open, rtl) {
                (true, _) => styles::chevron_down_icon(),
                (false, false) => styles::Icon("m9 6 6 6-6 6", 16.),
                (false, true) => styles::Icon("m15 6-6 6 6 6", 16.),
            };
            trigger
                .when(state.disabled, |trigger| trigger.text_color(colors.muted))
                .child(
                    div()
                        .mt(px(2.))
                        .flex_none()
                        .text_color(colors.muted)
                        .when(state.disabled, |icon| icon.opacity(0.65))
                        .child(icon),
                )
                .child(div().min_w_0().child(text))
        })
}

fn panel_content(content: impl IntoElement, rtl: bool) -> Div {
    div()
        .w_full()
        .pb(px(11.))
        .when_else(
            rtl,
            |panel| panel.pr(px(26.)).pl(px(2.)),
            |panel| panel.pl(px(26.)).pr(px(2.)),
        )
        .child(content)
}

fn panel_section(
    row: AccordionItem,
    label: &'static str,
    panel: AccordionPanel,
    content: impl IntoElement,
) -> AccordionItem {
    row.child(AccordionHeader::new().child(labeled_trigger(label, label, false)))
        .child(panel.w_full().child(panel_content(content, false)))
}
