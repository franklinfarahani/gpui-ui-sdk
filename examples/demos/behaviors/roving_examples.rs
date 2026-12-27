use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    focus::{
        Orientation, RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions,
        create_roving_focus,
    },
    input::{Input, Textarea},
    kernel::{Parts, commit},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Basic,
    Disabled,
    Ring,
    Items,
    Remember,
    Move,
    Labels,
    Reactions,
}

const BASIC: &[&str] = &["Bold", "Italic", "Underline", "Strike"];
const DISABLED: &[&str] = &["Undo", "Redo", "Cut", "Copy", "Paste"];
const RING: &[&str] = &["Reply", "Forward", "Archive", "Snooze", "Delete", "Label"];
const DIGITS: &[&str] = &["1", "2", "3", "4", "5", "6", "7", "8", "9"];
const LABELS: &[&str] = &[
    "Bug",
    "Feature",
    "Design",
    "Docs",
    "Accessibility",
    "Performance",
    "Question",
    "Help Wanted",
    "Good First Issue",
    "Blocked",
];
const REACTIONS: &[&str] = &["Thumbs Up", "Heart", "Laugh", "Party", "Eyes", "Rocket"];

#[derive(Clone)]
struct Tool {
    index: usize,
    disabled: bool,
}

struct RovingDemo {
    example: Example,
    group: RovingFocus<Tool>,
    parts: Parts,
    bound: HashMap<SharedString, Subscription>,
    chosen: Rc<RefCell<SharedString>>,
    marks: Vec<SharedString>,
    tags: Vec<SharedString>,
    draft: SharedString,
}

impl RovingDemo {
    fn labels(&self) -> Vec<SharedString> {
        let names = match self.example {
            Example::Basic => BASIC,
            Example::Disabled => DISABLED,
            Example::Ring => RING,
            Example::Items => return self.tags.clone(),
            Example::Remember => &BASIC[..3],
            Example::Move => DIGITS,
            Example::Labels => LABELS,
            Example::Reactions => REACTIONS,
        };
        names.iter().map(|name| SharedString::from(*name)).collect()
    }

    fn click(&mut self, name: &SharedString, cx: &mut Context<Self>) {
        match self.example {
            Example::Basic | Example::Disabled | Example::Ring | Example::Remember => return,
            Example::Items => {
                self.tags.retain(|item| item != name);
                log(format!("{} tags", self.tags.len()));
            }
            Example::Move => {
                let mut entered = self.chosen.borrow_mut();
                *entered = format!("{entered}{name}").into();
            }
            _ => {
                if let Some(index) = self.marks.iter().position(|item| item == name) {
                    self.marks.remove(index);
                } else {
                    self.marks.push(name.clone());
                }
            }
        }
        cx.notify();
    }
}

