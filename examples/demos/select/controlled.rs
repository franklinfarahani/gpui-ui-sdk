use crate::shared::{
    log,
    styles::{self, check_icon, row, stack, trigger_icon},
};
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    select::*,
};

const ROLES: [(&str, &str); 5] = [
    ("viewer", "Viewer"),
    ("commenter", "Commenter"),
    ("editor", "Editor"),
    ("admin", "Admin"),
    ("owner", "Owner"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let value = window.use_state(cx, |_, _| Some(SharedString::from("viewer")));
    let open = window.use_state(cx, |_, _| false);
    stack()
        .child(
            row()
                .child(
                    Button::new()
                        .id("make-editor")
                        .map(|button| styles::button(button, false))
                        .on_click({
                            let value = value.clone();
                            move |_, _, cx| value.write(cx, Some("editor".into()))
                        })
                        .child("Make Editor"),
                )
                .child(
                    Button::new()
                        .id("open")
                        .map(|button| styles::button(button, false))
                        .on_click({
                            let open = open.clone();
                            move |_, _, cx| open.write(cx, true)
                        })
                        .child("Open"),
                ),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Role"))
                .child(
                    Select::new()
                        .value(value.read(cx).clone())
                        .on_value_change({
                            let value = value.clone();
                            move |next, details, _, cx| {
                                if next.as_deref() == Some("owner") {
                                    details.cancel();
                                    log("Only the owner can transfer ownership");
                                    return;
                                }
                                value.write(cx, next.clone());
                                log(format!(
                                    "value: {} ({})",
                                    next.as_deref().unwrap_or("null"),
                                    details.reason.as_str()
                                ));
                            }
                        })
                        .open(*open.read(cx))
                        .on_open_change({
                            let open = open.clone();
                            move |next, details, _, cx| {
                                open.write(cx, next);
                                log(format!("open: {next} ({})", details.reason.as_str()));
                            }
                        })
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .children(ROLES.map(|(value, label)| {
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
