use super::{Look, after, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastOptions, ToastPromiseMessages};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Default", &toaster, |toaster, _, _| {
            toaster.show("Event created");
        }))
        .child(push("Success", &toaster, |toaster, _, _| {
            toaster.success("Changes saved");
        }))
        .child(push("Info", &toaster, |toaster, _, _| {
            toaster.info("A new version is available");
        }))
        .child(push("Warning", &toaster, |toaster, _, _| {
            toaster.warning("Storage is almost full");
        }))
        .child(push("Error", &toaster, |toaster, _, _| {
            toaster.error("Couldn't save changes");
        }))
        .child(push("Loading", &toaster, |toaster, window, cx| {
            let upload = after(Duration::from_secs(2), Ok::<(), ()>(()), window, cx);
            toaster.promise(
                upload,
                ToastPromiseMessages {
                    loading: ToastOptions::new("Uploading photos…"),
                    success: Some(Box::new(|_| ToastOptions::new("Photos uploaded"))),
                    error: Some(Box::new(|_| ToastOptions::new("Upload failed"))),
                },
                cx,
            );
        }))
        .child(region(
            toaster,
            Default::default(),
            Look {
                icons: true,
                ..Default::default()
            },
            window,
            cx,
        ))
}
