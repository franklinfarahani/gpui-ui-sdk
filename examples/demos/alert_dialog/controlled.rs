use super::{actions, question};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::dialog::AlertDialogOptions;
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let open = window
        .use_state(cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone();
    let alert = question(window, cx, Default::default());
    alert.root.configure(
        AlertDialogOptions {
            open: Some(open.get()),
            on_open_change: Some(Rc::new(move |next, _| open.set(next))),
            ..Default::default()
        },
        window,
        cx,
    );
    let trigger = alert.trigger("Review Changes", None, false, window, cx);
    let content = alert.surface(window, cx, |_, _, _| {
        alert
            .shell(
                "Discard unsaved changes?",
                "Your edits will be lost if you leave without saving.",
            )
            .child(
                actions()
                    .child(alert.cancel("Keep Editing"))
                    .child(alert.answer("Discard")),
            )
    });
    div()
        .child(trigger)
        .children(alert.backdrop())
        .children(content)
}
