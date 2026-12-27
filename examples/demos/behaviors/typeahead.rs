// Adapted from UI SDK's fruit list example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, KeyDownEvent, Render, Subscription, Window, div, prelude::*,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusKey, RovingFocusOptions, create_roving_focus},
    kernel::{Parts, commit},
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const FRUITS: &[&str] = &[
    "Apple", "Banana", "Cherry", "Peach", "Pear", "Plum", "Quince",
];

struct FruitList {
    roving: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    search: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
}

impl FruitList {
    fn keydown(
        &mut self,
        event: &KeyDownEvent,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() {
            return;
        }
        if self
            .roving
            .keydown(event, focus, false, window, cx)
            .is_some()
        {
            cx.notify();
            return;
        }
        if !is_typeahead_key(event) {
            return;
        }
        let key = &event.keystroke;
        let glyph = key.key_char.as_deref().unwrap_or(&key.key);
        let now = (self.elapsed)();
        let ch = if glyph == "space" {
            ' '
        } else {
            glyph.chars().next().unwrap()
        };
        if ch == ' ' && self.search.active(now) {
            window.prevent_default();
        }
        let items = self.roving.items();
        let current = items.iter().position(|item| item.el.focus() == focus);
        let names: Vec<_> = items.iter().map(|item| &item.key).collect();
        if let Some(index) = self.search.search(&names, current, ch, now) {
            self.roving
                .focus(Some(items[index].key.clone()), window, cx);
            cx.notify();
        }
    }
}

impl Render for FruitList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.roving.check();
        let colors = styles::colors();
        div()
            .id("fruit-list")
            .role(gpui::Role::ListBox)
            .aria_label("Fruit")
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .children(self.roving.items().into_iter().map(|item| {
                let stop = self.roving.tab_index(&item) == 0;
                let focus = item.el.focus().clone().tab_stop(stop);
                div()
                    .id(item.key.clone())
                    .track_focus(&focus)
                    .tab_stop(stop)
                    .role(gpui::Role::ListBoxOption)
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .rounded_sm()
                    .aria_label(item.key.clone())
                    .focus(|row| row.bg(colors.tint).border_color(colors.ink))
                    .px_2()
                    .py_1()
                    .child(item.key)
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        this.keydown(event, &focus, window, cx);
                    }))
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let stop = Rc::new(RefCell::new(None));
        let current = stop.clone();
        let roving = create_roving_focus(RovingFocusOptions::new(
            "item",
            RovingFocusKey {
                get: Rc::new(move || current.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        ));
        let parts = Parts::default();
        let bindings = FRUITS
            .iter()
            .enumerate()
            .map(|(index, &fruit)| {
                let part = parts.ensure("item", &fruit.into(), cx);
                commit(&part, Rc::new(index));
                roving.bind(part, window, cx)
            })
            .collect();
        let executor = cx.background_executor().clone();
        let start = executor.now();
        FruitList {
            roving,
            _bindings: bindings,
            search: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
        }
    })
}
