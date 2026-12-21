use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(_: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();

    let field = cx.new(|cx| {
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
                default_value: Some("Mango".into()),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    div().flex().flex_col().gap_2().child("Fruit").child(
                        input
                            .border_1()
                            .border_color(colors.line)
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
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .rounded_md()
                }),
                empty: Rc::new(|| div().p_2().child("No fruits found.")),
                item: Rc::new(move |item| {
                    div()
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .when(item.highlighted, |el| el.bg(colors.surface_2))
                        .child(item.label)
                }),

                ..Default::default()
            },
            cx,
        );
        field
    });
    {
        let api = field.read(cx).api();
        div()
            .w(px(330.))
            .max_w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(field)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .children(AutocompleteClear::default().bind(
                        div().cursor_pointer().child("Clear"),
                        api.clone(),
                        cx,
                    ))
                    .child(AutocompleteTrigger::bind(
                        div().cursor_pointer().child("Show fruits"),
                        api,
                    )),
            )
    }
}
