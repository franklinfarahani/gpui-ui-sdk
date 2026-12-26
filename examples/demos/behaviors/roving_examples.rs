use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    focus::{
        Orientation, RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions,
        create_roving_focus,
    },
    input::{Input, Textarea},
    kernel::{Parts, commit},
    platform::{ShortcutPlatform, is_apple, matches_shortcut},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Toolbar,
    Basic,
    Disabled,
    Ring,
    Selected,
    Focusable,
    Items,
    Remember,
    Move,
    Labels,
    Reactions,
}

const BASIC: &[&str] = &["Bold", "Italic", "Underline", "Strike"];
const TOOLBAR: &[&str] = &[
    "Bold",
    "Italic",
    "Underline",
    "Align Left",
    "Align Center",
    "Align Right",
    "Clear Formatting",
];
const DISABLED: &[&str] = &["Undo", "Redo", "Cut", "Copy", "Paste"];
const RING: &[&str] = &["Reply", "Forward", "Archive", "Snooze", "Delete", "Label"];
const SIZES: &[&str] = &["S", "M", "L", "XL"];
const FOLDERS: &[&str] = &[
    "Inbox", "Drafts", "Labels", "Work", "Family", "Travel", "Trash",
];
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
    labels_open: bool,
    chosen: Rc<RefCell<SharedString>>,
    marks: Vec<SharedString>,
    tags: Vec<SharedString>,
    draft: SharedString,
}

impl RovingDemo {
    fn labels(&self) -> Vec<SharedString> {
        let names = match self.example {
            Example::Toolbar => TOOLBAR,
            Example::Basic => BASIC,
            Example::Disabled => DISABLED,
            Example::Ring => RING,
            Example::Selected => SIZES,
            Example::Focusable => FOLDERS,
            Example::Items => return self.tags.clone(),
            Example::Remember => &BASIC[..3],
            Example::Move => DIGITS,
            Example::Labels => LABELS,
            Example::Reactions => REACTIONS,
        };
        names
            .iter()
            .filter(|name| {
                self.example != Example::Focusable
                    || self.labels_open
                    || !matches!(**name, "Work" | "Family" | "Travel")
            })
            .map(|name| SharedString::from(*name))
            .collect()
    }

    fn click(&mut self, name: &SharedString, cx: &mut Context<Self>) {
        match self.example {
            Example::Focusable if name == "Labels" => self.labels_open = !self.labels_open,
            Example::Selected => {
                self.chosen.replace(name.clone());
            }
            Example::Items => {
                self.tags.retain(|item| item != name);
                log(format!("{} tags", self.tags.len()));
            }
            Example::Toolbar if name == "Clear Formatting" => self.marks.clear(),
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
                    Example::Toolbar | Example::Basic | Example::Disabled | Example::Remember
                ) {
                    gpui::Role::Toolbar
                } else {
                    gpui::Role::Group
                },
            )
            .aria_label(match kind {
                Example::Disabled => "Edit",
                Example::Ring => "Message",
                Example::Selected => "Size",
                Example::Focusable => "Folders",
                Example::Items => "Tags",
                Example::Move => "Keypad",
                Example::Labels => "Issue labels",
                Example::Reactions => "Reactions",
                _ => "Formatting",
            })
            .flex()
            .gap_1()
            .when(
                matches!(kind, Example::Disabled | Example::Focusable),
                |d| d.flex_col(),
            )
            .when(kind == Example::Move, |d| d.flex_wrap().w(px(100.)))
            .when(kind == Example::Ring, |d| d.relative().h(px(156.)))
            .when(
                !matches!(
                    kind,
                    Example::Disabled | Example::Focusable | Example::Move | Example::Ring
                ),
                |d| d.flex_wrap(),
            );

