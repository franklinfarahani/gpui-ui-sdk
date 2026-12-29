// Adapted from UI SDK’s Accordion find-in-page example (Apache-2.0).
use super::{frame, item, root};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    accordion::{AccordionChangeOptions, AccordionValueChangeReason, create_accordion_controller},
    input::Input,
};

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

fn find(query: &str) -> Option<&'static str> {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return None;
    }
    QUESTIONS.iter().find_map(|&(key, label, text)| {
        (label.to_ascii_lowercase().contains(&query) || text.to_ascii_lowercase().contains(&query))
            .then_some(key)
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_accordion_controller())
        .read(cx)
        .clone();
    let reveal = controller.clone();
    let query = window.use_state(cx, |_, _| String::new());
    let no_results = !query.read(cx).trim().is_empty() && find(query.read(cx)).is_none();
    frame()
        .child(
            Input::new()
                .aria_label("Find in page")
                .placeholder("Find pineapple")
                .border_1()
                .border_color(styles::colors().input_edge)
                .focus_visible(styles::search_focus)
                .rounded_md()
                .p_2()
                .on_value_change(move |value, details, _, cx| {
                    query.update(cx, |query, cx| {
                        *query = value.to_string();
                        cx.notify();
                    });
                    if let Some(key) = find(value) {
                        reveal.open(
                            key,
                            AccordionChangeOptions {
                                reason: Some(AccordionValueChangeReason::FindInPage),
                                event: details.event.clone(),
                            },
                            cx,
                        );
                    }
                }),
        )
        .child(
            root()
                .hidden_until_found(true)
                .controller(controller)
                .children(
                    QUESTIONS
                        .iter()
                        .map(|&(key, label, text)| item(key, label, text)),
                ),
        )
        .when(no_results, |demo| {
            demo.child(
                div()
                    .id("result-status")
                    .role(gpui::Role::Status)
                    .child("No results"),
            )
        })
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn find_reveals_matching_panel_without_filtering_other_items(cx: &mut TestAppContext) {
        let view = crate::tests::mount("accordion/find-in-page", cx);
        crate::tests::press("tab p i n e a p p l e", view);
        let buttons = crate::tests::nodes("Button", view);
        assert_eq!(buttons.len(), 3);
        assert!(buttons.iter().any(|button| {
            button["label"] == "Which fruit do you stock?" && button["expanded"] == true
        }));
        assert_eq!(crate::tests::focused(view)["label"], "Find in page");
    }
}
