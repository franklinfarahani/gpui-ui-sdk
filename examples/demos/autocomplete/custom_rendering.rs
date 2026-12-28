use super::variant::search_parts;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::ListItem,
};
use std::rc::Rc;

const PAGES: [(&str, &str, &str); 6] = [
    ("Installation", "Get Started", "installation"),
    ("Composition", "Concepts", "composition"),
    ("Build Your Own", "Concepts", "build-your-own"),
    ("Styling", "Guides", "styling"),
    ("API Reference", "Reference", "api-reference"),
    ("Accessibility", "Reference", "accessibility"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let options = AutocompleteOptions {
            items: PAGES
                .into_iter()
                .map(|(title, _, _)| ListItem::new(title, title).into())
                .collect(),
            // GPUI routes a highlighted option through the page bridge.
            // Make the first match available to Enter as soon as the user types.
            auto_highlight: true,
            submit_on_select: true,
            on_submit: Some(Rc::new(|text, _| {
                if let Some((_, _, fragment)) =
                    PAGES.iter().find(|(title, _, _)| *title == text.as_ref())
                {
                    crate::shared::follow_fragment(fragment);
                }
            })),
            label: Some("Jump to".into()),
            placeholder: Some("e.g. Styling".into()),
            ..Default::default()
        };

        let mut input = Autocomplete::new(options, cx);
        input.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(|_| div().p_2().child("No sections found."))),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .flex()
                        .justify_between()
                        .gap_2()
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
                ..search_parts("Jump to")
            },
            cx,
        );
        input
    })
}
