use gpui::{ClickEvent, Context, KeyboardButton, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::focus::{RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions};
use std::{cell::RefCell, rc::Rc};

pub(super) fn options<P: 'static>(slot: &'static str) -> RovingFocusOptions<P> {
    let focused = Rc::new(RefCell::new(None));
    let read = focused.clone();
    RovingFocusOptions::new(
        slot,
        RovingFocusKey {
            get: Rc::new(move || read.borrow().clone()),
            set: Rc::new(move |key| {
                focused.replace(key);
            }),
        },
    )
}

pub(super) fn arrow_fallback(key: &gpui::Keystroke, from: &SharedString) -> Option<SharedString> {
    (matches!(key.key.as_str(), "left" | "right" | "up" | "down")
        && !key.modifiers.control
        && !key.modifiers.platform
        && !key.modifiers.alt)
        .then(|| from.clone())
}

// GPUI synthesizes both keyboard clicks on release. Like the SDK's button,
// activate on Enter down and keep the release click only for Space.
pub(super) fn button<V: 'static, P: 'static>(
    group: &RovingFocus<P>,
    item: &RovingFocusItem<P>,
    cx: &mut Context<V>,
    reveal: impl Fn(&V, &str) + 'static,
    press: impl Fn(&mut V, &mut Window, &mut Context<V>) + Clone + 'static,
) -> gpui::Stateful<gpui::Div> {
    let group = group.clone();
    let tab = group.tab_index(item) == 0;
    let handle = item.el.focus().clone();
    let key = item.key.clone();
    let enter = press.clone();
    div()
        .id(key.clone())
        .debug_selector(move || key.to_string())
        .role(gpui::Role::Button)
        .track_focus(&handle.clone().tab_stop(tab))
        .tab_stop(tab)
        .on_key_down(
            cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                if let Some(moved) = group.keydown(event, &handle, false, window, cx) {
                    reveal(this, &moved.key);
                    cx.stop_propagation();
                    cx.notify();
                } else if event.keystroke.key == "enter"
                    && !event.keystroke.modifiers.modified()
                    && !window.default_prevented()
                {
                    if !event.is_held {
                        enter(this, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }),
        )
        .on_click(cx.listener(move |this, event, window, cx| {
            if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                press(this, window, cx);
            }
        }))
}
