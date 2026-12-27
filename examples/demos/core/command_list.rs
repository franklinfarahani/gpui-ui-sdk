// Adapted from UI SDK's command-list example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, KeyDownEvent, Render, Window, div, prelude::*, px, svg};
use gpui_ui_sdk::{
    kernel::Attrs,
    text::{Typeahead, create_typeahead, is_typeahead_key, label_of},
};
use std::time::Duration;

struct Command {
    key: &'static str,
    text: &'static str,
    shortcut: Option<&'static str>,
    accessible_name: Option<&'static str>,
}

impl Command {
    fn name(&self) -> String {
        // Only the real label text participates in search.
        label_of(
            self.text,
            &Attrs {
                label: self.accessible_name.map(Into::into),
                ..Attrs::default()
            },
        )
    }
}
const COMMANDS: &[Command] = &[
    Command {
        key: "copy",
        text: "Copy",
        shortcut: Some("⌘C"),
        accessible_name: None,
    },
    Command {
        key: "cut",
        text: "Cut",
        shortcut: Some("⌘X"),
        accessible_name: None,
    },
    Command {
        key: "paste",
        text: "Paste",
        shortcut: Some("⌘V"),
        accessible_name: None,
    },
    Command {
        key: "delete",
        text: "",
        shortcut: None,
        accessible_name: Some("Delete"),
    },
];
struct EditList {
    focus: FocusHandle,
    current: usize,
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
}

impl EditList {
    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() || !is_typeahead_key(event) {
            return;
        }
        let glyph = event
            .keystroke
            .key_char
            .as_deref()
            .unwrap_or(&event.keystroke.key);
        let character = if glyph == "space" {
            ' '
        } else if let Some(character) = glyph.chars().next() {
            character
        } else {
            return;
        };
        let labels: Vec<_> = COMMANDS.iter().map(Command::name).collect();
        if let Some(next) =
            self.search
                .search(&labels, Some(self.current), character, (self.elapsed)())
        {
            window.prevent_default();
            self.current = next;
            cx.notify();
        }
    }
}

impl Render for EditList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let focus = self.focus.clone();
        div()
            .id("command-list")
            .debug_selector(|| "command-list".into())
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(gpui::Role::ListBox)
            .aria_label("Edit")
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .on_click(move |_, window, cx| focus.focus(window, cx))
            .on_key_down(cx.listener(Self::keydown))
            .children(COMMANDS.iter().enumerate().map(|(index, command)| {
                let selected = self.current == index;
                div()
                    .id(command.key)
                    .role(gpui::Role::ListBoxOption)
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .rounded_sm()
                    .aria_label(command.name())
                    .aria_selected(selected)
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .when(selected, |row| {
                        row.aria_active_descendant()
                            .bg(colors.tint)
                            .border_color(colors.ink)
                    })
                    .when(!command.text.is_empty(), |row| row.child(command.text))
                    .when_some(command.shortcut, |row, shortcut| {
                        row.child(div().text_xs().text_color(colors.muted).child(shortcut))
                    })
                    .when(command.key == "delete", |row| {
                        row.child(
                            svg()
                                .data(br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 10v6m4-6v6"/></svg>"#)
                                .size(px(16.))
                                .text_color(colors.ink),
                        )
                    })
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        EditList {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            search: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
        }
    })
}
