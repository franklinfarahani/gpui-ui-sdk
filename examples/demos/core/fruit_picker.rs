// Adapted from UI SDK's fruit picker example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, KeyDownEvent, Render, Window, div, prelude::*};
use gpui_ui_sdk::text::{Typeahead, create_typeahead, is_typeahead_key};
use std::time::Duration;

const FRUITS: &[&str] = &[
    "Apple", "Banana", "Cherry", "Peach", "Pear", "Plum", "Quince",
];

struct FruitPicker {
    current: usize,
    focus: FocusHandle,
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
}

impl FruitPicker {
    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let next = match key.key.as_str() {
            "down" => Some((self.current + 1).min(FRUITS.len() - 1)),
            "up" => Some(self.current.saturating_sub(1)),
            _ if is_typeahead_key(event) => {
                let glyph = key.key_char.as_deref().unwrap_or(&key.key);
                let ch = if glyph == "space" {
                    ' '
                } else {
                    glyph.chars().next().unwrap()
                };
                self.search
                    .search(FRUITS, Some(self.current), ch, (self.elapsed)())
            }
            _ => None,
        };
        if let Some(index) = next {
            window.prevent_default();
            self.current = index;
            cx.notify();
        }
    }
}

impl Render for FruitPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div()
            .id("fruit-picker")
            .debug_selector(|| "fruit-picker".into())
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(gpui::Role::ListBox)
            .aria_label("Fruit")
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .on_key_down(cx.listener(Self::keydown))
            .children(FRUITS.iter().enumerate().map(|(index, &name)| {
                let current = index == self.current;
                div()
                    .id(name)
                    .role(gpui::Role::ListBoxOption)
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .rounded_sm()
                    .aria_label(name)
                    .aria_selected(current)
                    .when(current, |row| {
                        row.aria_active_descendant()
                            .bg(colors.tint)
                            .border_color(colors.ink)
                    })
                    .px_2()
                    .py_1()
                    .child(name)
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        FruitPicker {
            current: 0,
            focus: cx.focus_handle().tab_stop(true),
            search: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
        }
    })
}
