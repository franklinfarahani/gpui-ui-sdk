use crate::shared::styles;
use crate::shared::styles::{check_icon, trigger_icon};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    command::*,
    field::{Field, FieldLabel},
    lists::{ListFilter, ListItem, SearchFilter},
    select::*,
};
use std::rc::Rc;

const MODES: [(&str, &str); 4] = [
    ("fuzzy", "Fuzzy"),
    ("contains", "Contains"),
    ("startsWith", "Starts with"),
    ("words", "Words"),
];

fn words(item: &ListItem, query: &str) -> bool {
    let label = item.label.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| label.split_whitespace().any(|part| part.starts_with(word)))
}

fn options(filter: SearchFilter) -> CommandOptions {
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
    CommandOptions {
        items,
        filter: Some(filter),
        ..Default::default()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();

    let command = window.use_state(cx, |window, cx| {
        Command::new(
            "Try “nf”, “zo in” or “smiley”",
            options(SearchFilter::Fuzzy),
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
                                let filter = match mode.as_deref() {
                                    Some("words") => ListFilter::Custom(Rc::new(words)).into(),
                                    Some("startsWith") => ListFilter::StartsWith.into(),
                                    Some("contains") => ListFilter::Contains.into(),
                                    _ => SearchFilter::Fuzzy,
                                };
                                command.update(cx, |command, cx| {
                                    command.set_options(options(filter), cx)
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
