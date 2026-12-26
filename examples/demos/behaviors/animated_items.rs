use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Render, SharedString, Task, Window, div, prelude::*,
};
use gpui_ui_sdk::{
    button::Button,
    input::Input,
    motion::{Presence, PresenceMotion, PresencePhase, animate_in, animate_out},
    platform::{AnnounceOptions, announce, prepare_announcements},
};
use std::time::Duration;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Simple,
    Newsletter,
    Tasks,
    Banner,
}

const ACTIONS: [(&str, &str, &str); 3] = [
    ("Save", "Draft saved", "Your changes are safe."),
    ("Copy Link", "Link copied", "Anyone with it can view."),
    ("Send Test", "Test email sent", "Check your inbox."),
];
const TODAY: [&str; 4] = [
    "Reply to Maya",
    "Water the plants",
    "Book a haircut",
    "Return the parcel",
];
const MESSAGES: [(&str, &str, &str); 5] = [
    ("Maya", "Lunch on Friday?", "9:41"),
    ("Noor", "Photos from the trip", "8:15"),
    ("Sam", "Garden club schedule", "Tue"),
    ("Priya", "Book club picks", "Mon"),
    ("Alex", "Thanks for the help", "Sun"),
];

struct Item {
    key: usize,
    title: SharedString,
    detail: &'static str,
    presence: Entity<Presence>,
    expiry: Option<Task<()>>,
}

struct NoticeList {
    example: Example,
    items: Vec<Item>,
    next: usize,
    draft: SharedString,
    online: bool,
    done: usize,
    toggle: FocusHandle,
}

impl NoticeList {
    fn add(
        &mut self,
        title: SharedString,
        detail: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = self.next;
        self.next += 1;
        let presence = cx.new(|_| Presence::new(false));
        animate_in(&presence, PresenceMotion::default(), None, window, cx);
        self.items.push(Item {
            key,
            title,
            detail,
            presence,
            expiry: None,
        });
        if self.example == Example::Newsletter || (self.example == Example::Banner && self.online) {
            self.wait(key, window, cx);
        }
        cx.notify();
    }

    fn wait(&mut self, key: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter_mut().find(|item| item.key == key) else {
            return;
        };
        let handle = window.window_handle();
        item.expiry = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |this, cx| this.close(key, window, cx));
            });
        }));
    }

    fn close(&mut self, key: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter_mut().find(|item| item.key == key) else {
            return;
        };
        if item.presence.read(cx).phase() == PresencePhase::Exiting {
            return;
        }
        item.expiry = None;
        let view = cx.weak_entity();
        animate_out(
            &item.presence,
            PresenceMotion::default(),
            Some(Box::new(move |window, cx| {
                window.defer(cx, move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.items.retain(|item| item.key != key);
                        if this.example == Example::Tasks {
                            this.done += 1;
                        }
                        cx.notify();
                    });
                });
            })),
            window,
            cx,
        );
        cx.notify();
    }
}

