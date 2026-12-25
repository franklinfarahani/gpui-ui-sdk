use super::{actions, question};
use crate::shared::{dialog::button, styles};
use gpui::{App, Role, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::dialog::{AlertDialogClose, AlertDialogCloseProps, AlertDialogOptions};
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let attempted = window
        .use_state(cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone();
    let alert = question(
        window,
        cx,
        AlertDialogOptions {
            pending_announcement: "Deleting project".into(),
            ..Default::default()
        },
    );
    let trigger = alert.trigger("Delete Project", None, false, window, cx);
    let content = alert.surface(window, cx, |_, _, _| {
        let cancel = alert.cancel("Cancel");
        let mut error = None;
        let confirm = AlertDialogClose::bind(&alert.root, "delete".into(), alert.answer.clone(),
            AlertDialogCloseProps { value: Some("confirm".into()), ..Default::default() }
                .action(move |_, _, window, cx| {
                    let failed = !attempted.replace(true);
                    let wait = cx.background_executor().timer(Duration::from_millis(1200));
                    window.spawn(cx, async move |_| {
                        wait.await;
                        if failed { Err(SharedString::from("Couldn't delete the project.")) } else { Ok(()) }
                    })
                }),
            |state| {
                error = state.error;
                button(if state.pending { "Deleting…" } else if error.is_some() { "Try Again" } else { "Delete" }, true)
            });
        alert.shell("Delete project?", "This permanently deletes the project, its files and its deployment history for everyone on your team.")
            .children(error.map(|message| {
                div()
                    .id("delete-error")
                    .role(Role::Alert)
                    .aria_label(message.clone())
                    .a11y_synthetic_children(|tree| {
                        tree.parent_node().set_live(gpui::accesskit::Live::Assertive);
                    })
                    .text_color(styles::colors().danger)
                    .child(message)
            }))
            .child(actions().child(cancel).child(confirm))
    });
    div()
        .child(trigger)
        .children(alert.backdrop())
        .children(content)
}
