use crate::shared::styles::{self, check_icon, stack, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const COUNTRIES: [(&str, &str); 6] = [
    ("ca", "Canada"),
    ("dk", "Denmark"),
    ("fr", "France"),
    ("de", "Germany"),
    ("jp", "Japan"),
    ("es", "Spain"),
];

// Each field's label, and whether it is disabled or read-only.
const FIELDS: [(&str, bool, bool); 3] = [
    ("Billing country", true, false),
    ("Shipping from", false, true),
    ("Shipping to", false, false),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    stack().children(FIELDS.map(|(label, disabled, read_only)| {
        Field::new()
            .id(label)
            .map(styles::field)
            .child(FieldLabel::new().map(styles::field_label).child(label))
            .child(
                Select::new()
                    .default_value((disabled || read_only).then_some("fr"))
                    .placeholder("Select a country")
                    .disabled(disabled)
                    .read_only(read_only)
                    .child(
                        SelectTrigger::new()
                            .map(styles::trigger)
                            .child(SelectValue::new().map(styles::value))
                            .child(trigger_icon()),
                    )
                    .child(
                        SelectContent::new()
                            .map(styles::content)
                            .children(COUNTRIES.map(|(value, label)| {
                                SelectItem::new(value)
                                    .map(styles::item)
                                    .disabled(value == "dk")
                                    .child(label)
                                    .child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                            })),
                    ),
            )
    }))
}
