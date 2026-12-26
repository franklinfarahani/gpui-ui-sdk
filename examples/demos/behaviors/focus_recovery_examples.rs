use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    focus::{FocusRecovery, LostFocus, create_focus_recovery},
    input::Input,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Tasks,
    Recipients,
    Notices,
    Tabs,
}

const TASKS: [&str; 4] = [
    "Write the intro",
    "Add examples",
    "Fix the links",
    "Ship it",
];
const INVITED: [&str; 5] = ["Ana", "Ben", "Chloe", "Deepa", "Emil"];
const NOTICES: [(&str, &str); 5] = [
    ("Maya asked for a review", "Homepage copy · 2m"),
    ("Build finished", "All checks passed · 14m"),
    ("Team lunch on Friday", "From Noor · 1h"),
    ("Storage is almost full", "2 GB left · Yesterday"),
    ("Package delivered", "At the front desk · Mon"),
];
const FILES: [(&str, &str); 4] = [
    (
        "notes.md",
        "# Trip notes\n\nThe ferry leaves at nine.\nPack the tent the night before.\nAsk Sam about the stove.",
    ),
    ("budget.csv", "item,cost\nferry,48\ncampsite,60\nfood,85"),
    (
        "packing.txt",
        "Tent\nSleeping bags\nCamp stove\nRain jackets\nHeadlamps",
    ),
    (
        "route.txt",
        "Harbor to North Point, 40 min\nNorth Point to camp, 3 km on foot",
    ),
];

struct Item {
    name: SharedString,
    detail: SharedString,
    handle: FocusHandle,
}

struct RecoveryExample {
    example: Example,
    items: Vec<Item>,
    recovery: FocusRecovery<usize>,
    candidates: Rc<RefCell<Vec<FocusHandle>>>,
    fallback: FocusHandle,
    active: usize,
    draft: SharedString,
}

impl RecoveryExample {
    fn remove(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        if index < self.items.len() {
            let item = self.items.remove(index);
            self.candidates
                .replace(self.items.iter().map(|item| item.handle.clone()).collect());
            self.recovery.unbind(&item.handle, window, cx);
            self.active = index.min(self.items.len().saturating_sub(1));
            cx.notify();
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, detail) = if self.example == Example::Recipients {
            (self.draft.trim().to_owned(), String::new())
        } else {
            let Some((name, detail)) = FILES
                .iter()
                .find(|(name, _)| !self.items.iter().any(|item| item.name.as_ref() == *name))
            else {
                return;
            };
            (name.to_string(), detail.to_string())
        };
        if !name.is_empty() {
            let focus = cx.focus_handle().tab_stop(true);
            self.items.push(Item {
                name: name.into(),
                detail: detail.into(),
                handle: focus.clone(),
            });
            self.active = self.items.len() - 1;
            self.draft = SharedString::default();
            focus.focus(window, cx);
            cx.notify();
        }
    }
}

