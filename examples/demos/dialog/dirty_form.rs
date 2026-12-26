use super::{actions, input, state};
use crate::shared::styles;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    dialog::DialogOptions,
    input::{Textarea, TextareaController},
};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let draft = window
        .use_state(cx, |_, _| Rc::new(Cell::new((false, false))))
        .read(cx)
        .clone();
    let editor_controller = window
        .use_state(cx, |_, _| TextareaController::default())
        .read(cx)
        .clone();
    let (dirty, asking) = draft.get();
    dialog.root.configure(
        DialogOptions {
            dismissible: !dirty,
            on_dismiss_attempt: Some(Rc::new({
                let draft = draft.clone();
                move |_| draft.set((true, true))
            })),
            on_open_change: Some(Rc::new({
                let draft = draft.clone();
                move |open, _| {
                    if !open {
                        draft.set((false, false));
                    }
                }
            })),
            ..Default::default()
        },
        window,
        cx,
    );
    let trigger = dialog.trigger("Write a Post", None, window, cx);
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        let editor = Textarea::new()
            .controller(&editor_controller)
            .placeholder("What's new?")
            .on_value_change({
                let draft = draft.clone();
                move |value, _, window, _| {
                    draft.set((!value.is_empty(), false));
                    window.refresh();
                }
            });
        let buttons =
            if asking {
                let discard = dialog.root.api().clone();
                let keep_editing = editor_controller.clone();
                let discard_draft = editor_controller.clone();
                actions()
                    .child(
                        div()
                            .id("discard-warning")
                            .role(Role::Alert)
                            .aria_label("Discard your changes?")
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node()
                                    .set_live(gpui::accesskit::Live::Assertive);
                            })
                            .child("Discard your changes?"),
                    )
                    .child(
                        styles::button(Button::new().id("keep").child("Keep Editing"), false)
                            .on_click(move |_, window, cx| {
                                draft.set((true, false));
                                keep_editing.focus(window, cx);
                                window.refresh();
                            }),
                    )
                    .child(
                        styles::button(Button::new().id("discard").child("Discard"), true)
                            .on_click(move |_, window, cx| {
                                if discard.close(Default::default(), None, window, cx) {
                                    discard_draft.clear(Default::default(), window, cx);
                                }
                            }),
                    )
            } else {
                actions().child(dialog.close("Post", true, Some("post")))
            };
        dialog
            .shell("New post", "Share an update with your team.")
            .child(input("Post", editor))
            .child(buttons)
    });
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
