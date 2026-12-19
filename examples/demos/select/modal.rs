use crate::shared::{
    log,
    styles::{self, check_icon, row, stack, trigger_icon},
};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    select::*,
};

const STATUSES: [(&str, &str); 4] = [
    ("backlog", "Backlog"),
    ("todo", "Todo"),
    ("in-progress", "In Progress"),
    ("done", "Done"),
];

const MODES: [(SelectModal, &str); 3] = [
    (SelectModal::Pointer, "Pointer"),
    (SelectModal::Full, "Modal"),
    (SelectModal::Off, "Non-modal"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let modal = window.use_state(cx, |_, _| SelectModal::Pointer);
    let current = *modal.read(cx);
    stack()
        .child(
            row()
                .id("modes")
                .role(gpui::accesskit::Role::Group)
                .aria_label("Modal")
                .children(MODES.map(|(mode, label)| {
                    let modal = modal.clone();
                    Button::new()
                        .id(label)
                        .map(|button| styles::button(button, mode == current))
                        .on_click(move |_, _, cx| modal.write(cx, mode))
                        .child(label)
                })),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Status"))
                .child(
                    Select::new()
                        .modal(current)
                        .default_value("todo")
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .children(STATUSES.map(|(value, label)| {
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
        .child(
            row().child(
                Button::new()
                    .id("save-draft")
                    .map(|button| styles::button(button, false))
                    .on_click(|_, _, _| log("Pressed Save Draft"))
                    .child("Save Draft"),
            ),
        )
}
