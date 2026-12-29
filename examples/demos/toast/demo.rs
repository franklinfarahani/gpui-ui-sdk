use super::{Look, layout, push, queue, region};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastAction, ToastOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Create Event", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Friday, June 12 at 10:00 AM".into()),
                action: Some(ToastAction::new("Undo", |_, _, _, _| log("Event removed"))),
                ..ToastOptions::new("Event created")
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
