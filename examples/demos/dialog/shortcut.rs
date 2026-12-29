use super::{actions, input, state};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    dialog::DialogOpenChangeReason,
    form::Form,
    input::{Input, InputType},
    popups::PopupChangeOptions,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let trigger = dialog.trigger("New Contact", Some("mod+j"), window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        let controller = dialog.root.api().clone();
        let form = Form::new()
            .on_submit(move |_, window, cx| {
                controller.close(
                    PopupChangeOptions {
                        reason: Some(DialogOpenChangeReason::ClosePress),
                        ..Default::default()
                    },
                    Some("save".into()),
                    window,
                    cx,
                );
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(input(
                        "Name",
                        Input::new()
                            .name("name")
                            .required(true)
                            .placeholder("Kofi Mensah"),
                    ))
                    .child(input(
                        "Email",
                        Input::new()
                            .name("email")
                            .required(true)
                            .r#type(InputType::Email)
                            .placeholder("kofi@example.com"),
                    ))
                    .child(
                        actions()
                            .child(dialog.close("Cancel", false, None))
                            .child(styles::button(
                                Button::new()
                                    .r#type(ButtonType::Submit)
                                    .child("Save Contact"),
                                true,
                            )),
                    ),
            );
        dialog
            .shell("New contact", "Add someone to your address book.")
            .child(form)
    });
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
