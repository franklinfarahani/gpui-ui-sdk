use crate::shared::{
    log,
    styles::{self, check_icon, trigger_icon},
};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    field::{Field, FieldDescription, FieldError, FieldLabel},
    form::{Form, ValidityKey},
    select::*,
};

const METHODS: [(&str, &str); 3] = [
    ("standard", "Standard"),
    ("express", "Express"),
    ("overnight", "Overnight"),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Form::new()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .on_submit(|data, _, _| {
            log(format!(
                "Submitted shipping={}",
                data.get("shipping").and_then(gpui_ui_sdk::forms::FormValue::as_text).map(|value| value.as_ref()).unwrap_or("null")
            ))
        })
        .child(
            Field::new()
                .name("shipping")
                .map(styles::field)
                .child(
                    FieldLabel::new()
                        .map(styles::field_label)
                        .child("Shipping method"),
                )
                .child(
                    Select::new()
                        .required(true)
                        .placeholder("Select a shipping method")
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(SelectContent::new().map(styles::content).children(
                            METHODS.map(|(value, label)| {
                                SelectItem::new(value)
                                    .map(styles::item)
                                    .child(label)
                                    .child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                            }),
                        )),
                )
                .child(
                    FieldDescription::new()
                        .map(styles::field_description)
                        .child("Express arrives in two business days."),
                )
                .child(
                    FieldError::new()
                        .r#match(ValidityKey::ValueMissing)
                        .map(styles::field_error)
                        .child("Choose a shipping method."),
                ),
        )
        .child(
            Button::new()
                .r#type(ButtonType::Submit)
                .map(|button| styles::button(button, true))
                .child("Continue"),
        )
}
