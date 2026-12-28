use super::variant::search_parts;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::{ListFilter, ListItem, SearchFilter},
};
use std::rc::Rc;

const TAGS: [(&str, &[&str]); 6] = [
    ("feature", &["enhancement", "request"]),
    ("fix", &["bug", "patch"]),
    ("docs", &["documentation", "readme"]),
    ("performance", &["speed", "slow"]),
    ("security", &["vulnerability"]),
    ("refactor", &["cleanup"]),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: TAGS
                    .into_iter()
                    .map(|(label, keywords)| {
                        let mut tag = ListItem::new(label, label);
                        tag.keywords = keywords.iter().copied().map(Into::into).collect();
                        tag.into()
                    })
                    .collect(),
                label: Some("Tag".into()),
                placeholder: Some("Try “bug”".into()),
                filter: SearchFilter::List(ListFilter::StartsWith),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(|_| div().p_2().child("No tags found."))),
                item: Rc::new(|item| {
                    let hint = TAGS
                        .iter()
                        .find(|(label, _)| *label == item.label.as_ref())
                        .and_then(|(_, keywords)| keywords.first().copied());
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                        .when_some(hint, |row, hint| {
                            row.child(
                                div()
                                    .text_sm()
                                    .text_color(styles::colors().muted)
                                    .child(hint),
                            )
                        })
                }),
                ..search_parts("Tag")
            },
            cx,
        );
        field
    })
}
