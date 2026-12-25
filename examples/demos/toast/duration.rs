use super::{Look, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastCancel, ToastDuration, ToastOptions};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("1 Second", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                duration: Some(ToastDuration::Timed(Duration::from_secs(1))),
                ..ToastOptions::new("Link copied")
            });
        }))
        .child(push("5 Seconds", &toaster, |toaster, _, _| {
            toaster.show("Changes saved");
        }))
        .child(push("Until Dismissed", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                duration: Some(ToastDuration::Persistent),
                dismissible: Some(false),
                cancel: Some(ToastCancel {
                    label: "Got It".into(),
                    on_cancel: None,
                }),
                ..ToastOptions::new("Your session expires in 5 minutes")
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
