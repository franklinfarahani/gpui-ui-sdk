// Adapted from UI SDK's task and recipient focus recovery examples (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, Entity, Focusable, FontWeight, KeyDownEvent, Render, Role, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    focus::{
        FocusRecovery, LostFocus, Orientation, RovingFocus, create_focus_recovery,
        create_roving_focus,
    },
    input::{Input, Textarea},
    kernel::{Parts, commit},
    platform::{AnnounceOptions, announce, prepare_announcements},
    text::TextInput,
};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Tasks,
    Recipients,
}

struct RecoveryExample {
    names: Vec<SharedString>,
    input: Option<Entity<TextInput>>,
    group: RovingFocus<usize>,
    recovery: FocusRecovery<usize>,
    parts: Parts,
    bindings: HashMap<SharedString, Subscription>,
}

impl RecoveryExample {
    fn remove(&mut self, name: &SharedString, window: &Window, cx: &mut Context<Self>) {
        let Some(part) = self.parts.get("item", name) else {
            return;
        };
        self.names.retain(|other| other != name);
        self.bindings.remove(name);
        self.recovery.unbind(part.focus(), window, cx);
        if self.input.is_some() {
            announce(
                format!("{name} removed."),
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        cx.notify();
    }

    fn edit(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = &self.input else { return };
        let field = input.read(cx);
        if field.is_composing() {
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                let name = field.value().trim().to_owned();
                input.update(cx, |input, cx| input.set_value("", cx));
                let normalized = name.to_lowercase();
                if !name.is_empty()
                    && !self
                        .names
                        .iter()
                        .any(|old| old.to_lowercase() == normalized)
                {
                    self.names.push(name.into());
                    cx.notify();
                }
            }
            "backspace" if field.value().is_empty() && !self.names.is_empty() => {
                self.group.focus(self.names.last().cloned(), window, cx);
                cx.notify();
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let people = self.input.is_some();
        let mut list = div()
            .id("items")
            .role(Role::List)
            .aria_label(if people { "Recipients" } else { "Tasks" })
            .flex()
            .gap_1()
            .text_sm()
            .when(people, |list| list.flex_wrap().items_center())
            .when(!people, |list| list.w_full().flex_col().min_h(px(160.)));
        self.parts.begin_frame();
        for (index, name) in self.names.iter().enumerate() {
            let part = self.parts.join("item", name, cx.entity_id(), cx);
            commit(&part, Rc::new(index));
            self.bindings
                .entry(name.clone())
                .or_insert_with(|| self.group.bind(part.clone(), window, cx));
            self.recovery
                .bind(name.to_string(), index, part.focus().clone(), window, cx);
        }
        self.group.check();
        for item in self.group.items() {
            let handle = item.el.focus().clone();
            let keyboard = handle.clone();
            let tab = self.group.tab_index(&item) == 0;
            let name = item.key;
            let key = name.clone();
            let action = if people {
                format!("Remove {name}")
            } else {
                format!("Done {name}")
            };
            let label = if people {
                action.clone()
            } else {
                "Done".to_owned()
            };
            let button = div()
                .id("remove")
                .debug_selector(move || action.clone())
                .role(Role::Button)
                .aria_label(label)
                .flex()
                .items_center()
                .justify_center()
                .flex_none()
                .rounded_md()
                .hover(move |s| s.bg(colors.surface_2))
                .when(people, |b| b.size(px(18.)).child(styles::x_icon()))
                .when(!people, |b| b.px_2().py_1().child("Done"))
                .on_click(cx.listener({
                    let name = name.clone();
                    move |this, _, window, cx| {
                        handle.focus(window, cx);
                        this.remove(&name, window, cx);
                    }
                }));
            list = list.child(
                div()
                    .id(name.clone())
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .track_focus(&keyboard.clone().tab_stop(tab))
                    .tab_stop(tab)
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(colors.line)
                    .when(people, |row| {
                        row.max_w_full()
                            .h(px(24.))
                            .pl(px(10.))
                            .pr(px(3.))
                            .gap(px(2.))
                            .rounded_full()
                            .bg(colors.tint)
                    })
                    .when(!people, |row| {
                        row.pl_3()
                            .pr_1()
                            .py_1()
                            .justify_between()
                            .rounded_md()
                            .bg(colors.surface_1)
                    })
                    .focus_visible(styles::search_focus)
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        let press = event.keystroke.key.as_str();
                        if press == "delete" || people && press == "backspace" {
                            window.prevent_default();
                            this.remove(&key, window, cx);
                        } else if this
                            .group
                            .keydown(event, &keyboard, false, window, cx)
                            .is_some()
                        {
                            cx.notify();
                        } else {
                            return;
                        }
                        cx.stop_propagation();
                    }))
                    .child(div().min_w_0().truncate().child(name))
                    .child(button),
            );
        }
        list.when(!people && self.names.is_empty(), |list| {
            list.child(
                styles::hint()
                    .id("done")
                    .debug_selector(|| "All done.".into())
                    .child("All done."),
            )
        })
    }
}