impl Render for RecoveryExample {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.example;
        let palette = styles::colors();
        self.candidates
            .replace(self.items.iter().map(|item| item.handle.clone()).collect());
        for (index, item) in self.items.iter().enumerate() {
            self.recovery.bind(
                item.name.to_string(),
                index,
                item.handle.clone(),
                window,
                cx,
            );
        }
        let add = cx.weak_entity();
        let edit = add.clone();
        let clear = add.clone();
        let mut shell = styles::stack();
        shell = match kind {
            Example::Tasks => shell.child("Tasks"),
            Example::Recipients => shell.child("New message").child("Recipients"),
            Example::Notices => shell.child("Notifications").child(
                styles::button(Button::new(), false)
                    .child("Clear All")
                    .disabled(self.items.is_empty())
                    .on_click(move |_, window, cx| {
                        let _ = clear.update(cx, |this, cx| {
                            while !this.items.is_empty() {
                                this.remove(0, window, cx);
                            }
                        });
                    }),
            ),
            Example::Tabs => shell.child("Open files").child(
                styles::button(Button::new(), false)
                    .aria_label("New File")
                    .child("New File")
                    .on_click(move |_, window, cx| {
                        let _ = add.update(cx, |this, cx| this.add(window, cx));
                    }),
            ),
        };
        shell = shell.children(self.items.iter().enumerate().map(|(index, item)| {
            let action = match kind {
                Example::Tasks => "Done",
                Example::Recipients => "Remove",
                Example::Notices => "Dismiss",
                Example::Tabs => "Close",
            };
            let active = index == self.active;
            let name = item.name.clone();
            let button = div()
                .id(name.clone())
                .debug_selector(move || format!("remove-{index}"))
                .role(if kind == Example::Tabs {
                    gpui::Role::Tab
                } else {
                    gpui::Role::Button
                })
                .aria_label(format!("{action} {name}"))
                .track_focus(&item.handle.clone().tab_stop(active))
                .tab_stop(active)
                .border_1()
                .border_color(palette.line)
                .rounded_md()
                .p_1()
                .child(name)
                .children(
                    (!item.detail.is_empty() && kind != Example::Tabs)
                        .then(|| div().text_xs().child(item.detail.clone())),
                )
                .on_key_down(
                    cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        let next = match event.keystroke.key.as_str() {
                            "delete" | "backspace" => {
                                this.remove(index, window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                                return;
                            }
                            "left" | "up" => index.saturating_sub(1),
                            "right" | "down" => (index + 1).min(this.items.len() - 1),
                            _ => return,
                        };
                        this.active = next;
                        this.items[next].handle.focus(window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                );
            if kind == Example::Tabs {
                let close = cx.weak_entity();
                let switch = close.clone();
                styles::row()
                    .child(button.aria_selected(active).on_click(move |_, _, cx| {
                        let _ = switch.update(cx, |this, cx| {
                            this.active = index;
                            cx.notify();
                        });
                    }))
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label(format!("Close {}", item.name))
                            .child("×")
                            .on_click(move |_, window, cx| {
                                let _ = close.update(cx, |this, cx| {
                                    this.items[index].handle.focus(window, cx);
                                    this.remove(index, window, cx);
                                });
                            }),
                    )
            } else {
                let remove = cx.weak_entity();
                styles::row().child(button.on_click(move |_, window, cx| {
                    let _ = remove.update(cx, |this, cx| this.remove(index, window, cx));
                }))
            }
        }));
        if kind == Example::Tabs {
            shell = shell.children(
                self.items
                    .get(self.active)
                    .map(|item| div().text_sm().child(item.detail.clone())),
            );
        } else if kind == Example::Recipients {
            let add = cx.weak_entity();
            shell = shell
                .child(
                    Input::new()
                        .aria_label("Add a name")
                        .placeholder("Add a name")
                        .value(self.draft.clone())
                        .on_value_change(move |next, _, _, cx| {
                            let _ = edit.update(cx, |this, cx| {
                                this.draft = next.clone();
                                cx.notify();
                            });
                        }),
                )
                .child(styles::button(Button::new(), false).child("Add").on_click(
                    move |_, window, cx| {
                        let _ = add.update(cx, |this, cx| this.add(window, cx));
                    },
                ));
        }
        shell.children(self.items.is_empty().then(|| {
            let empty = match kind {
                Example::Tasks => "All done.",
                Example::Recipients => "No recipients",
                Example::Notices => "You're all caught up.",
                Example::Tabs => "No files open",
            };
            div()
                .id("recovery-empty")
                .role(gpui::Role::Status)
                .aria_label(empty)
                .track_focus(&self.fallback)
                .child(empty)
        }))
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let data: Vec<(&str, &str)> = match example {
            Example::Tasks => TASKS.map(|name| (name, "")).into(),
            Example::Recipients => INVITED.map(|name| (name, "")).into(),
            Example::Notices => NOTICES.into(),
            Example::Tabs => FILES[..3].to_vec(),
        };
        let items = data
            .into_iter()
            .map(|(name, detail)| Item {
                name: name.into(),
                detail: detail.into(),
                handle: cx.focus_handle().tab_stop(true),
            })
            .collect::<Vec<_>>();
        let candidates = Rc::new(RefCell::new(
            items
                .iter()
                .map(|item| item.handle.clone())
                .collect::<Vec<_>>(),
        ));
        let fallback = cx.focus_handle();
        let empty = fallback.clone();
        let visible = candidates.clone();
        let recovery = create_focus_recovery(move |lost: &LostFocus<usize>, _, _| {
            let handles = visible.borrow();
            handles
                .get(lost.props)
                .or_else(|| handles.last())
                .cloned()
                .or_else(|| Some(empty.clone()))
        });
        RecoveryExample {
            example,
            items,
            recovery,
            candidates,
            fallback,
            active: 0,
            draft: SharedString::default(),
        }
    })
}
