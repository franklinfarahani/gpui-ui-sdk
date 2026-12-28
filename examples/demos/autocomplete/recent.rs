use super::variant::{matched_row, search_parts};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::{ListAnnouncement, ListEntry, ListItem},
};
use std::rc::Rc;

const RECENT: [&str; 4] = [
    "react hooks",
    "tailwind grid",
    "web components",
    "vue v-model",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: RECENT
                    .into_iter()
                    .chain(["react server components", "tailwind colors", "vue router"])
                    .map(|topic| ListItem::new(topic, topic).into())
                    .collect(),
                label: Some("Search docs".into()),
                placeholder: Some("Search docs…".into()),
                open_on_focus: true,
                empty_items: Some(Rc::from([ListEntry::Group {
                    label: "Recent searches".into(),
                    items: RECENT
                        .into_iter()
                        .map(|topic| ListItem::new(topic, topic))
                        .collect(),
                }])),
                announcement: Some(Rc::new(|change| match change {
                    ListAnnouncement::Results { count, .. } => {
                        let noun = if *count == 1 { "topic" } else { "topics" };
                        Some(format!("{count} {noun}").into())
                    }
                    _ => None,
                })),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(|_| div().p_2().child("No topics found."))),
                item_text: Some(Rc::new(|item, text| matched_row(item, text, false))),
                ..search_parts("")
            },
            cx,
        );
        field
    })
}
