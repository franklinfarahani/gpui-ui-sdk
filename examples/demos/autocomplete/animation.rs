use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    lists::ListItem,
};
use std::rc::Rc;

const FRUITS: [&str; 15] = [
    "Apple",
    "Apricot",
    "Avocado",
    "Banana",
    "Blackberry",
    "Blueberry",
    "Cherry",
    "Grape",
    "Lemon",
    "Mango",
    "Orange",
    "Peach",
    "Pear",
    "Pineapple",
    "Strawberry",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let options = AutocompleteOptions {
            items: FRUITS
                .into_iter()
                .map(|fruit| ListItem::new(fruit, fruit).into())
                .collect::<Vec<_>>()
                .into(),
            label: Some("Favorite fruit".into()),
            placeholder: Some("e.g. Mango".into()),
            ..Default::default()
        };

        let mut input = Autocomplete::new(options, cx);
        input.set_parts(
            ComboboxParts {
                content_props: gpui_ui_sdk::combobox::ComboboxContentProps {
                    enter_duration: std::time::Duration::from_millis(160),
                    exit_duration: std::time::Duration::from_millis(160),
                    ..Default::default()
                },
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child("Favorite fruit")
                        .child(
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
        input
    })
}
