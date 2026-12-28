use super::variant;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::command::*;
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let command = window.use_state(cx, |window, cx| {
        let items = vec![
            variant::group(
                "Navigation",
                vec![
                    CommandDataItem {
                        label: "Go home".into(),
                        keywords: vec!["start".into()],
                        ..CommandDataItem::new("home")
                    },
                    CommandDataItem {
                        label: "Open inbox".into(),
                        shortcut: Some("mod+i".into()),
                        ..CommandDataItem::new("inbox")
                    },
                ],
            ),
            CommandEntry::Separator,
            variant::group(
                "Preferences",
                vec![
                    CommandDataItem {
                        label: "Change theme…".into(),
                        items: Some(
                            [("light", "Light"), ("dark", "Dark"), ("system", "System")]
                                .into_iter()
                                .map(|(key, label)| {
                                    CommandDataItem {
                                        label: label.into(),
                                        ..CommandDataItem::new(key)
                                    }
                                    .into()
                                })
                                .collect(),
                        ),
                        ..CommandDataItem::new("theme")
                    },
                    CommandDataItem {
                        label: "Change language…".into(),
                        items: Some(vec![
                            "English".into(),
                            "Français".into(),
                            "Deutsch".into(),
                            "日本語".into(),
                        ]),
                        ..CommandDataItem::new("language")
                    },
                    CommandDataItem {
                        label: "Sign out".into(),
                        shortcut: Some("mod+shift+q".into()),
                        ..CommandDataItem::new("sign-out")
                    },
                ],
            ),
        ];
        let command = Command::new(
            "Search commands",
            CommandOptions {
                items,
                on_action: Some(Rc::new(|key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(variant::input("Type a command…"))
        .empty(variant::empty());
        variant::plain_rows(command, cx)
    });
    variant::frame(command)
}
