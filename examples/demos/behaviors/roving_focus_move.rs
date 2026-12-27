// Adapted from UI SDK's roving-focus-move example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, IntoElement, KeyDownEvent, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusMoveContext, create_roving_focus},
    kernel::{Parts, commit},
};
use std::rc::Rc;

const DIGITS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
const COLUMNS: u16 = 3;

fn destination(event: &KeyDownEvent, context: RovingFocusMoveContext<()>) -> Option<SharedString> {
    let key = &event.keystroke;
    if key.modifiers.control || key.modifiers.platform {
        return None;
    }
    let step = match key.key.as_str() {
        "down" => COLUMNS as isize,
        "up" => -(COLUMNS as isize),
        "left" if context.rtl => 1,
        "left" => -1,
        "right" if context.rtl => -1,
        "right" => 1,
        _ => return None,
    };
    let index = context
        .items
        .iter()
        .position(|item| item.key == context.from.key)?;
    context
        .items
        .get(index.checked_add_signed(step)?)
        .map(|item| item.key.clone())
}

struct Keypad {
    group: RovingFocus<()>,
    _bindings: Vec<Subscription>,
}

impl Render for Keypad {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        div()
            .id("keypad")
            .role(Role::Group)
            .aria_label("Keypad")
            .grid()
            .grid_cols(COLUMNS)
            .w(px(122.))
            .gap_1()
            .children(self.group.items().into_iter().map(|item| {
                let digit = item.key.clone();
                spatial_examples::button(&self.group, &item, cx, |_, _| {}, |_, _, cx| cx.notify())
                    .aria_label(digit.clone())
                    .size(px(38.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_1)
                    .hover(move |style| style.bg(colors.tint))
                    .focus_visible(move |style| style.border_color(colors.ink))
                    .child(digit)
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let mut options = spatial_examples::options("digit");
        options.r#move = Some(Rc::new(destination));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let bindings = DIGITS
            .into_iter()
            .map(|digit| {
                let part = parts.ensure("digit", &digit.into(), cx);
                commit(&part, Rc::new(()));
                group.bind(part, window, cx)
            })
            .collect();
        Keypad {
            group,
            _bindings: bindings,
        }
    })
}
