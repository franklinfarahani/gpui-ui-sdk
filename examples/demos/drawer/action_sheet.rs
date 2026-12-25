use super::{close, panel, state};
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{button::Button, popups::PopupOpenOptions};

const CHOICES: [(&str, &str); 4] = [
    ("Share", "share"),
    ("Duplicate", "duplicate"),
    ("Delete", "delete"),
    ("Cancel", "cancel"),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let drawer = state(window, cx, Default::default());
    let controller = drawer.root.api().clone();
    let focus = window.use_state(cx, |_, cx| {
        CHOICES.map(|_| cx.focus_handle().tab_stop(true))
    });
    let trigger = styles::button(
        Button::new().id("photo-options").child("Photo Options"),
        false,
    )
    .on_click(move |_, window, cx| {
        let result = controller.open(PopupOpenOptions::default(), window, cx);
        window
            .spawn(cx, async move |_| {
                match result.await.return_value.as_deref() {
                    None | Some("cancel") => log("Canceled"),
                    Some(value) => log(format!("Chose {value}")),
                }
            })
            .detach();
    });
    let focus = focus.read(cx).clone();
    let content = drawer.surface(
        "Beach.jpg",
        "Taken today at 9:41.",
        window,
        cx,
        |_, _, _| {
            panel()
                .child(drawer.heading("Beach.jpg", "Taken today at 9:41."))
                .children(
                    CHOICES
                        .into_iter()
                        .zip(focus)
                        .map(|((label, value), focus)| {
                            close(&drawer.root, focus, label, false, Some(value))
                        }),
                )
        },
    );
    div()
        .child(trigger)
        .children(drawer.backdrop())
        .children(content)
}
