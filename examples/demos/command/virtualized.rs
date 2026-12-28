use super::variant;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let command = window.use_state(cx, |window, cx| {
        let items = (1..=10_000)
            .map(|n| {
                CommandDataItem {
                    value: format!("command-{n}"),
                    label: format!("Command {n}").into(),
                    ..Default::default()
                }
                .into()
            })
            .collect();
        let command = Command::new(
            "Search 10,000 commands",
            CommandOptions {
                items,
                ..Default::default()
            },
            window,
            cx,
        )
        .virtualized(px(256.))
        .input(variant::input("Search 10,000 commands…"));
        variant::plain_rows(command, cx).list(CommandList::new(|_| div().px_1()))
    });
    variant::frame(command)
}
