use super::variant;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::command::*;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let command = window.use_state(cx, |window, cx| {
        let command = Command::new(
            "Search settings",
            CommandOptions {
                items: vec![variant::group("Settings", variant::settings(true))],
                on_action: Some(Rc::new(|key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(variant::input("Search settings…"));
        variant::rows(command, cx)
    });
    variant::frame(command)
}
