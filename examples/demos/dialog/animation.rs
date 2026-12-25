use super::{actions, state};
use crate::shared::log;
use gpui::{Animation, AnimationExt, App, Window, div, prelude::*, px};
use gpui_ui_sdk::dialog::{DialogContentProps, DialogOptions};
use std::{rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(
        window,
        cx,
        DialogOptions {
            enter_duration: Duration::from_millis(300),
            exit_duration: Duration::from_millis(300),
            on_open_change_complete: Some(Rc::new(|open| {
                log(if open {
                    "Finished opening"
                } else {
                    "Finished closing"
                });
            })),
            ..Default::default()
        },
    );
    let trigger = dialog.trigger("Slide In", None, window, cx);
    let content = dialog.surface(
        DialogContentProps {
            keep_mounted: true,
            ..Default::default()
        },
        window,
        cx,
        |state, _, _| {
            let open = state.open;
            let panel = dialog
                .shell(
                    "Slide and fade",
                    "300ms in and out. Focus returns as soon as it starts closing.",
                )
                .child(actions().child(dialog.close("Close", true, None)));
            div().child(panel.with_animation(
                if open { "dialog-enter" } else { "dialog-exit" },
                Animation::new(Duration::from_millis(300)),
                move |panel, phase| {
                    let visible = if open { phase } else { 1. - phase };
                    panel.opacity(visible).top(px(16. * (1. - visible)))
                },
            ))
        },
    );
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
