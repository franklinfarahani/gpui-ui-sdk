use super::variant::fruit_parts;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    lists::{ListEntry, ListItem},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let groups: [(&str, &[&str]); 3] = [
            (
                "Tree fruits",
                &["Apple", "Apricot", "Cherry", "Lemon", "Peach", "Pear"],
            ),
            (
                "Berries",
                &["Blackberry", "Blueberry", "Grape", "Strawberry"],
            ),
            ("Tropical", &["Avocado", "Banana", "Mango", "Pineapple"]),
        ];
        let mut items = Vec::new();
        for (label, fruits) in groups {
            if !items.is_empty() {
                items.push(ListEntry::Separator);
            }
            items.push(ListEntry::Group {
                label: label.into(),
                items: fruits
                    .iter()
                    .map(|&fruit| ListItem::new(fruit, fruit))
                    .collect(),
            });
        }
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: items.into(),
                label: Some("Fruit".into()),
                placeholder: Some("e.g. Peach".into()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Fruit"), cx);
        field
    });
    div().w(px(320.)).max_w_full().child(field)
}
