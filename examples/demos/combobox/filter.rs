// Adapted from UI SDK's combobox filter example (Apache-2.0).
use super::variant::{country_parts, filter_countries};
use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions},
    lists::{ListEntry, ListFilter, ListItem},
    select::{
        Select, SelectContent, SelectItem, SelectItemIndicator, SelectLabel, SelectTrigger,
        SelectValue,
    },
};
use std::rc::Rc;

const MODES: [(&str, &str); 3] = [
    ("contains", "Contains"),
    ("startsWith", "Starts with"),
    ("fuzzy", "Fuzzy"),
];

fn label_subsequence(label: &str, query: &str) -> bool {
    let query = query.to_lowercase();
    let mut remaining = query.chars();
    let mut next = remaining.next();
    for ch in label.chars().flat_map(char::to_lowercase) {
        if Some(ch) == next {
            next = remaining.next();
        }
    }
    next.is_none()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let combo = window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(filter_countries());

        options.label = Some("Country".into());
        options.placeholder = Some("Try “an”, “swd” or “deutschland”".into());
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(country_parts(), cx);
        combo
    });
    let target = combo.clone();
    styles::stack()
        .child(
            Select::new()
                .items(MODES.map(|(key, label)| ListEntry::from(ListItem::new(key, label))))
                .default_value("contains")
                .on_value_change(move |value, _, window, cx| {
                    let filter = match value.as_deref() {
                        Some("contains") => ListFilter::Contains,
                        Some("startsWith") => ListFilter::StartsWith,
                        Some("fuzzy") => ListFilter::Custom(Rc::new(|item, query| {
                            label_subsequence(&item.label, query)
                        })),
                        _ => return,
                    };
                    target.update(cx, |combo, cx| combo.set_filter(filter, window, cx));
                })
                .child(SelectLabel::new().child("Filter"))
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(styles::trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(MODES.map(|(key, label)| {
                            SelectItem::new(key).map(styles::item).child(label).child(
                                SelectItemIndicator::new()
                                    .map(styles::item_indicator)
                                    .child(styles::check_icon()),
                            )
                        })),
                ),
        )
        .child(combo)
}
