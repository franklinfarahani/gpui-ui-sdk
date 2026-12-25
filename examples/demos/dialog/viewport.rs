use super::{scrollable::terms, state};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    dialog::{DialogContentProps, DialogViewport, DialogViewportProps},
    popups::PopupFocusTarget,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let trigger = dialog.trigger("Read Terms", None, window, cx);
    let viewport = DialogViewport::bind(
        &dialog.root,
        DialogViewportProps {
            placed: true,
            keep_mounted: false,
        },
        |_| {
            let content = dialog.surface(
                DialogContentProps {
                    initial_focus: PopupFocusTarget::Content,
                    ..Default::default()
                },
                window,
                cx,
                |_, _, _| terms(&dialog, false),
            );
            div().size_full().child(
                div()
                    .id("terms-viewport")
                    .size_full()
                    .overflow_y_scroll()
                    .child(div().flex().justify_center().p_4().children(content)),
            )
        },
    );
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(viewport)
}
