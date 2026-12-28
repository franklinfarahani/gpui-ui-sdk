use super::variant::{fruit_parts, fruits, matched_row};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{autocomplete::*, combobox::ComboboxParts};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: fruits(),
                label: Some("Favorite fruit".into()),
                placeholder: Some("e.g. berry".into()),
                ..Default::default()
            },
            cx,
        );

        field.set_parts(
            ComboboxParts {
                item_text: Some(Rc::new(|item, text| matched_row(item, text, true))),
                ..fruit_parts("Favorite fruit")
            },
            cx,
        );
        field
    })
}
