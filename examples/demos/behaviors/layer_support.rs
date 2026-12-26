// Adapted from UI SDK's persistent support chat example (Apache-2.0).
use crate::shared::{
    dialog::{backdrop, button, description, panel, title},
    log, styles,
};
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    dialog::{
        Dialog, DialogBackdrop, DialogClose, DialogCloseProps, DialogContent, DialogContentProps,
        DialogOpenChangeReason, DialogOptions, DialogTrigger, DialogTriggerProps,
    },
    input::Input,
    kernel::{ChangeReason, is_dismissal},
    platform::bind_persistent_layer,
};
use std::rc::Rc;

struct Support {
    dialog: Rc<Dialog>,
    trigger: FocusHandle,
    content: FocusHandle,
    cancel: FocusHandle,
    delete: FocusHandle,
    messages: Vec<SharedString>,
    draft: SharedString,
}

impl Support {
    fn send(&mut self, cx: &mut Context<Self>) {
        if !self.draft.trim().is_empty() {
            self.messages.push(std::mem::take(&mut self.draft));
            self.messages
                .push("Thanks! Let me look into that for you.".into());
            cx.notify();
        }
    }
}

impl Render for Support {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.dialog.clone();
        let trigger = DialogTrigger::bind(
            &dialog,
            "delete-workspace".into(),
            self.trigger.clone(),
            DialogTriggerProps::default(),
            window,
            cx,
            |_| {
                button("Delete Workspace", true)
                    .debug_selector(|| "support-delete-workspace".into())
            },
        );
        let dim = DialogBackdrop::bind(&dialog, |_| backdrop());
        let body = DialogContent::bind(
            &dialog,
            self.content.clone(),
            DialogContentProps {
                label: Some("Delete this workspace?".into()),
                description: Some(
                    "Its projects and files go away for everyone on the team.".into(),
                ),
                ..Default::default()
            },
            window,
            cx,
            |_, _, _| {
                let close = |key: &'static str, label: SharedString, focus: FocusHandle, solid| {
                    DialogClose::bind(
                        &dialog,
                        key.into(),
                        focus,
                        DialogCloseProps {
                            value: Some(key.to_owned()),
                            label: Some(label),
                            ..Default::default()
                        },
                        move |_| button(if solid { "Delete" } else { "Cancel" }, solid),
                    )
                };
                panel()
                    .child(title("Delete this workspace?"))
                    .child(description(
                        "Its projects and files go away for everyone on the team.",
                    ))
                    .child(
                        styles::row()
                            .child(close("cancel", "Cancel".into(), self.cancel.clone(), false))
                            .child(close("delete", "Delete".into(), self.delete.clone(), true)),
                    )
            },
        );

        let edit = cx.weak_entity();
        let send = edit.clone();
        let colors = styles::colors();
        let chat = bind_persistent_layer(
            styles::stack()
                .id("support-chat")
                .role(gpui::Role::Region)
                .aria_label("Support chat")
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .p_2()
                .bg(colors.paper)
                .child("Support")
                .child("Ana is online")
                .child(
                    div()
                        .id("support-messages")
                        .role(gpui::Role::Log)
                        .aria_label("Messages")
                        .h_16()
                        .overflow_y_scroll()
                        .children(
                            self.messages
                                .iter()
                                .cloned()
                                .map(|message| div().text_sm().child(message)),
                        ),
                )
                .child(
                    styles::row()
                        .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter" {
                                this.send(cx);
                                window.prevent_default();
                            }
                        }))
                        .child(
                            Input::new()
                                .aria_label("Message")
                                .placeholder("Write a message")
                                .value(self.draft.clone())
                                .on_value_change(move |value, _, _, cx| {
                                    let _ = edit.update(cx, |this, cx| {
                                        this.draft = value.clone();
                                        cx.notify();
                                    });
                                })
                                .flex_1()
                                .p_1()
                                .border_1()
                                .border_color(colors.line),
                        )
                        .child(styles::button(Button::new(), false).child("Send").on_click(
                            move |_, _, cx| {
                                let _ = send.update(cx, |this, cx| this.send(cx));
                            },
                        )),
                ),
        );

        styles::stack()
            .child("Workspace")
            .child("Name · Design studio")
            .child("Plan · Team, 8 seats")
            .child("Projects · 12")
            .child(trigger)
            .children(dim)
            .children(body)
            .child(chat)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| Support {
        dialog: Rc::new(Dialog::new(
            DialogOptions {
                on_open_change: Some(Rc::new(|open, details| {
                    if open {
                        return;
                    }
                    let reason = match details.reason {
                        DialogOpenChangeReason::Back => ChangeReason::Back,
                        DialogOpenChangeReason::EscapeKey => ChangeReason::EscapeKey,
                        DialogOpenChangeReason::OutsidePress => ChangeReason::OutsidePress,
                        DialogOpenChangeReason::Swipe => ChangeReason::Swipe,
                        _ => ChangeReason::Imperative,
                    };
                    if is_dismissal(reason) {
                        log(format!("Dismissed by {}", reason.as_str()));
                    } else if let Some(value) = &details.return_value {
                        log(format!("Closed with {value}"));
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        cancel: cx.focus_handle().tab_stop(true),
        delete: cx.focus_handle().tab_stop(true),
        draft: SharedString::default(),
        messages: [
            "Hi! I'm Ana from support. Ask me anything about your workspace.",
            "Can I get my files back after deleting it?",
            "Yes, a deleted workspace can be restored for 30 days.",
        ]
        .map(SharedString::from)
        .into(),
    })
}
