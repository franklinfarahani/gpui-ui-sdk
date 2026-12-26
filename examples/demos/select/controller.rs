use crate::shared::{
    log,
    styles::{self, check_icon, row, stack, trigger_icon},
};
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    lists::{ListItem},
    select::*,
};

const STATUSES: [(&str, &str); 4] = [
    ("backlog", "Backlog"),
    ("todo", "Todo"),
    ("in-progress", "In Progress"),
    ("done", "Done"),
];

fn button(label: &'static str) -> Button {
    Button::new()
        .id(label)
        .map(|button| styles::button(button, false))
        .child(label)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let status = window
        .use_state(cx, |_, _| SelectController::<SharedString>::new())
        .read(cx)
        .clone();
    stack()
        .child(
            row().flex_wrap()
                .child(button("Open and Wait").on_click({
                    let status = status.clone();
                    move |_, window, cx| {
                        let closed = status.open(Default::default(), window, cx);
                        let status = status.clone();
                        cx.spawn(async move |_| {
                            let (reason, _) = closed.await;
                            let value = status.get_value();
                            log(format!(
                                "Closed by {}, with {}",
                                reason.as_str(),
                                value.as_deref().unwrap_or("nothing")
                            ))
                        })
                        .detach();
                    }
                }))
                .child(button("Mark Done").on_click({
                    let status = status.clone();
                    move |_, window, cx| {
                        status.set_value(Some("done".into()), Default::default(), window, cx);
                    }
                }))
                .child(button("Clear").on_click({
                    let status = status.clone();
                    move |_, window, cx| {
                        status.clear(Default::default(), window, cx);
                    }
                }))
                .child(button("Focus").on_click({
                    let status = status.clone();
                    move |_, window, cx| status.focus(window, cx)
                })),
        )
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Status"))
                .child(
                    SelectTrigger::new()
                        .controller(&status)
                        .map(styles::trigger)
                        .child(SelectValue::new().map(styles::value))
                        .child(trigger_icon()),
                ),
        )
        .child(
            Select::new()
                .controller(&status)
                .items(STATUSES.map(|(value, label)| ListItem::new(value, label)))
                .placeholder("Select a status")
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
        )
}
