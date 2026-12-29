use super::host;
use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    dialog::{ConfirmOptions, confirm},
    overlays::OVERLAYS,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let archive = styles::button(Button::new().id("archive").child("Archive Project"), false)
        .on_click(|_, window, cx| {
            let answer = confirm(
                ConfirmOptions {
                    title: "Archive this project?".into(),
                    description: Some(
                        "It moves to Archived, and you can restore it anytime.".into(),
                    ),
                    confirm_label: "Archive".into(),
                    ..Default::default()
                },
                window,
                cx,
            );
            window
                .spawn(cx, async move |_| {
                    log(if answer.await {
                        "Archived the project"
                    } else {
                        "Kept the project"
                    });
                })
                .detach();
        });
    div()
        .child(archive)
        .child(OVERLAYS.with(|overlays| host(overlays, window, cx)))
}
