// Adapted from UI SDK's two people searches (Apache-2.0).
use super::variant::row;
use crate::shared::styles;
use gpui::{Div, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{ComboboxItemState, ComboboxOptions},
    lists::ListItem,
};

const PEOPLE: [(&str, &str, &str); 5] = [
    ("hollis", "Hollis Grant", "Owner"),
    ("ines", "Inès Moreau", "Admin"),
    ("kofi", "Kofi Mensah", "Member"),
    ("wren", "Wren Takahashi", "Member"),
    ("tomasz", "Tomasz Wójcik", "Guest"),
];

pub(super) fn options(label: &'static str) -> ComboboxOptions {
    let items = PEOPLE
        .into_iter()
        .map(|(username, name, _)| {
            let mut item = ListItem::new(username, name);
            item.keywords = vec![username.into()];
            item.into()
        })
        .collect();
    let mut options = ComboboxOptions::default().items(items);
    options.label = Some(label.into());
    options.placeholder = Some("Search people…".into());
    options
}

pub(super) fn person(item: &ComboboxItemState) -> (Div, &'static str) {
    let &(username, name, role) = PEOPLE
        .iter()
        .find(|(_, name, _)| item.label == *name)
        .expect("people list row");
    let badge = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded_full()
        .bg(styles::colors().surface_1)
        .border_1()
        .border_color(styles::colors().input_edge)
        .child(name.chars().next().unwrap().to_string());
    let text = div()
        .flex()
        .flex_col()
        .flex_1()
        .child(name)
        .child(styles::hint().child(format!("@{username}")));
    (row(item).child(badge).child(text), role)
}
