// Adapted from UI SDK's grouped combobox example (Apache-2.0).
use super::variant::search_parts;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions, ComboboxParts},
    lists::{ListData, ListEntry, ListItem},
};
use std::rc::Rc;

fn timezones() -> ListData {
    vec![
        ListEntry::Group {
            label: "Americas".into(),
            items: vec![
                ListItem::new("America/New_York", "New York"),
                ListItem::new("America/Chicago", "Chicago"),
                ListItem::new("America/Denver", "Denver"),
                ListItem::new("America/Los_Angeles", "Los Angeles"),
                ListItem::new("America/Sao_Paulo", "São Paulo"),
            ],
        },
        ListEntry::Separator,
        ListEntry::Group {
            label: "Europe".into(),
            items: vec![
                ListItem::new("Europe/London", "London"),
                ListItem::new("Europe/Paris", "Paris"),
                ListItem::new("Europe/Berlin", "Berlin"),
                ListItem::new("Europe/Madrid", "Madrid"),
            ],
        },
        ListEntry::Separator,
        ListEntry::Group {
            label: "Asia & Pacific".into(),
            items: vec![
                ListItem::new("Asia/Tokyo", "Tokyo"),
                ListItem::new("Asia/Singapore", "Singapore"),
                ListItem::new("Asia/Kolkata", "Kolkata"),
                ListItem::new("Australia/Sydney", "Sydney"),
            ],
        },
    ]
    .into()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default().items(timezones());
        options.label = Some("Timezone".into());
        options.placeholder = Some("Search cities…".into());
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(
            ComboboxParts {
                group_label: Rc::new(|label| {
                    div()
                        .px_2()
                        .text_sm()
                        .text_color(styles::colors().muted)
                        .child(label)
                }),
                separator: Rc::new(|| div().my_1().h(px(1.)).bg(styles::colors().line_faint)),
                empty: Some(Rc::new(|_| div().p_2().child("No cities found."))),
                ..search_parts("Timezone", Some("Show timezones"))
            },
            cx,
        );
        combo
    })
}
