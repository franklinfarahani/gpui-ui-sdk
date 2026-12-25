use super::{actions, question};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::dialog::AlertDialogOptions;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let outer = question(window, cx, Default::default());
    let close_outer = outer.root.api().clone();
    let app = window.to_async(cx);
    let inner = question(
        window,
        cx,
        AlertDialogOptions {
            on_open_change: Some(Rc::new(move |open, details| {
                if !open && details.return_value.as_deref() == Some("confirm") {
                    let close_outer = close_outer.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| {
                            close_outer.close(Default::default(), None, window, cx)
                        });
                    })
                    .detach();
                }
            })),
            ..Default::default()
        },
    );
    inner.root.set_parent(outer.root.api());
    let trigger = outer.trigger("Delete Workspace", None, false, window, cx);
    let content = outer.surface(window, cx, |_, window, cx| {
        let open = inner.trigger("Delete", None, true, window, cx);
        let inside = inner.surface(window, cx, |_, _, _| {
            inner
                .shell(
                    "Are you absolutely sure?",
                    "There's no way to get the workspace back.",
                )
                .child(
                    actions()
                        .child(inner.cancel("Go Back"))
                        .child(inner.answer("Delete Workspace")),
                )
        });
        outer
            .shell(
                "Delete this workspace?",
                "All 12 projects and their deployments will be deleted for everyone on your team.",
            )
            .child(actions().child(outer.cancel("Cancel")).child(open))
            .children(inner.backdrop())
            .children(inside)
    });
    div()
        .child(trigger)
        .children(outer.backdrop())
        .children(content)
}
