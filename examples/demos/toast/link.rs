use super::{Look, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastAction, ToastOptions};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Send Invoice", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Hollis Grant · $240.00".into()),
                action: Some(ToastAction {
                    label: "View".into(),
                    href: Some("https://example.com/invoices".into()),
                    on_action: None,
                    dismiss: None,
                }),
                ..ToastOptions::new("Invoice sent")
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
