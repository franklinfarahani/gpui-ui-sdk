use super::{Look, layout, push, region};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{
    ToastAction, ToastDuration, ToastOptions, ToastRegionOptions, ToasterOptions, create_toaster,
};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = window
        .use_state(cx, |_, _| {
            create_toaster(ToasterOptions {
                duration: ToastDuration::Timed(Duration::from_secs(10)),
                ..Default::default()
            })
        })
        .read(cx)
        .clone();
    layout()
        .child(push("Send Message", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                action: Some(ToastAction::new("Undo", |_, _, _| log("Message unsent"))),
                ..ToastOptions::new("Message sent")
            });
        }))
        .child(region(
            toaster,
            ToastRegionOptions {
                shortcut: Some("alt+t".into()),
                ..Default::default()
            },
            Look::default(),
            window,
            cx,
        ))
}
