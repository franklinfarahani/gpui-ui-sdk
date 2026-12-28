use super::variant::search_parts;
use crate::shared::log;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    combobox::ComboboxParts,
    form::Form,
    lists::ListItem,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let field = window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: [
                    "react hooks",
                    "tailwind grid",
                    "web components",
                    "vue v-model",
                ]
                .into_iter()
                .map(|query| ListItem::new(query, query).into())
                .collect(),
                label: Some("Search".into()),
                name: Some("q".into()),
                placeholder: Some("Search…".into()),
                submit_on_select: true,
                on_submit: Some(Rc::new(|query, _| log(format!("Searched “{query}”")))),
                ..Default::default()
            },
            cx,
        );
        field.set_parts(
            ComboboxParts {
                empty: Some(Rc::new(|_| div().p_2().child("No results."))),
                ..search_parts("")
            },
            cx,
        );
        field
    });

    div()
        .id("autocomplete-search")
        .role(Role::Search)
        .child(Form::new().child(field))
}
