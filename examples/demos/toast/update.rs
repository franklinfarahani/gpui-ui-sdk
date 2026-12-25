use super::{Look, layout, push, queue, region};
use crate::shared::log;
use gpui::{App, Task, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastOptions, ToastType};
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    let upload = window.use_state(cx, |_, _| None::<Task<()>>);
    layout()
        .child(push(
            "Upload Report",
            &toaster,
            move |toaster, window, cx| {
                let id = toaster.loading(ToastOptions {
                    id: Some("upload".into()),
                    ..ToastOptions::new("Uploading report.pdf… 0%")
                });
                let toaster = toaster.clone();
                let executor = cx.background_executor().clone();
                let task = window.spawn(cx, async move |_| {
                    for progress in (20..=100).step_by(20) {
                        executor.timer(Duration::from_millis(700)).await;
                        let options = if progress == 100 {
                            ToastOptions {
                                r#type: Some(ToastType::Success),
                                ..ToastOptions::new("Report uploaded")
                            }
                        } else {
                            ToastOptions::new(format!("Uploading report.pdf… {progress}%"))
                        };
                        if !toaster.update(&id, options) {
                            log("Upload canceled");
                            break;
                        }
                    }
                });
                upload.update(cx, |upload, _| *upload = Some(task));
            },
        ))
        .child(push("Cancel Upload", &toaster, |toaster, _, _| {
            toaster.dismiss(Some("upload"));
        }))
        .child(push("Dismiss All", &toaster, |toaster, _, _| {
            toaster.dismiss(None);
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
