use crate::shared::styles::{self, check_icon, chevron_down_icon, chevron_up_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const TIME_ZONES: [(&str, &[(&str, &str)]); 4] = [
    (
        "North America",
        &[
            ("est", "Eastern Standard Time"),
            ("cst", "Central Standard Time"),
            ("mst", "Mountain Standard Time"),
            ("pst", "Pacific Standard Time"),
            ("akst", "Alaska Standard Time"),
            ("hst", "Hawaii Standard Time"),
        ],
    ),
    (
        "Europe & Africa",
        &[
            ("gmt", "Greenwich Mean Time"),
            ("cet", "Central European Time"),
            ("eet", "Eastern European Time"),
            ("west", "Western European Summer Time"),
            ("cat", "Central Africa Time"),
            ("eat", "East Africa Time"),
        ],
    ),
    (
        "Asia",
        &[
            ("msk", "Moscow Time"),
            ("ist", "India Standard Time"),
            ("cst-china", "China Standard Time"),
            ("jst", "Japan Standard Time"),
            ("kst", "Korea Standard Time"),
            ("ist-indonesia", "Indonesia Central Standard Time"),
        ],
    ),
    (
        "Australia & Pacific",
        &[
            ("awst", "Australian Western Standard Time"),
            ("acst", "Australian Central Standard Time"),
            ("aest", "Australian Eastern Standard Time"),
            ("nzst", "New Zealand Standard Time"),
            ("fjt", "Fiji Time"),
        ],
    ),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Time zone"))
        .child(
            Select::new()
                .placeholder("Select a time zone")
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
                            SelectScrollUpArrow::new()
                                .map(styles::scroll_up_arrow)
                                .child(chevron_up_icon()),
                        )
                        .child(SelectList::new().map(styles::list).children(
                            TIME_ZONES.map(|(label, zones)| {
                                SelectGroup::new()
                                    .map(styles::group)
                                    .child(
                                        SelectGroupLabel::new()
                                            .map(styles::group_label)
                                            .child(label),
                                    )
                                    .children(zones.iter().map(|&(value, label)| {
                                        SelectItem::new(value)
                                            .map(styles::item)
                                            .child(label)
                                            .child(
                                                SelectItemIndicator::new()
                                                    .map(styles::item_indicator)
                                                    .child(check_icon()),
                                            )
                                    }))
                            }),
                        ))
                        .child(
                            SelectScrollDownArrow::new()
                                .map(styles::scroll_down_arrow)
                                .child(chevron_down_icon()),
                        ),
                ),
        )
}
