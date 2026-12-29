use super::{Look, after, layout, push, region};
use crate::shared::log;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::toast::{
    ToastAction, ToastDuration, ToastOptions, ToasterOptions, create_toaster,
};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = window
        .use_state(cx, |_, _| {
            create_toaster(ToasterOptions {
                duration: ToastDuration::Timed(Duration::from_secs(6)),
                ..Default::default()
            })
        })
        .read(cx)
        .clone();
    layout()
        .child(push("Delete File", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Q3 report.pdf".into()),
                action: Some(ToastAction::new("Undo", |_, _, window, cx| {
                    let task = after(
                        Duration::from_millis(1500),
                        Ok::<(), SharedString>(()),
                        window,
                        cx,
                    );
                    window.spawn(cx, async move |_| {
                        let result = task.await;
                        log("Q3 report.pdf restored");
                        result
                    })
                })),
                ..ToastOptions::new("File deleted")
            });
        }))
        .child(region(
            toaster,
            Default::default(),
            Look {
                pending_label: Some("Restoring…"),
                ..Default::default()
            },
            window,
            cx,
        ))
}
