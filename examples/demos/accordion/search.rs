// Adapted from UI SDK’s Accordion search example (Apache-2.0).
use super::{AccordionHeader, AccordionPanel, frame, labeled_trigger, panel_content, root, row};
use crate::shared::styles;
use gpui::{
    App, Context, HighlightStyle, Render, Role, SharedString, StyledText, Window, div, prelude::*,
    px,
};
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

fn matches(label: &str, text: &str, query: &str) -> bool {
    label.to_ascii_lowercase().contains(query) || text.to_ascii_lowercase().contains(query)
}

fn highlight(text: &'static str, query: &str) -> StyledText {
    let style = HighlightStyle {
        background_color: Some(styles::colors().option_fill.into()),
        ..Default::default()
    };
    // The example's FAQ is ASCII, so the lowercase byte offsets refer to its original text.
    StyledText::new(text).with_highlights(
        text.to_ascii_lowercase()
            .match_indices(query)
            .filter(|_| !query.is_empty())
            .map(|(index, matched)| (index..index + matched.len(), style)),
    )
}

#[derive(Default)]
struct Search {
    query: SharedString,
    value: Vec<SharedString>,
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let source_query = self.query.clone();
        let query = source_query.trim().to_ascii_lowercase();
        let owner = cx.weak_entity();
        let editor = owner.clone();
        let app = cx.to_async();
        let results = QUESTIONS
            .iter()
            .filter(|&&(_, label, answer)| matches(label, answer, &query))
            .collect::<Vec<_>>();
        frame()
            .child(
                Input::new()
                    .aria_label("Search questions")
                    .placeholder("Search questions…")
                    .value(self.query.clone())
                    .h(px(34.))
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().input_edge)
                    .focus_visible(styles::search_focus)
                    .px_2()
                    .on_value_change(move |value, _, _, cx| {
                        let _ = editor.update(cx, |this, cx| {
                            let query = value.trim().to_ascii_lowercase();
                            this.value = QUESTIONS
                                .iter()
                                .filter(|&&(_, label, answer)| {
                                    !query.is_empty() && matches(label, answer, &query)
                                })
                                .map(|&(key, _, _)| key.into())
                                .collect();
                            this.query = value.clone();
                            cx.notify();
                        });
                    }),
            )
            .child(
                root()
                    .id("faq-results")
                    .max_h((window.viewport_size().height - px(82.)).max(px(0.)))
                    .overflow_y_scroll()
                    .multiple(true)
                    .value(self.value.clone())
                    .on_value_change(move |value, _| {
                        let owner = owner.clone();
                        let value = value.to_vec();
                        let source_query = source_query.clone();
                        app.spawn(async move |cx| {
                            cx.update(|cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    if this.query == source_query {
                                        this.value = value;
                                        cx.notify();
                                    }
                                });
                            });
                        })
                        .detach();
                    })
                    .children(results.iter().map(|&&(key, label, answer)| {
                        row(key)
                            .child(AccordionHeader::new().child(labeled_trigger(
                                label,
                                highlight(label, &query),
                                false,
                            )))
                            .child(
                                AccordionPanel::new()
                                    .child(panel_content(highlight(answer, &query), false)),
                            )
                    })),
            )
            .child(
                div()
                    .id("result-status")
                    .role(Role::Status)
                    .when(results.is_empty(), |view| {
                        view.text_sm()
                            .text_color(styles::colors().muted)
                            .child(format!("No questions match “{}”.", self.query))
                    }),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Search::default())
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn matching_panel_opens_and_can_be_closed(cx: &mut TestAppContext) {
        let view = crate::tests::mount("accordion/search", cx);
        crate::tests::press("tab i n t e r n a t i o n a l l y", view);
        let buttons = crate::tests::nodes("Button", view);
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0]["label"], "Do you ship internationally?");
        assert_eq!(buttons[0]["expanded"], true);
        crate::tests::press("tab enter", view);
        assert_eq!(crate::tests::nodes("Button", view)[0]["expanded"], false);
    }
}
