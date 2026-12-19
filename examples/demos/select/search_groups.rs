use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const REGIONS: [(&str, [(&str, &str); 3]); 3] = [
    (
        "Americas",
        [("br", "Brazil"), ("ca", "Canada"), ("mx", "Mexico")],
    ),
    (
        "Europe",
        [("fr", "France"), ("de", "Germany"), ("es", "Spain")],
    ),
    (
        "Asia Pacific",
        [("au", "Australia"), ("jp", "Japan"), ("sg", "Singapore")],
    ),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Country"))
        .child(
            Select::new()
                .placeholder("Select a country")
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
                        .child(SelectList::new().map(styles::list).children(REGIONS.map(
                            |(label, items)| {
                                SelectGroup::new()
                                    .map(styles::group)
                                    .child(
                                        SelectGroupLabel::new()
                                            .map(styles::group_label)
                                            .child(label),
                                    )
                                    .children(items.map(|(value, label)| {
                                        SelectItem::new(value)
                                            .label(label)
                                            .map(styles::item)
                                            .child(SelectItemText::new().map(styles::item_text))
                                            .child(
                                                SelectItemIndicator::new()
                                                    .map(styles::item_indicator)
                                                    .child(check_icon()),
                                            )
                                    }))
                            },
                        ))),
                ),
        )
}
