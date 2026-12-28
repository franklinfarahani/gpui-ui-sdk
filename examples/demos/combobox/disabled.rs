// Adapted from UI SDK's disabled combobox example (Apache-2.0).
use super::variant::{countries, search_parts};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts, ComboboxSelection},
    lists::{ListData, ListEntry},
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let items: ListData = countries()
        .iter()
        .cloned()
        .map(|entry| match entry {
            ListEntry::Item(item) if item.value == "dk".into() => item.disabled(true).into(),
            entry => entry,
        })
        .collect();
    styles::stack().children(
        [
            ("Billing country", true, false),
            ("Shipping from", false, true),
            ("Shipping to", false, false),
        ]
        .map(|(label, disabled, read_only)| {
            window.use_keyed_state(label, cx, |_, cx| {
                let mut options = ComboboxOptions::default()
                    .disabled(disabled)
                    .read_only(read_only)
                    .items(items.clone());
                options.label = Some(label.into());
                options.placeholder = Some("Search countries…".into());
                options.default_value = Some(ComboboxSelection::Single(
                    (disabled || read_only).then(|| "fr".into()),
                ));
                let mut combo = Combobox::new(options, cx);
                let parts = search_parts(label, Some("Show countries"));
                let item = parts.item.clone();
                let input = parts.input.clone();
                combo.set_parts(
                    ComboboxParts {
                        input: Rc::new(move |field| {
                            input(field).when(disabled, |row| row.opacity(0.5))
                        }),
                        item: Rc::new(move |state| {
                            let disabled = state.disabled;
                            item(state).when(disabled, |row| row.opacity(0.5))
                        }),
                        empty: Some(Rc::new(|_| div().p_2().child("No countries found."))),
                        ..parts
                    },
                    cx,
                );
                combo
            })
        }),
    )
}
