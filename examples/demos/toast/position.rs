use super::{Look, layout, push, queue, region};
use crate::shared::styles;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastAlign, ToastOptions, ToastRegionOptions, ToastSide};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    let side = window.use_state(cx, |_, _| SharedString::from("Bottom"));
    let align = window.use_state(cx, |_, _| SharedString::from("End"));
    let options = ToastRegionOptions {
        side: if side.read(cx).as_ref() == "Top" {
            ToastSide::Top
        } else {
            ToastSide::Bottom
        },
        align: match align.read(cx).as_ref() {
            "Start" => ToastAlign::Start,
            "Center" => ToastAlign::Center,
            _ => ToastAlign::End,
        },
        ..Default::default()
    };
    layout()
        .child(styles::select_control("Side", &["Top", "Bottom"], side, cx))
        .child(styles::select_control(
            "Align",
            &["Start", "Center", "End"],
            align,
            cx,
        ))
        .child(push("Create Event", &toaster, |toaster, _, _| {
            toaster.show(ToastOptions {
                description: Some("Friday, June 12 at 10:00 AM".into()),
                ..ToastOptions::new("Event created")
            });
        }))
        .child(region(toaster, options, Look::default(), window, cx))
}
