use super::variant::{country_parts, keyword_countries};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::{
    combobox::{Combobox, ComboboxOptions},
    lists::{ListAnnouncement, ListEntry},
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let countries = keyword_countries();
        let recent = [9, 12, 15].map(|index| {
            let ListEntry::Item(item) = &countries[index] else {
                unreachable!()
            };
            item.clone()
        });
        let mut options = ComboboxOptions::default()
            .items(countries)
            .announcement(|change| match change {
                ListAnnouncement::Results { count, .. } => {
                    Some(format!("{count} countries match").into())
                }
                _ => None,
            });
        options.label = Some("Country".into());
        options.placeholder = Some("Search countries…".into());
        options.empty_items = Some(Rc::from([ListEntry::Group {
            label: "Recent".into(),
            items: recent.into(),
        }]));
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(country_parts(), cx);
        combo
    })
}
