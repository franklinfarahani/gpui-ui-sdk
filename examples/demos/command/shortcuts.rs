use super::variant;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::command::*;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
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
        .input(
            CommandInput::new(move |_, editor| {
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.line)
                    .child(editor)
            })
            .placeholder(|_| "Search settings…".into()),
        );
        variant::rows(command, cx)
    });
    variant::frame(command)
}
