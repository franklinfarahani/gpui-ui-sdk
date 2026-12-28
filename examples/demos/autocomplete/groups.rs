use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: [
                    (
                        "Tree fruits",
                        vec!["Apple", "Apricot", "Cherry", "Lemon", "Peach", "Pear"],
                    ),
                    (
                        "Berries",
                        vec!["Blackberry", "Blueberry", "Grape", "Strawberry"],
                    ),
                    ("Tropical", vec!["Avocado", "Banana", "Mango", "Pineapple"]),
                ]
                .into_iter()
                .map(|(label, items)| gpui_ui_sdk::lists::ListEntry::Group {
                    label: label.into(),
                    items: items
                        .into_iter()
                        .map(|fruit| ListItem::new(fruit, fruit))
                        .collect(),
                })
                .collect::<Vec<_>>()
                .into(),
                label: Some("Fruit".into()),
                placeholder: Some("e.g. Pear".into()),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div().flex().flex_col().gap_2().child("Fruit").child(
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
                empty: Some(Rc::new(|_| div().p_2().child("No fruits found."))),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .map(|row| styles::search_option(row, item.highlighted))
                        .child(item.label)
                }),

                ..Default::default()
            },
            cx,
        );
        field
    });
    div().w(px(330.)).max_w_full().child(field)
}
