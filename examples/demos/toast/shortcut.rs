use super::{Look, layout, push, render_region};
use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{
    ToastAction, ToastDuration, ToastOptions, ToastRegion, ToastRegionInternalOptions,
    ToastRegionOptions, ToasterOptions, create_toaster,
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
    let region = window.use_state(cx, |window, cx| {
        let defaults = ToastRegionOptions::default();
        ToastRegion::with_options(
            ToastRegionInternalOptions {
                toaster: toaster.clone(),
                side: defaults.side,
                align: defaults.align,
                max_visible: defaults.max_visible,
                expanded: defaults.expanded,
                shortcut: Some("alt+t".into()),
                pending_announcement: defaults.pending_announcement,
                debug: defaults.debug,
                label: "Alerts".into(),
                placed: true,
            },
            window,
            cx,
        )
        .render_with(|parts, window, _| render_region(parts, Look::default(), window))
    });
    layout()
        .child(push("Send Message", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                action: Some(ToastAction::new("Undo", |_, _, _, _| log("Message unsent"))),
                ..ToastOptions::new("Message sent")
            });
        }))
        .child(region)
}
