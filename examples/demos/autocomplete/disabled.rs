use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts, lists::ListItem};
use std::rc::Rc;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: ["Apple", "Banana", "Blackberry", "Blueberry", "Cherry"]
                    .into_iter()
                    .map(|f| ListItem::new(f, f).disabled(f == "Banana").into())
                    .collect::<Vec<_>>()
                    .into(),
                label: Some("Some suggestions disabled".into()),
                placeholder: Some("Type “b”".into()),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                input: Rc::new(move |input| {
                    let input = input.focus_visible(styles::search_focus);
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child("Some suggestions disabled")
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
        field
    });
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w(px(330.))
        .child("Disabled")
        .child(window.use_state(cx, |_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    label: Some("Disabled".into()),
                    disabled: true,
                    default_value: Some("Banana".into()),
                    ..Default::default()
                },
                cx,
            )
        }))
        .child("Read-only")
        .child(window.use_state(cx, |_, cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    label: Some("Read-only".into()),
                    read_only: true,
                    default_value: Some("Cherry".into()),
                    ..Default::default()
                },
                cx,
            )
        }))
        .child(field)
}
