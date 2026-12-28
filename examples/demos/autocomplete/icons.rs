use super::variant::search_parts;
use crate::shared::styles::{self, Icon};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{
        Autocomplete, AutocompleteItemIcon, AutocompleteItemIconProps, AutocompleteOptions,
    },
    combobox::ComboboxParts,
    lists::ListItem,
};
use std::rc::Rc;

const MAIL: [(&str, &str); 6] = [
    ("Starred", "m12 2 3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1Z"),
    ("Drafts", "M14 6l4 4M4 20l4-1L21 6a2.8 2.8 0 0 0-4-4L4 15z"),
    ("Replies", "m9 10-5 5 5 5M4 15h12a4 4 0 0 0 0-8h-3"),
    (
        "Attachments",
        "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8zM14 2v6h6",
    ),
    ("Archived", "M4 8v12h16V8M3 4h18v4H3zM10 12h4"),
    (
        "Scheduled",
        "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0ZM12 6v6l4 2",
    ),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: MAIL
                    .into_iter()
                    .map(|(label, _)| ListItem::new(label, label).into())
                    .collect(),
                label: Some("Search mail".into()),
                placeholder: Some("Search mail…".into()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(|_| div().p_2().child("No searches found."))),
                item: Rc::new(|item| {
                    let icon = MAIL.iter().find(|(label, _)| *label == item.label.as_ref());
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .when_some(icon, |row, (label, path)| {
                            row.child(
                                AutocompleteItemIcon(AutocompleteItemIconProps {
                                    mirror: *label == "Replies",
                                })
                                .bind(|_| {
                                    div()
                                        .flex_none()
                                        .when(!item.highlighted, |icon| {
                                            icon.text_color(styles::colors().muted)
                                        })
                                        .child(Icon(path, 16.))
                                }),
                            )
                        })
                        .child(item.label)
                }),
                ..search_parts("")
            },
            cx,
        );
        field
    })
}
