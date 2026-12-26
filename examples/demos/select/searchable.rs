use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    lists::{ListAnnouncement, ListEntry},
    lists::{ListFilter, ListItem},
    select::*,
};

const COUNTRIES: [(&str, &str); 24] = [
    ("ar", "Argentina"),
    ("au", "Australia"),
    ("at", "Austria"),
    ("be", "Belgium"),
    ("br", "Brazil"),
    ("ca", "Canada"),
    ("cl", "Chile"),
    ("cn", "China"),
    ("dk", "Denmark"),
    ("fi", "Finland"),
    ("fr", "France"),
    ("de", "Germany"),
    ("gr", "Greece"),
    ("in", "India"),
    ("ie", "Ireland"),
    ("it", "Italy"),
    ("jp", "Japan"),
    ("mx", "Mexico"),
    ("nl", "Netherlands"),
    ("no", "Norway"),
    ("pt", "Portugal"),
    ("es", "Spain"),
    ("se", "Sweden"),
    ("ch", "Switzerland"),
];

fn country(index: usize) -> ListItem {
    let (value, label) = COUNTRIES[index];
    ListItem::new(value, label)
}

fn country_item(country: &ListItem) -> SelectItem {
    SelectItem::new(country.value.clone())
        .label(country.label.clone())
        .map(styles::item)
        .child(SelectItemText::new().map(styles::item_text))
        .child(
            SelectItemIndicator::new()
                .map(styles::item_indicator)
                .child(check_icon()),
        )
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Country"))
        .child(
            Select::new()
                .items((0..COUNTRIES.len()).map(country))
                .empty_items([ListEntry::Group {
                    label: "Popular".into(),
                    items: [5, 11, 16].map(country).into(),
                }])
                .placeholder("Select a country")
                .filter(ListFilter::Contains)
                .announcement(|change| match change {
                    ListAnnouncement::Results { count, .. } => {
                        let noun = if *count == 1 { "country" } else { "countries" };
                        Some(format!("{count} {noun} found").into())
                    }
                    ListAnnouncement::Removed { .. } => None,
                })
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content_with_list)
                        .child(
                            SelectInput::new("Search countries")
                                .map(styles::input)
                                .placeholder("Search countries…"),
                        )
                        .child(
                            SelectEmpty::new()
                                .map(styles::empty)
                                .child("No countries found."),
                        )
                        .child(
                            SelectList::new()
                                .map(styles::list)
                                .with_state(|list, state| {
                                    let entries = state.items.iter().flat_map(|items| items.iter());
                                    list.children(entries.map(|entry| {
                                        match entry {
                                            ListEntry::Group { label, items } => SelectGroup::new()
                                                .map(styles::group)
                                                .child(
                                                    SelectGroupLabel::new()
                                                        .map(styles::group_label)
                                                        .child(label.clone()),
                                                )
                                                .children(items.iter().map(country_item))
                                                .into_any_element(),
                                            ListEntry::Item(item) => {
                                                country_item(item).into_any_element()
                                            }
                                            ListEntry::Separator => {
                                                SelectSeparator::new().into_any_element()
                                            }
                                        }
                                    }))
                                }),
                        ),
                ),
        )
}
