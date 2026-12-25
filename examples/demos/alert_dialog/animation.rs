use super::{actions, question};
use gpui::{Animation, AnimationExt, App, Window, div, prelude::*, px};
use gpui_ui_sdk::dialog::AlertDialogOptions;
use std::time::Duration;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let duration = Duration::from_millis(250);
    let alert = question(
        window,
        cx,
        AlertDialogOptions {
            enter_duration: duration,
            exit_duration: duration,
            ..Default::default()
        },
    );
    let trigger = alert.trigger("Leave Workspace", None, false, window, cx);
    let content = alert.surface(window, cx, |state, _, _| {
        let open = state.open;
        let panel = alert
            .shell(
                "Leave this workspace?",
                "You'll lose access to its projects until someone invites you again.",
            )
            .child(
                actions()
                    .child(alert.cancel("Cancel"))
                    .child(alert.answer("Leave")),
            );
        div().child(panel.with_animation(
            if open { "alert-enter" } else { "alert-exit" },
            Animation::new(duration),
            move |panel, phase| {
                let visible = if open { phase } else { 1. - phase };
                panel.opacity(visible).top(px(16. * (1. - visible)))
            },
        ))
    });
    div()
        .child(trigger)
        .children(alert.backdrop())
        .children(content)
}
