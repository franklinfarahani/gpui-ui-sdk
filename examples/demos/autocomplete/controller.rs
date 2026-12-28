use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_autocomplete_controller())
        .read(cx)
        .clone();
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
                placeholder: Some("e.g. Mango".into()),
                controller: Some(controller.clone()),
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
    div()
        .w(px(360.))
        .max_w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(field)
        .child(
            div()
                .flex()
                .gap_2()
                .children(["Open", "Type Pea", "Clear", "Focus"].map(|action| {
                    let c = controller.clone();
                    div()
                        .id(action)
                        .px_2()
                        .py_1()
                        .border_1()
                        .rounded_md()
                        .border_color(styles::colors().input_edge)
                        .cursor_pointer()
                        .child(action)
                        .on_click(move |_, w, cx| match action {
                            "Open" => {
                                c.set_open(true, Default::default(), w, cx);
                            }
                            "Clear" => {
                                c.clear(Default::default(), w, cx);
                            }
                            "Type Pea" => {
                                c.set_value("Pea", Default::default(), w, cx);
                            }
                            _ => c.focus(w, cx),
                        })
                })),
        )
}
