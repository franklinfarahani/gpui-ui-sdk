use super::{actions, backdrop, centered, state};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    dialog::{DialogBackdrop, DialogContentProps, DialogOptions},
    popups::Modal,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(
        window,
        cx,
        DialogOptions {
            modal: Modal::TrapFocus,
            ..Default::default()
        },
    );
    let trigger = dialog.trigger("Delete Draft", None, window, cx);
    let content = dialog.surface(
        DialogContentProps {
            inline: true,
            ..Default::default()
        },
        window,
        cx,
        |_, _, _| {
            dialog
                .shell(
                    "Delete this draft?",
                    "The preview keeps its dialog inside the frame.",
                )
                .child(
                    actions()
                        .child(dialog.close("Cancel", false, None))
                        .child(dialog.close("Delete", true, Some("delete"))),
                )
        },
    );
    let dim = DialogBackdrop::bind(&dialog.root, |_| backdrop());
    div()
        .relative()
        .w(px(320.))
        .h(px(235.))
        .border_1()
        .rounded_md()
        .p_4()
        .child(trigger)
        .children(dim)
        .when_some(content, |el, content| el.child(centered().child(content)))
}