impl Render for RecoveryExample {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self.list(window, cx);
        let Some(input) = &self.input else {
            return list.into_any_element();
        };
        let colors = styles::colors();
        let focus = input.read(cx).focus_handle(cx);
        styles::stack()
            .id("draft")
            .role(Role::Group)
            .aria_label("New message")
            .p_4()
            .gap_4()
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .child(prepare_announcements(window, cx))
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("New message"),
            )
            .child(
                styles::stack()
                    .gap_2()
                    .child(
                        div()
                            .id("to")
                            .child("To")
                            .on_click(move |_, window, cx| focus.focus(window, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1()
                            .p(px(5.))
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .child(list)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(96.))
                                    .px_1()
                                    .h(px(24.))
                                    .capture_key_down(cx.listener(Self::edit))
                                    .child(input.clone()),
                            ),
                    ),
            )
            .child(
                Field::new()
                    .id("subject")
                    .map(styles::field)
                    .child(FieldLabel::new().map(styles::field_label).child("Subject"))
                    .child(
                        Input::new()
                            .default_value("Picnic on Saturday")
                            .w_full()
                            .p_2()
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md(),
                    ),
            )
            .child(
                Field::new()
                    .id("message")
                    .map(styles::field)
                    .child(FieldLabel::new().map(styles::field_label).child("Message"))
                    .child(
                        Textarea::new()
                            .default_value(
                                "The picnic is on. Bring a blanket and something to share.",
                            )
                            .w_full()
                            .h(px(72.))
                            .p_2()
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md(),
                    ),
            )
            .into_any_element()
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let mut options = spatial_examples::options("item");
        let input = (example == Example::Recipients).then(|| {
            options.orientation = Some(Rc::new(|| Orientation::Horizontal));
            cx.new(|cx| {
                let mut input = TextInput::new("To", window, cx);
                input.set_placeholder("Add a name", cx);
                input
            })
        });
        let group = create_roving_focus(options);
        let remaining = group.clone();
        let field = input.as_ref().map(|input| input.read(cx).focus_handle(cx));
        let recovery = create_focus_recovery(move |lost: &LostFocus<usize>, _, _| {
            let items = remaining.items();
            let target = if field.is_some() {
                items
                    .get(lost.props.saturating_sub(1))
                    .or_else(|| items.first())
            } else {
                items.get(lost.props).or_else(|| items.last())
            };
            target
                .map(|item| item.el.focus().clone())
                .or_else(|| field.clone())
        });
        let names: &[&str] = match example {
            Example::Tasks => &[
                "Write the intro",
                "Add examples",
                "Fix the links",
                "Ship it",
            ],
            Example::Recipients => &["Ana", "Ben", "Chloe", "Deepa", "Emil"],
        };
        RecoveryExample {
            names: names.iter().copied().map(Into::into).collect(),
            input,
            group,
            recovery,
            parts: Parts::default(),
            bindings: HashMap::new(),
        }
    })
}
