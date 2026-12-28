use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::ListItem,
};
use std::rc::Rc;

const PAGES: [(&str, &str, &str); 5] = [
    ("Installation", "Get Started", "installation"),
    ("Composition", "Concepts", "composition"),
    ("Build Your Own", "Concepts", "build-your-own"),
    ("Styling", "Guides", "styling"),
    ("API Reference", "Reference", "api-reference"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let options = AutocompleteOptions {
            items: PAGES
                .into_iter()
                .map(|(title, _, _)| ListItem::new(title, title).into())
                .collect::<Vec<_>>()
                .into(),
            submit_on_select: true,
            on_submit: Some(Rc::new(|text, _| {
                if let Some((_, _, fragment)) =
                    PAGES.iter().find(|(title, _, _)| *title == text.as_ref())
                {
                    crate::shared::follow_fragment(fragment);
                }
            })),
            label: Some("Search docs".into()),
            placeholder: Some("Search docs…".into()),
            ..Default::default()
        };

        let mut input = Autocomplete::new(options, cx);
        input.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div().flex().flex_col().gap_2().child("Search docs").child(
                        input
                            .border_1()
                            .border_color(styles::colors().input_edge)
                            .rounded_md()
                            .px_3()
                            .py_2(),
                    )
                }),
                content: Rc::new(move || {
                    div()
                        .max_h(px(230.))
                        .p_1()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .bg(styles::colors().paper)
                        .rounded_md()
                }),
                empty: Some(Rc::new(|_| div().p_2().child("No pages found."))),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .flex()
                        .justify_between()
                        .child(item.label.clone())
                        .children(
                            PAGES
                                .iter()
                                .find(|(title, _, _)| *title == item.label.as_ref())
                                .map(|(_, section, _)| {
                                    div()
                                        .text_sm()
                                        .text_color(styles::colors().muted)
                                        .child(*section)
                                }),
                        )
                }),
                ..Default::default()
            },
            cx,
        );
        input
    })
}
