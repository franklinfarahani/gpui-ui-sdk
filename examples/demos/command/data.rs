use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        let items = vec![
            CommandEntry::Group(CommandDataGroup {
                label: "Navigation".into(),
                items: vec![
                    CommandDataItem {
                        value: "home".into(),
                        label: "Go home".into(),
                        keywords: vec!["start".into()],
                        ..Default::default()
                    },
                    CommandDataItem {
                        value: "inbox".into(),
                        label: "Open inbox".into(),
                        shortcut: Some("mod+i".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            CommandEntry::Group(CommandDataGroup {
                label: "Preferences".into(),
                items: vec![
                    CommandDataItem {
                        value: "theme".into(),
                        label: "Change theme…".into(),
                        items: Some(vec!["Light".into(), "Dark".into(), "System".into()]),
                        ..Default::default()
                    },
                    CommandDataItem {
                        value: "language".into(),
                        label: "Change language…".into(),
                        items: Some(vec!["English".into(), "Español".into(), "Français".into()]),
                        ..Default::default()
                    },
                    CommandDataItem {
                        value: "sign-out".into(),
                        label: "Sign out".into(),
                        shortcut: Some("mod+shift+q".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
        ];
        Command::new(
            "Search commands…",
            CommandOptions {
                items,
                on_action: Some(std::rc::Rc::new(|key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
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
        .empty(CommandEmpty::new(|_| {
            div().p_4().child("No results found.")
        }))
        .item(move |props, state| {
            div()
                .px_2()
                .h(px(32.))
                .flex()
                .items_center()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.surface_2))
                .when(state.disabled, |row| row.opacity(0.5))
                .child(props.label.clone())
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
