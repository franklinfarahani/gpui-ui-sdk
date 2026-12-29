// Adapted from UI SDK's roving-focus-items example (Apache-2.0).
use super::spatial_examples;
use crate::shared::{log, styles};
use gpui::{
    App, Context, IntoElement, KeyDownEvent, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{Orientation, RovingFocus, create_roving_focus},
    input::{Input, InputChangeOptions, InputController, create_input_controller},
    kernel::{InputEvent, Parts, commit},
};
use std::{cell::RefCell, rc::Rc};

struct TagList {
    input: InputController,
    tags: Rc<RefCell<Vec<SharedString>>>,
    group: RovingFocus<()>,
    parts: Parts,
    bindings: Vec<Subscription>,
}

impl TagList {
    fn add(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "enter" {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        let value = self.input.get_value();
        let tag = value.trim();
        if tag.is_empty() {
            return;
        }
        let tag = SharedString::from(tag.to_owned());
        if !self.tags.borrow().contains(&tag) {
            self.tags.borrow_mut().push(tag.clone());
        }
        self.input.clear(
            InputChangeOptions {
                event: Some(InputEvent::Key(event.clone())),
                ..Default::default()
            },
            window,
            cx,
        );
        self.group.focus(Some(tag), window, cx);
        cx.notify();
    }
}

impl Render for TagList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        for tag in &self.tags.borrow()[self.bindings.len()..] {
            let part = self.parts.ensure("tag", tag, cx);
            commit(&part, Rc::new(()));
            self.bindings.push(self.group.bind(part, window, cx));
        }
        let list = div()
            .id("tags")
            .role(Role::Group)
            .aria_label("Tags")
            .flex()
            .flex_wrap()
            .items_start()
            .content_start()
            .gap_1()
            .min_h(px(112.))
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .children(self.group.items().into_iter().map(|item| {
                spatial_examples::button(&self.group, &item, cx, |_, _| {}, |_, _, cx| cx.notify())
                    .aria_label(item.key.clone())
                    .h(px(28.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .bg(colors.surface_1)
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .focus_visible(move |s| s.border_color(colors.ink))
                    .hover(move |s| s.bg(colors.tint))
                    .child(item.key)
            }));
        styles::stack()
            .gap_3()
            .child(
                div().capture_key_down(cx.listener(Self::add)).child(
                    Input::new()
                        .controller(&self.input)
                        .aria_label("New tag")
                        .placeholder("Type a tag and press Enter")
                        .w_full()
                        .h(px(32.))
                        .px(px(10.))
                        .bg(colors.surface_1)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md(),
                ),
            )
            .child(list)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let tags = Rc::new(RefCell::new(vec!["design".into(), "docs".into()]));
        let current = tags.clone();
        let mut options = spatial_examples::options("tag");
        options.orientation = Some(Rc::new(|| Orientation::Horizontal));
        options.on_items_change = Some(Rc::new(move || {
            let count = current.borrow().len();
            log(format!("{count} tags"));
        }));
        TagList {
            input: create_input_controller(),
            tags,
            group: create_roving_focus(options),
            parts: Parts::default(),
            bindings: Vec::new(),
        }
    })
}
