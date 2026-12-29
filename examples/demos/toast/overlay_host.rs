use crate::shared::alert_dialog::{
    confirm::{CONSEQUENCE, Projects},
    host,
};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    dialog::{ConfirmOptions, create_confirm},
    overlays::create_overlays,
    toast::{ToastOptions, ToastPriority, ToasterOptions, create_toaster},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (overlays, toaster, confirm, projects) = window
        .use_state(cx, |_, cx| {
            let overlays = create_overlays();
            let toaster = create_toaster(ToasterOptions {
                overlays: overlays.clone(),
                ..Default::default()
            });
            let confirm = create_confirm::<ConfirmOptions>(Some(overlays.clone()));
            (overlays, toaster, confirm, Projects::new(cx))
        })
        .read(cx)
        .clone();
    let rows = projects.render(
        move |name, window, cx| {
            Box::pin(confirm.ask(
                Some(ConfirmOptions {
                    title: format!("Delete {name}?").into(),
                    description: Some(CONSEQUENCE.into()),
                    confirm_label: "Delete".into(),
                    ..Default::default()
                }),
                None,
                window,
                cx,
            ))
        },
        move |name| {
            toaster.success(ToastOptions {
                priority: Some(ToastPriority::Assertive),
                ..ToastOptions::new(format!("{name} deleted"))
            });
        },
        cx,
    );
    div().child(rows).child(host(&overlays, window, cx))
}
