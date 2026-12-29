use super::{actions, input, state};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    dialog::{DialogOpenChangeReason, DialogOptions},
    form::Form,
    input::Input,
    popups::PopupChangeOptions,
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(
        window,
        cx,
        DialogOptions {
            on_open_change: Some(Rc::new(|open, details| {
                if !open && let Some(value) = &details.return_value {
                    log(format!("Submitted: {value}"));
                }
            })),
            ..Default::default()
        },
    );
    let trigger = dialog.trigger("New Article", None, window, cx);
    let value = window
        .use_state(cx, |_, _| Rc::new(Cell::new("draft")))
        .read(cx)
        .clone();
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        let controller = dialog.root.api().clone();
        let submit = |label: &'static str, result, solid| {
            let value = value.clone();
            styles::button(Button::new().r#type(ButtonType::Submit).id(label), solid)
                .on_click(move |_, _, _| value.set(result))
                .child(label)
        };
        let submitters = actions()
            .child(submit("Save Draft", "draft", false))
            .child(submit("Publish", "published", true));
        dialog
            .shell("New article", "Save it as a draft or publish it now.")
            .child(
                Form::new()
                    .on_submit(move |_, window, cx| {
                        controller.close(
                            PopupChangeOptions {
                                reason: Some(DialogOpenChangeReason::ClosePress),
                                ..Default::default()
                            },
                            Some(value.get().to_string()),
                            window,
                            cx,
                        );
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(input(
                                "Title",
                                Input::new()
                                    .name("title")
                                    .required(true)
                                    .default_value("Shipping updates for spring"),
                            ))
                            .child(submitters),
                    ),
            )
    });
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
