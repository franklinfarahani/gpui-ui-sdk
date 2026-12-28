// Adapted from UI SDK's RTL Autocomplete example (Apache-2.0).
use super::variant::search_parts;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    autocomplete::{Autocomplete, AutocompleteOptions},
    lists::ListItem,
};
use std::rc::Rc;

const CITIES: [&str; 7] = [
    "القاهرة",
    "القدس",
    "الرباط",
    "الرياض",
    "بيروت",
    "دبي",
    "عمّان",
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut field = Autocomplete::new(
            AutocompleteOptions {
                items: CITIES
                    .into_iter()
                    .map(|city| ListItem::new(city, city).into())
                    .collect(),
                label: Some("المدينة".into()),
                placeholder: Some("مثلاً: دبي".into()),
                inline_complete: true,
                ..Default::default()
            },
            cx,
        );

        let mut parts = search_parts("المدينة");
        // GPUI has no inherited DOM direction. Align the input, label and suggestions explicitly.
        parts.rtl = true;
        let input = parts.input;
        parts.input = Rc::new(move |editor| input(editor.text_right()).text_right());
        let item = parts.item;
        parts.item = Rc::new(move |state| item(state).text_right());
        field.set_parts(parts, cx);
        field
    })
}
