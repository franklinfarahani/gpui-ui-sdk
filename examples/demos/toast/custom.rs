use super::{Look, layout, push, queue, region};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastAction, ToastOptions, ToastRegionOptions};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("New Message", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Can you review the draft?".into()),
                data: Some(Rc::new("HG")),
                action: Some(ToastAction::new("Reply", |_, _, _, _| {
                    log("Replying to Hollis Grant")
                })),
                ..ToastOptions::new("Hollis Grant")
            });
        }))
        .child(region(
            toaster,
            ToastRegionOptions::default(),
            Look {
                custom: true,
                ..Default::default()
            },
            window,
            cx,
        ))
}
