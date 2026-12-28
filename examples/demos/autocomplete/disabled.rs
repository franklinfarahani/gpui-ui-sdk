use super::variant::{FRUITS, fruit_parts};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    lists::ListItem,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let disabled = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                label: Some("Disabled".into()),
                default_value: Some("Banana".into()),
                disabled: true,
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Disabled"), cx);
        field
    });
    let read_only = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                label: Some("Read-only".into()),
                default_value: Some("Cherry".into()),
                read_only: true,
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Read-only"), cx);
        field
    });
    let suggestions = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: FRUITS
                    .into_iter()
                    .enumerate()
                    .map(|(index, fruit)| {
                        ListItem::new(fruit, fruit).disabled(index % 3 == 0).into()
                    })
                    .collect(),
                label: Some("Some suggestions disabled".into()),
                placeholder: Some("Type “b”".into()),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(fruit_parts("Some suggestions disabled"), cx);
        field
    });
    div()
        .flex()
        .flex_col()
        .gap_4()
        .w(px(320.))
        .max_w_full()
        .child(disabled)
        .child(read_only)
        .child(suggestions)
}