        let rows = list
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let part = self.parts.ensure("item", name, cx);
                let disabled = (kind == Example::Disabled && index < 2)
                    || (kind == Example::Toolbar
                        && name == "Clear Formatting"
                        && self.marks.is_empty());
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
            let selected = self.marks.contains(&name)
                || (kind == Example::Selected && *self.chosen.borrow() == name);
            let offset = props.index as f32 / list.len().max(1) as f32 * std::f32::consts::TAU;
            let disabled = props.disabled;
            tools = tools.child(
                div()
                    .id(name.clone())
                    .track_focus(&stop.tab_stop(tab))
                    .tab_stop(tab)
                    .role(gpui::Role::Button)
                    .aria_label(name.clone())
                    .aria_toggled(gpui::Toggled::from(selected))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.line)
                    .when(kind == Example::Move, |item| item.w(px(28.)))
                    .when(kind == Example::Ring, |item| {
                        item.absolute()
                            .left(px(67. + offset.sin() * 50.))
                            .top(px(62. - offset.cos() * 49.))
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
        let app = if is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        styles::stack()
            .when(kind == Example::Items, |host| host.child(
                Input::new().aria_label("New tag").placeholder("Type a tag and press Enter").value(self.draft.clone())
                    .on_value_change(move |text, _, _, cx| {
                        let _ = view.update(cx, |this, cx| { this.draft = text.clone(); cx.notify(); });
                    }),
            ).capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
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
            })))
            .when(kind == Example::Labels, |host| host.child("Checkout button overlaps the footer"))
            .child(tools)
            .when(kind == Example::Remember, |host| host
                .capture_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    for (shortcut, label) in [("mod+b", "Bold"), ("mod+i", "Italic"), ("mod+u", "Underline")] {
                        if matches_shortcut(&event.keystroke, shortcut, app) {
                            this.group.remember(label.into());
                            this.click(&label.into(), cx);
                            window.prevent_default();
                            cx.stop_propagation();
                            break;
                        }
                    }
                }))
                .child(Textarea::new().aria_label("Notes").default_value("Press Control or Command with U, then Shift+Tab.").h_16()))
            .when(kind == Example::Toolbar, |host| host.child(
                Textarea::new().aria_label("Card message")
                    .default_value("Happy birthday, Sam!\n\nHope the year ahead is full of good food, long walks and time for the things you love.\n\nSee you on Saturday.")
                    .h(px(132.))
                    .when(self.marks.iter().any(|mark| mark == "Bold"), |field| field.font_weight(gpui::FontWeight::BOLD)),
            ))
            .when(matches!(kind, Example::Selected | Example::Move), |host| {
                let current = self.chosen.borrow().clone();
                let label = if kind == Example::Selected { format!("Size: {current}") } else { format!("Entry: {current}") };
                host.child(div().id("roving-choice").role(gpui::Role::Status).aria_label(label.clone()).child(label))
            })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let stop = Rc::new(RefCell::new(None::<SharedString>));
        let chosen = Rc::new(RefCell::new(if example == Example::Selected {
            "M".into()
        } else {
            SharedString::default()
        }));
        let read = stop.clone();
        let selected = chosen.clone();
        let mut options = RovingFocusOptions::<Tool>::new(
            "item",
            RovingFocusKey {
                get: Rc::new(move || read.borrow().clone()),
                set: Rc::new(move |key| {
                    stop.replace(key);
                }),
            },
        );
        let vertical = matches!(example, Example::Disabled | Example::Focusable);
        options.orientation = Some(Rc::new(move || {
            if vertical {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            }
        }));
        options.r#loop = Some(Rc::new(move || example == Example::Ring));
        options.disabled = Some(Rc::new(|item| item.props.disabled));
        if example == Example::Selected {
            options.remember = false;
            options.preferred = Some(Rc::new(move |item| item.key == *selected.borrow()));
        }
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
            labels_open: false,
            chosen,
            marks: Vec::new(),
            tags: ["design".into(), "docs".into()].into(),
            draft: SharedString::default(),
        }
    })
}
