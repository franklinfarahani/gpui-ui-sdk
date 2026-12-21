use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    platform::{ShortcutPlatform, is_apple},
};

use gpui::{Context, Entity, Focusable, Render, WeakEntity};
use gpui_ui_sdk::{
    button::Button,
    overlays::{Dialog, OverlayHost},
    shortcuts::{Shortcuts, bind_shortcuts},
};
use std::rc::Rc;
struct Search {
    host: WeakEntity<OverlayHost>,
    shortcuts: Entity<Shortcuts>,
}
fn show(host: &WeakEntity<OverlayHost>, window: &mut Window, cx: &mut App) {
    let _ = host.update(cx, |host, cx| {
        if host.top().is_some() {
            return;
        }
        let owner = cx.weak_entity();
        let command = palette(window, cx, move |window, cx| {
            let _ = owner.update(cx, |host, cx| {
                if let Some(id) = host.top() {
                    host.close(id, None, window, cx);
                }
            });
        });
        let input = command.focus_handle(cx);
        let dialog = Dialog::build("Command palette", move |_, _| {
            div().w(px(300.)).child(command.clone()).into_any_element()
        })
        .focus_targets(Some(input), None);
        host.open(dialog, window, cx);
    });
}
impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let host = self.host.clone();
        bind_shortcuts(
            div().child(
                Button::new()
                    .id("search")
                    .map(|button| styles::button(button, false))
                    .child(if is_apple(cx) {
                        "Search   ⌘K"
                    } else {
                        "Search   Ctrl+K"
                    })
                    .on_click(move |_, window, cx| show(&host, window, cx)),
            ),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
}
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let mut host = OverlayHost::empty(window, cx);
        let owner = cx.weak_entity();
        let callback = owner.clone();
        let shortcuts = cx.new(|_| Shortcuts::default());
        shortcuts.update(cx, |shortcuts, _| {
            shortcuts.register(
                "mod+k",
                move |_, window, cx| show(&callback, window, cx),
                Default::default(),
            );
        });
        let page = cx.new(|_| Search {
            host: owner,
            shortcuts,
        });
        host.set_page(page, cx);
        host
    })
}

fn palette(
    window: &mut Window,
    cx: &mut App,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Entity<Command> {
    let app = window.to_async(cx);
    let close = Rc::new(close);
    let colors = styles::colors();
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
    cx.new(|cx| {
        Command::new(
            "Type a command or search…",
            CommandOptions {
                on_action: Some(Rc::new(move |key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    let close = close.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| close(window, cx));
                    })
                    .detach();
                    Box::pin(async { Ok(()) })
                })),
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
    })
}
