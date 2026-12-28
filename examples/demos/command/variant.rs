use super::icons::icon;
use crate::shared::styles;
use gpui::{App, Div, Entity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    platform::{ShortcutPlatform, is_apple},
};
use std::rc::Rc;

pub(super) fn suggestions() -> Vec<CommandDataItem> {
    vec![
        command("calendar", "Calendar"),
        command("emoji", "Search Emoji"),
        CommandDataItem {
            disabled: true,
            ..command("calculator", "Calculator")
        },
    ]
}

pub(super) fn command(value: &str, label: &'static str) -> CommandDataItem {
    CommandDataItem {
        label: label.into(),
        ..CommandDataItem::new(value)
    }
}

pub(super) fn settings(shortcuts: bool) -> Vec<CommandDataItem> {
    [
        ("profile", "Profile", "mod+p"),
        ("billing", "Billing", "mod+b"),
        ("settings", "Settings", "mod+s"),
    ]
    .into_iter()
    .map(|(key, label, keys)| CommandDataItem {
        shortcut: shortcuts.then(|| keys.to_owned()),
        ..command(key, label)
    })
    .collect()
}

pub(super) fn group(label: &'static str, items: Vec<CommandDataItem>) -> CommandEntry {
    CommandEntry::Group(CommandDataGroup {
        label: label.into(),
        items,
        ..Default::default()
    })
}

pub(super) fn frame(command: Entity<Command>) -> Div {
    let colors = styles::colors();
    div()
        .w_full()
        .bg(colors.paper)
        .border_1()
        .border_color(colors.line)
        .rounded_lg()
        .child(command)
}

pub(super) fn search(prompt: &'static str) -> CommandInput {
    let colors = styles::colors();
    CommandInput::new(move |_, editor| {
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.line)
            .child(icon("search"))
            .child(div().flex_1().min_w_0().child(editor))
    })
    .placeholder(move |_| prompt.into())
}

pub(super) fn input(prompt: &'static str) -> CommandInput {
    let colors = styles::colors();
    CommandInput::new(move |_, editor| {
        div()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(colors.line)
            .child(editor)
    })
    .placeholder(move |_| prompt.into())
}

pub(super) fn page_item(value: &'static str, label: &'static str) -> CommandItem {
    CommandItem(CommandItemProps {
        value: value.into(),
        label: label.into(),
        ..Default::default()
    })
}

pub(super) fn theme_pages() -> Vec<CommandPage> {
    let mut choose = page_item("theme", "Change theme…");
    choose.0.page = Some("theme".into());
    vec![
        CommandPage(Default::default(), vec![choose]),
        CommandPage(
            CommandPageProps {
                value: Some("theme".into()),
            },
            vec![
                page_item("light", "Light"),
                page_item("dark", "Dark"),
                page_item("system", "System"),
            ],
        ),
    ]
}

pub(super) fn rows(command: Command, cx: &App) -> Command {
    render_rows(command, cx, true)
}

pub(super) fn plain_rows(command: Command, cx: &App) -> Command {
    render_rows(command, cx, false)
}

fn render_rows(command: Command, cx: &App, icons: bool) -> Command {
    let colors = styles::colors();
    let platform = if is_apple(cx) {
        ShortcutPlatform::Apple
    } else {
        ShortcutPlatform::Other
    };
    command
        .list(CommandList::new(|_| div().p_1().max_h(px(312.))))
        .separator(move || {
            div()
                .debug_selector(|| "command-separator".into())
                .my_1()
                .h(px(1.))
                .bg(colors.line)
        })
        .item(move |props, state| {
            let shortcut =
                CommandShortcut::state(&CommandShortcutProps::default(), props, platform);
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(32.))
                .rounded_sm()
                .when(state.highlighted, |row| {
                    row.bg(colors.option_fill).text_color(colors.ink)
                })
                .when(state.disabled, |row| row.opacity(0.45))
                .when(icons, |row| {
                    row.child(CommandItemIcon::default().bind(|_| icon(&props.value)))
                })
                .child(div().flex_1().child(props.label.clone()))
                .when(!shortcut.text.is_empty(), |row| {
                    row.child(
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child(shortcut.text),
                    )
                })
        })
}

pub(super) fn matched(
    label: &gpui::SharedString,
    query: &str,
    style: gpui::HighlightStyle,
) -> gpui::StyledText {
    let text = CommandItemText::state(label, query, gpui_ui_sdk::text::MatchMode::Fuzzy);
    let mut offset = 0;
    let ranges = text.segments.into_iter().filter_map(|(segment, matched)| {
        let start = offset;
        offset += segment.len();
        matched.then_some((start..offset, style))
    });
    gpui::StyledText::new(label.clone()).with_highlights(ranges)
}

pub(super) fn empty() -> CommandEmpty {
    CommandEmpty::new(|state| {
        div().when(state.empty, |host| {
            host.p_4().child(
                div()
                    .id("message")
                    .role(gpui::Role::Label)
                    .aria_label("No results found.")
                    .child("No results found."),
            )
        })
    })
}

pub(super) fn popup(
    label: &'static str,
    prompt: &'static str,
    window: &mut Window,
    cx: &mut App,
    run: impl Fn(&str, &mut Window, &mut App) + 'static,
) -> Entity<Command> {
    let app = window.to_async(cx);
    let run = Rc::new(run);
    cx.new(|cx| {
        let mut items = suggestions();
        items.extend(settings(false));
        let command = Command::new(
            label,
            CommandOptions {
                items: vec![group("Suggestions", items)],
                on_action: Some(Rc::new(move |key, _| {
                    let key = key.to_owned();
                    let run = run.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| run(&key, window, cx));
                    })
                    .detach();
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(search(prompt))
        .empty(empty());
        rows(command, cx)
    })
}
