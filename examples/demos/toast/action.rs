use super::{Look, layout, push, queue, region};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{
    ToastAction, ToastActionHandler, ToastCancel, ToastDismissHandler, ToastDismissReason,
    ToastOptions,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Archive Message", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                action: Some(ToastAction::new("Undo", |_, _, _, _| log("Message restored"))),
                cancel: Some(ToastCancel {
                    label: "Dismiss".into(),
                    on_cancel: Some(ToastActionHandler::new(|_, _, _, _| log("Kept archived"))),
                }),
                on_dismiss: Some(ToastDismissHandler::new(|details| {
                    let reason = match details.reason {
                        ToastDismissReason::Timeout => "timeout",
                        ToastDismissReason::ClosePress => "close-press",
                        ToastDismissReason::EscapeKey => "escape-key",
                        ToastDismissReason::Swipe => "swipe",
                        ToastDismissReason::Action => "action",
                        ToastDismissReason::Imperative => "imperative",
                    };
                    log(format!("Closed ({reason})"));
                })),
                ..ToastOptions::new("Message archived")
            });
        }))
        .child(region(
            toaster,
            Default::default(),
            Look::default(),
            window,
            cx,
        ))
}
