use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let command = window.use_state(cx, |window, cx| {
        use gpui_ui_sdk::platform::{ShortcutPlatform, is_apple};
        let platform = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        let items = [
            ("profile", "Profile", "mod+p"),
            ("billing", "Billing", "mod+b"),
            ("settings", "Settings", "mod+s"),
        ]
        .into_iter()
        .map(|(key, label, shortcut)| {
            CommandDataItem {
                value: key.into(),
                label: label.into(),
                shortcut: Some(shortcut.into()),
                ..Default::default()
            }
            .into()
        })
        .collect();
        Command::new(
            "Search settings…",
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
                .child(
                    div()
                        .flex()
                        .w_full()
                        .justify_between()
                        .child(props.label.clone())
                        .child(CommandShortcut::state(&Default::default(), props, platform).text),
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
