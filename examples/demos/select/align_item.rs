use crate::shared::styles::{self, check_icon, row, stack, trigger_icon};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    field::{Field, FieldLabel},
    label::Label,
    select::*,
};

const PRIORITIES: [(&str, &str); 5] = [
    ("urgent", "Urgent"),
    ("high", "High"),
    ("medium", "Medium"),
    ("low", "Low"),
    ("none", "No priority"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let aligned = window.use_state(cx, |_, _| true);
    let align = *aligned.read(cx);
    stack()
        .child(
            row().child(
                Label::new()
                    .map(styles::check_label)
                    .child(
                        Checkbox::new()
                            .map(styles::checkbox)
                            .checked(align)
                            .on_checked_change(move |next, _, _, cx| {
                                let next = *next == true.into();
                                aligned.update(cx, |aligned, cx| {
                                    *aligned = next;
                                    cx.notify();
                                });
                            })
                            .child(
                                CheckboxIndicator::new()
                                    .map(styles::checkbox_indicator)
                                    .child(check_icon()),
                            ),
                    )
                    .child("Align item with trigger"),
            ),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Priority"))
                .child(
                    Select::new()
                        .default_value("medium")
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .align_item_with_trigger(align)
                                .children(PRIORITIES.map(|(value, label)| {
                                    SelectItem::new(value)
                                        .map(styles::item)
                                        .child(label)
                                        .child(
                                            SelectItemIndicator::new()
                                                .map(styles::item_indicator)
                                                .child(check_icon()),
                                        )
                                })),
                        ),
                ),
        )
}
