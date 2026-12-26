use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    button::{Button, ButtonType},
    combobox::ComboboxParts,
    form::Form,
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let items = ["Apple", "Apricot", "Banana", "Mango", "Pear"]
        .into_iter()
        .map(|name| ListItem::new(name, name).into())
        .collect::<Vec<_>>()
        .into();
    let root = window.use_state(cx, |_, cx| {
        let mut root = Autocomplete::new(
            AutocompleteOptions {
                default_value: Some("Apple".into()),
                name: Some("fruit".into()),
                label: Some("Fruit".into()),
                submit_on_select: false,
                items,
                ..Default::default()
            },
            cx,
        );
        root.set_parts(
            ComboboxParts {
                item: Rc::new(|item| {
                    styles::search_option(div().rounded_md().px_3().py_2(), item.highlighted)
                        .child(item.label)
                }),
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
                        .p_2()
                        .border_1()
                        .border_color(styles::colors().input_edge)
                        .bg(styles::colors().paper)
                        .rounded_md()
                }),
                ..Default::default()
            },
            cx,
        );
        root
    });
    Form::new()
        .on_submit(|data, _, _| log(format!("{data:?}")))
        .child(
            div().flex().flex_col().gap_3().child(root).child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new()
                            .r#type(ButtonType::Submit)
                            .map(|button| styles::button(button, true))
                            .child("Submit"),
                    )
                    .child(
                        Button::new()
                            .r#type(ButtonType::Reset)
                            .map(|button| styles::button(button, false))
                            .child("Reset"),
                    ),
            ),
        )
}
