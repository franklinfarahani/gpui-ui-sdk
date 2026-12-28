use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let query = Rc::new(std::cell::RefCell::new(gpui::SharedString::default()));
    let text = query.clone();
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: [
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
                ]
                .into_iter()
                .map(|fruit| ListItem::new(fruit, fruit).into())
                .collect::<Vec<_>>()
                .into(),
                label: Some("Fruit".into()),
                placeholder: Some("Type “berry”".into()),
                on_value_change: Some(Rc::new(move |value, _| *query.borrow_mut() = value.clone())),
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
                        .child(
                            div().flex().children(
                                AutocompleteItemText::state(
                                    &item.label,
                                    &text.borrow(),
                                    gpui_ui_sdk::text::MatchMode::Contains,
                                )
                                .segments
                                .into_iter()
                                .map(|(segment, matched)| {
                                    div()
                                        .when(matched, |d| d.font_weight(gpui::FontWeight::BOLD))
                                        .child(segment)
                                }),
                            ),
                        )
                }),

                ..Default::default()
            },
            cx,
        );
        field
    });
    div().w(px(330.)).max_w_full().child(field)
}
