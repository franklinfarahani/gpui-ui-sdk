// Adapted from UI SDK’s Accordion search example (Apache-2.0).
use super::{Accordion, item};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::input::Input;

const QUESTIONS: &[(&str, &str, &str)] = &[
    (
        "returns",
        "What is your return policy?",
        "Return any unused item within 30 days. Once it reaches us, your refund is on its way.",
    ),
    (
        "refunds",
        "How long do refunds take?",
        "Refunds reach your card within 5 to 7 business days after we receive the item.",
    ),
    (
        "shipping",
        "Do you ship internationally?",
        "We ship to 40 countries. Duties are included in the price at checkout.",
    ),
    (
        "tracking",
        "How do I track my order?",
        "Every shipping email has a tracking link. You'll also find it under Orders.",
    ),
    (
        "exchange",
        "Can I exchange an item for another size?",
        "Yes. Start a return, choose Exchange and pick the new size. Shipping is free.",
    ),
    (
        "gift",
        "Can I send an order as a gift?",
        "Add a gift note at checkout and we'll leave the prices off the packing slip.",
    ),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let query = window.use_state(cx, |_, _| String::new());
    let filter = query.read(cx).trim().to_lowercase();
    let matched = QUESTIONS
        .iter()
        .filter(|(_, label, text)| {
            label.to_lowercase().contains(&filter) || text.to_lowercase().contains(&filter)
        })
        .map(|row| row.0)
        .collect::<Vec<_>>();
    let list = Accordion::new()
        .multiple(true)
        .when(!filter.is_empty(), |list| list.value(matched.clone()));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Input::new()
                .aria_label("Search FAQ")
                .placeholder("Search FAQs")
                .border_1()
                .rounded_md()
                .p_2()
                .on_value_change(move |value, _, _, cx| {
                    query.update(cx, |query, cx| {
                        *query = value.to_string();
                        cx.notify();
                    })
                }),
        )
        .when(matched.is_empty(), |d| d.child("No results"))
        .child(
            div()
                .id("questions")
                .max_h(px(210.))
                .overflow_y_scroll()
                .child(
                    list.children(
                        QUESTIONS
                            .iter()
                            .filter(|row| matched.contains(&row.0))
                            .map(|&(key, label, text)| item(key, label, text)),
                    ),
                ),
        )
}