impl Render for RovingDemo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let list = self.labels();
        self.bound.retain(|label, _| list.contains(label));
        let palette = styles::colors();
        let mut tools = div()
            .id("roving-tools")
            .role(
                if matches!(
                    kind,
                    Example::Basic | Example::Disabled | Example::Remember | Example::Ring
                ) {
                    gpui::Role::Toolbar
                } else {
                    gpui::Role::Group
                },
            )
            .aria_label(match kind {
                Example::Disabled => "Edit",
                Example::Ring => "Message",
                Example::Items => "Tags",
                Example::Move => "Keypad",
                Example::Labels => "Issue labels",
                Example::Reactions => "Reactions",
                Example::Remember => "Format",
                Example::Basic => "Formatting",
            })
            .flex()
            .gap_1()
            .when(kind == Example::Disabled, |d| {
                d.flex_col().aria_orientation(gpui::Orientation::Vertical)
            })
            .when(kind == Example::Move, |d| d.flex_wrap().w(px(100.)))
            .when(kind == Example::Ring, |d| {
                d.relative()
                    .size(px(240.))
                    .border_1()
                    .border_color(palette.line)
                    .rounded_full()
            })
            .when(
                !matches!(kind, Example::Disabled | Example::Move | Example::Ring),
                |d| d.flex_wrap(),
            );

        let rows = list
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let part = self.parts.ensure("item", name, cx);
                let disabled = kind == Example::Disabled && index < 2;
                let props = Rc::new(Tool { index, disabled });
                commit(&part, props.clone());
                self.bound
                    .entry(name.clone())
                    .or_insert_with(|| self.group.bind(part.clone(), window, cx));
                (name.clone(), part, props)
            })
            .collect::<Vec<_>>();
        self.group.check();

        for (name, part, props) in rows {
            let tab = self.group.tab_index(&RovingFocusItem {
                key: name.clone(),
                props: props.clone(),
                el: part.clone(),
            }) == 0;
            let stop = part.focus().clone();
            let keyboard = stop.clone();
            let press = name.clone();
            let selected = self.marks.contains(&name);
            let offset = props.index as f32 / list.len().max(1) as f32 * std::f32::consts::TAU;
            let disabled = props.disabled;
            tools = tools.child(
                div()
                    .id(name.clone())
                    .track_focus(&stop.tab_stop(tab))
                    .tab_stop(tab)
                    .role(gpui::Role::Button)
                    .aria_label(name.clone())
                    .when(
                        !matches!(
                            kind,
                            Example::Basic | Example::Disabled | Example::Ring | Example::Remember
                        ),
                        |item| item.aria_toggled(gpui::Toggled::from(selected)),
                    )
                    .focus_visible(move |style| style.bg(palette.tint).border_color(palette.ink))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.line)
                    .when(kind == Example::Move, |item| item.w(px(28.)))
                    .when(kind == Example::Ring, |item| {
                        item.absolute()
                            .w(px(76.))
                            .h(px(32.))
                            .text_center()
                            .bg(palette.surface_1)
                            .left(px(81. + offset.sin() * 99.))
                            .top(px(103. - offset.cos() * 99.))
                    })
                    .when(disabled, |item| {
                        item.opacity(0.52)
                            .a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    })
                    .when(selected, |item| item.bg(palette.surface_2))
                    .child(name)
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if this
                            .group
                            .keydown(event, &keyboard, false, window, cx)
                            .is_some()
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !disabled {
                            this.click(&press, cx);
                        }
                    })),
            );
        }

        let view = cx.weak_entity();
        styles::stack()
            .when(kind == Example::Items, |host| {
                host.child(
                    Input::new()
                        .aria_label("New tag")
                        .placeholder("Type a tag and press Enter")
                        .value(self.draft.clone())
                        .on_value_change(move |text, _, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.draft = text.clone();
                                cx.notify();
                            });
                        }),
                )
                .capture_key_down(cx.listener(
                    |this, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" && !this.draft.trim().is_empty() {
                            let next = SharedString::from(this.draft.trim().to_owned());
                            if !this.tags.contains(&next) {
                                this.tags.push(next);
                                log(format!("{} tags", this.tags.len()));
                            }
                            this.draft = SharedString::default();
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    },
                ))
            })
            .when(kind == Example::Labels, |host| {
                host.child("Checkout button overlaps the footer")
            })
            .child(tools)
            .when(kind == Example::Remember, |host| {
                host.child(
                    div()
                        .capture_key_down(cx.listener(
                            |this, event: &gpui::KeyDownEvent, window, cx| {
                                let key = &event.keystroke;
                                if !key.modifiers.control && !key.modifiers.platform {
                                    return;
                                }
                                let label = match key.key.to_ascii_lowercase().as_str() {
                                    "b" => "Bold",
                                    "i" => "Italic",
                                    "u" => "Underline",
                                    _ => return,
                                };
                                this.group.remember(label.into());
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            },
                        ))
                        .child(
                            Textarea::new()
                                .aria_label("Notes")
                                .default_value("Press Control or Command with U, then Shift+Tab.")
                                .h_16(),
                        ),
                )
            })
            .when(kind == Example::Move, |host| {
                let current = self.chosen.borrow().clone();
                let label = format!("Entry: {current}");
                host.child(
                    div()
                        .id("roving-choice")
                        .role(gpui::Role::Status)
                        .aria_label(label.clone())
                        .child(label),
                )
            })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let stop = Rc::new(RefCell::new(None::<SharedString>));
        let chosen = Rc::new(RefCell::new(SharedString::default()));
        let read = stop.clone();
        let mut options = RovingFocusOptions::<Tool>::new(
            "item",
            RovingFocusKey {
                get: Rc::new(move || read.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        );
        let vertical = example == Example::Disabled;
        options.orientation = Some(Rc::new(move || {
            if vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            }
        }));
        options.r#loop = Some(Rc::new(move || {
            matches!(example, Example::Ring | Example::Disabled)
        }));
        options.disabled = Some(Rc::new(|item| item.props.disabled));
        if example == Example::Move {
            options.r#move = Some(Rc::new(|event, ctx| {
                let i = ctx.from.props.index;
                let index = match event.keystroke.key.as_str() {
                    "up" if i >= 3 => i - 3,
                    "down" if i < 6 => i + 3,
                    "left" if i % 3 != 0 => i - 1,
                    "right" if i % 3 != 2 => i + 1,
                    _ => return None,
                };
                ctx.items.get(index).map(|item| item.key.clone())
            }));
        }
        RovingDemo {
            example,
            group: create_roving_focus(options),
            parts: Parts::default(),
            bound: HashMap::new(),
            chosen,
            marks: Vec::new(),
            tags: ["design".into(), "docs".into()].into(),
            draft: SharedString::default(),
        }
    })
}
