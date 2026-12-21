use crate::shared::styles::{self, check_icon, minus_icon, select_all_icon, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const REGIONS: [(&str, &str); 5] = [
    ("us-east", "US East"),
    ("us-west", "US West"),
    ("europe", "Europe"),
    ("asia-pacific", "Asia Pacific"),
    ("south-america", "South America"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Regions"))
        .child(
            Select::new()
                .multiple()
                .default_value(["us-east", "europe", "asia-pacific"])
                .placeholder("Select regions")
                .child(
                    SelectTrigger::new()
                        .map(styles::trigger)
                        .child(
                            SelectValue::new()
                                .map(styles::value)
                                .max_labels(2)
                                .get_more_label(|count| format!("{count} more").into()),
                        )
                        .child(trigger_icon()),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .child(
                            SelectSelectAll::new()
                                .map(styles::select_all)
                                .child("Select all")
                                .with_state(|all, state| {
                                    all.when(state.checked, |all| {
                                        all.child(select_all_icon(check_icon()))
                                    })
                                    .when(state.indeterminate, |all| {
                                        all.child(select_all_icon(minus_icon()))
                                    })
                                }),
                        )
                        .child(SelectSeparator::new().map(styles::separator))
                        .children(REGIONS.map(|(value, label)| {
                            SelectItem::new(value).map(styles::item).child(label).child(
                                SelectItemIndicator::new()
                                    .map(styles::item_indicator)
                                    .child(check_icon()),
                            )
                        })),
                ),
        )
}
