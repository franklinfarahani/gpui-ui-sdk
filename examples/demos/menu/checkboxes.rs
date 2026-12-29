use crate::shared::log;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::menu::{
    MenuCheckboxItem, MenuCheckboxItemProps, MenuEntry, MenuGroup, MenuOptions, MenuSeparator,
};
use std::rc::Rc;

fn entry(value: &'static str, label: &'static str, checked: bool) -> MenuEntry {
    MenuCheckboxItem::entry(MenuCheckboxItemProps {
        value: value.into(),
        label: label.into(),
        checked: None,
        default_checked: checked,
        disabled: false,
        close_on_select: false,
        on_checked_change: None,
    })
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        super::menu(
            "View",
            MenuOptions {
                on_checked_change: Some(Rc::new(|checked, details| {
                    let value = details.value;
                    log(format!("{value} {}", if checked { "on" } else { "off" }));
                })),
                items: vec![
                    MenuGroup::entry(
                        Some("Appearance".into()),
                        [
                            entry("status-bar", "Status bar", true),
                            entry("minimap", "Minimap", false),
                        ],
                    ),
                    MenuSeparator::entry(),
                    entry("line-numbers", "Line numbers", true),
                    entry("word-wrap", "Word wrap", false),
                ],
                ..Default::default()
            },
            window,
            cx,
        )
    })
}
