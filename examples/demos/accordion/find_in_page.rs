// Adapted from UI SDK’s Accordion find-in-page example (Apache-2.0).
use super::{Accordion, item};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::input::Input;

const QUESTIONS: &[(&str, &str, &str)] = &[
    (
        "fruit",
        "Which fruit do you stock?",
        "Apples, pears, mangoes and, in summer, pineapple.",
    ),
    (
        "organic",
        "Is it organic?",
        "Everything we stock is certified organic.",
    ),
    (
        "delivery",
        "When do you deliver?",
        "Every weekday morning before 10.",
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
        .hidden_until_found(true)
        .when(!filter.is_empty(), |list| list.value(matched.clone()));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Input::new()
                .aria_label("Find in page")
                .placeholder("Find pineapple")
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
                            .map(|&(key, label, text)| item(key, label, text)),
                    ),
                ),
        )
}
