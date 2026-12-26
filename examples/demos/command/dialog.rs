use crate::shared::{
    dialog::{backdrop, button, panel},
    styles,
};
use gpui::{App, Entity, FocusHandle, Focusable, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    dialog::*,
    platform::{ShortcutPlatform, is_apple},
    popups::PopupFocusTarget,
};
use std::rc::Rc;

struct Search {
    dialog: Rc<Dialog>,
    trigger: FocusHandle,
    content: FocusHandle,
    command: Entity<Command>,
}

#[cfg(test)]
#[gpui::test]
fn global_search_shortcut_opens_the_palette_from_the_stage(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("command/dialog", cx);
    let shortcut = view.update(|_, cx| if is_apple(cx) { "cmd-k" } else { "ctrl-k" });
    crate::tests::press(shortcut, view);
    assert!(!crate::tests::nodes("ListBox", view).is_empty());
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let search = window.use_state(cx, |window, cx| {
        let dialog = Rc::new(Dialog::new(DialogOptions::default(), window, cx));
        let api = dialog.api().clone();
        let command = palette(window, cx, move |window, cx| {
            api.close(Default::default(), None, window, cx);
        });
        Search {
            dialog,
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            command,
        }
    });
    let search = search.read(cx);
    let dialog = search.dialog.clone();
    let trigger_focus = search.trigger.clone();
    let content_focus = search.content.clone();
    let command = search.command.clone();
    let input_focus = command.focus_handle(cx);
    let trigger = DialogTrigger::bind(
        &dialog,
        "search".into(),
        trigger_focus,
        DialogTriggerProps {
            shortcut: Some("mod+k".into()),
            label: Some("Search".into()),
            ..Default::default()
        },
        window,
        cx,
        |_| {
            let hint = DialogShortcut::bind(Default::default(), |state| {
                div().text_xs().ml_2().child(state.text)
            });
            button("Search", false).child(hint)
        },
    );
    let content = DialogContent::bind(
        &dialog,
        content_focus,
        DialogContentProps {
            label: Some("Command palette".into()),
            initial_focus: PopupFocusTarget::Handle(input_focus),
            ..Default::default()
        },
        window,
        cx,
        |_, _, _| panel().p_0().child(command),
    );
    div()
        .child(trigger)
        .children(DialogBackdrop::bind(&dialog, |_| backdrop()))
        .children(content)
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
