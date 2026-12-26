use super::variant::{parts, row};
use gpui::{App, IntoElement, Styled as _, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, create_combobox_controller},
    lists::ListItem,
};
use std::rc::Rc;

const PEOPLE: [(&str, &str, &str); 4] = [
    ("ada", "Ada Lovelace", "Engineering"),
    ("grace", "Grace Hopper", "Research"),
    ("katherine", "Katherine Johnson", "Science"),
    ("barbara", "Barbara Liskov", "Engineering"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let controller = create_combobox_controller();
        let people = PEOPLE
            .into_iter()
            .map(|(key, name, role)| {
                let mut item = ListItem::new(key, name);
                item.keywords = vec![key.into(), role.into()];
                item.into()
            })
            .collect::<Vec<_>>()
            .into();
        let mut options = ComboboxOptions::default().items(people);
        options.controller = Some(controller.clone());
        options.label = Some("Assignee".into());
        let mut parts = parts("Assignee", controller);
        parts.item = Rc::new(|item| {
            let note = PEOPLE
                .iter()
                .find(|(_, name, _)| item.label == *name)
                .map(|(user, _, role)| format!("@{user} · {role}"))
                .unwrap_or_default();
            row(&item)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(item.label)
                        .child(div().text_sm().child(note)),
                )
                .when(item.selected, |row| row.child("✓"))
        });

        let mut combo = Combobox::new(options, cx);
        combo.set_parts(parts, cx);
        combo
    })
}
