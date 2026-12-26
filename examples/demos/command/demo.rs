use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    platform::{ShortcutPlatform, is_apple},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let platform = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        let group = |label: &'static str, items: [(&str, &'static str, Option<&str>); 3]| {
            CommandEntry::Group(CommandDataGroup {
                label: label.into(),
                items: items
                    .into_iter()
                    .map(|(value, label, shortcut)| CommandDataItem {
                        value: value.into(),
                        label: label.into(),
                        disabled: value == "calculator",
                        shortcut: shortcut.map(String::from),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
        };
        Command::new(
            "Type a command or search…",
            CommandOptions {
                items: vec![
                    group(
                        "Suggestions",
                        [
                            ("calendar", "Calendar", None),
                            ("emoji", "Search Emoji", None),
                            ("calculator", "Calculator", None),
                        ],
                    ),
                    CommandEntry::Separator,
                    group(
                        "Settings",
                        [
                            ("profile", "Profile", Some("mod+p")),
                            ("billing", "Billing", Some("mod+b")),
                            ("settings", "Settings", Some("mod+s")),
                        ],
                    ),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
        .input(CommandInput::new(move |_, editor| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(editor)
        }))
        .list(CommandList::new(|_| div().p_1().max_h(px(312.))))
        .empty(CommandEmpty::new(|_| {
            div().p_4().child("No results found.")
        }))
        .item(move |props, state| {
            let shortcut =
                CommandShortcut::state(&CommandShortcutProps::default(), props, platform);
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_2()
                .py_1()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.surface_2))
                .when(state.disabled, |row| row.opacity(0.45))
                .child(props.label.clone())
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted)
                        .child(shortcut.text),
                )
        })
    });
    div()
        .w(px(360.))
        .max_w_full()
        .bg(colors.paper)
        .border_1()
        .border_color(colors.line)
        .rounded_lg()
        .child(command)
}