impl Render for NoticeList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = styles::colors();
        let example = self.example;
        let focus = self.toggle.clone();
        let view = cx.weak_entity();
        let save = view.clone();
        let shell = match example {
            Example::Simple => {
                styles::stack().child(styles::button(Button::new(), false).child("Save").on_click(
                    move |_, window, cx| {
                        let _ =
                            save.update(cx, |this, cx| this.add("Saved".into(), "", window, cx));
                    },
                ))
            }
            Example::Newsletter => styles::stack()
                .child("Spring newsletter")
                .child("Draft · Edited by Maya")
                .child(div().flex().flex_wrap().gap_1().children(ACTIONS.map(
                    |(action, title, detail)| {
                        let save = save.clone();
                        styles::button(Button::new(), false).child(action).on_click(
                            move |_, window, cx| {
                                if action == "Copy Link" {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        "https://example.com/newsletter".to_owned(),
                                    ));
                                }
                                let _ = save.update(cx, |this, cx| {
                                    this.add(title.into(), detail, window, cx)
                                });
                            },
                        )
                    },
                ))),
            Example::Tasks => {
                let edit = view.clone();
                styles::stack()
                    .child(format!("Today · {} done", self.done))
                    .child(
                        Input::new()
                            .aria_label("New task")
                            .placeholder("New task")
                            .value(self.draft.clone())
                            .border_1()
                            .border_color(palette.line)
                            .p_1()
                            .on_value_change(move |text, _, _, cx| {
                                let _ = edit.update(cx, |this, cx| {
                                    this.draft = text.clone();
                                    cx.notify();
                                });
                            }),
                    )
                    .child(styles::button(Button::new(), false).child("Add").on_click(
                        move |_, window, cx| {
                            let _ = save.update(cx, |this, cx| {
                                let task = this.draft.trim().to_owned();
                                if !task.is_empty() {
                                    this.draft = SharedString::default();
                                    this.add(task.into(), "", window, cx);
                                }
                            });
                        },
                    ))
                    .children(self.items.is_empty().then_some("All done for today."))
            }
            Example::Banner => styles::stack()
                .child(
                    div()
                        .id("connection-toggle")
                        .track_focus(&focus)
                        .tab_stop(true)
                        .role(gpui::Role::Button)
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(palette.line)
                        .rounded_md()
                        .child(if self.online {
                            "Go Offline"
                        } else {
                            "Go Online"
                        })
                        .on_click(move |_, window, cx| {
                            let _ = save.update(cx, |this, cx| {
                                this.online = !this.online;
                                this.items.clear();
                                let label = if this.online {
                                    "Back online."
                                } else {
                                    "You're offline. Changes will sync when you reconnect."
                                };
                                this.add(label.into(), "", window, cx);
                                announce(
                                    label,
                                    AnnounceOptions {
                                        window: Some(window.window_handle()),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            });
                        }),
                )
                .child("Inbox"),
        };
        let list = self.items.iter().filter_map(|item| {
            let key = item.key;
            let dismiss = view.clone();
            let hovered = view.clone();
            let phase = item.presence.read(cx).phase();
            let mut row = div()
                .id(("animated-item", key))
                .debug_selector(move || format!("animated-item-{key}"))
                .role(gpui::Role::Status)
                .aria_label(item.title.clone())
                .flex()
                .flex_col()
                .gap_1()
                .border_1()
                .border_color(palette.line)
                .rounded_md()
                .p_1()
                .child(item.title.clone())
                .children((!item.detail.is_empty()).then(|| div().text_xs().child(item.detail)));
            if example != Example::Banner {
                let label = if example == Example::Tasks {
                    "Complete"
                } else {
                    "Dismiss"
                };
                row = row.child(
                    div()
                        .debug_selector(move || format!("dismiss-animated-item-{key}"))
                        .child(
                            styles::button(Button::new(), false)
                                .w_full()
                                .child(label)
                                .disabled(phase == PresencePhase::Exiting)
                                .on_click(move |_, window, cx| {
                                    let _ =
                                        dismiss.update(cx, |this, cx| this.close(key, window, cx));
                                }),
                        ),
                );
            }
            if example == Example::Newsletter {
                row = row.on_hover(move |inside, window, cx| {
                    let _ = hovered.update(cx, |this, cx| {
                        if *inside {
                            if let Some(item) = this.items.iter_mut().find(|item| item.key == key) {
                                item.expiry = None;
                            }
                        } else {
                            this.wait(key, window, cx);
                        }
                    });
                });
            }
            item.presence.read(cx).element(row, cx)
        });
        shell
            .children(list)
            .when(example == Example::Banner, |shell| {
                shell
                    .child(prepare_announcements(window, cx))
                    .children(MESSAGES.map(|(from, subject, time)| {
                        div()
                            .text_sm()
                            .child(format!("{from} · {subject} · {time}"))
                    }))
            })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let items = if example == Example::Tasks {
            TODAY
                .iter()
                .enumerate()
                .map(|(key, title)| Item {
                    key,
                    title: (*title).into(),
                    detail: "",
                    presence: cx.new(|_| Presence::new(true)),
                    expiry: None,
                })
                .collect()
        } else {
            Vec::new()
        };
        NoticeList {
            example,
            next: items.len(),
            items,
            draft: SharedString::default(),
            online: true,
            done: 0,
            toggle: cx.focus_handle().tab_stop(true),
        }
    })
}
