use crate::shared::styles;
use crate::shared::styles::{check_icon, trigger_icon};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    field::{Field, FieldLabel},
    select::*,
    text::MatchMode,
};

const MODES: [(&str, &str); 4] = [
    ("fuzzy", "Fuzzy"),
    ("contains", "Contains"),
    ("startsWith", "Starts with"),
    ("words", "Words"),
];

fn words(_: &str, label: &str, _: &[String], query: &str) -> f64 {
    let label = label.to_lowercase();
    let matches = query
        .to_lowercase()
        .split_whitespace()
        .all(|word| label.split_whitespace().any(|part| part.starts_with(word)));
    f64::from(matches)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();

    let command = window.use_state(cx, |window, cx| {
        let items = [
            ("Home", &[][..]),
            ("Inbox", &["mail", "messages"]),
            ("Documents", &[]),
            ("Downloads", &[]),
            ("New file", &[]),
            ("New folder", &[]),
            ("Copy", &[]),
            ("Paste", &[]),
            ("Delete", &["remove", "trash"]),
            ("Zoom in", &[]),
            ("Zoom out", &[]),
            ("Search emoji", &["smiley", "face"]),
            ("Keyboard shortcuts", &["hotkeys"]),
            ("Settings", &["preferences"]),
        ]
        .into_iter()
        .map(|(label, keywords)| {
            CommandEntry::Item(CommandDataItem {
                value: label.into(),
                label: label.into(),
                keywords: keywords.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            })
        })
        .collect();
        Command::new(
            "Try “nf”, “zo in” or “smiley”",
            CommandOptions {
                items,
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
    styles::stack()
        .child(
            Field::new()
                .map(styles::field)
                .child(FieldLabel::new().map(styles::field_label).child("Filter"))
                .child(
                    Select::new()
                        .default_value("fuzzy")
                        .on_value_change({
                            let command = command.clone();
                            move |mode, _, _, cx| {
                                command.update(cx, |command, cx| match mode.as_deref() {
                                    Some("words") => command.set_custom_filter(words, cx),
                                    Some("startsWith") => {
                                        command.set_filter(MatchMode::StartsWith, cx)
                                    }
                                    Some("contains") => command.set_filter(MatchMode::Contains, cx),
                                    _ => command.set_filter(MatchMode::Fuzzy, cx),
                                })
                            }
                        })
                        .child(
                            SelectTrigger::new()
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .children(MODES.map(|(key, label)| {
                                    SelectItem::new(key).map(styles::item).child(label).child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                                })),
                        ),
                ),
        )
        .child(
            div()
                .w(px(360.))
                .max_w_full()
                .bg(colors.paper)
                .border_1()
                .border_color(colors.line)
                .rounded_lg()
                .child(command),
        )
}
