use super::variant;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::command::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let command = window.use_state(cx, |window, cx| {
        let command = Command::new(
            "Search commands",
            CommandOptions {
                items: vec![
                    variant::group("Suggestions", variant::suggestions()),
                    CommandEntry::Separator,
                    variant::group("Settings", variant::settings(true)),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
        .input(variant::search("Type a command or search…"))
        .empty(variant::empty());
        variant::rows(command, cx)
    });
    variant::frame(command)
}
