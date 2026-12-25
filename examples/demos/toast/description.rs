use super::{Look, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::ToastOptions;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    layout()
        .child(push("Show toast", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Monday, January 3rd at 6:00pm".into()),
                ..ToastOptions::new("Event has been created")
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
