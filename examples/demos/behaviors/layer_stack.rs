// Adapted from UI SDK's notifications layer example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Render, Window, canvas, div, prelude::*,
};
use gpui_ui_sdk::{
    button::Button,
    menu::{Menu, MenuItem, MenuOptions, MenuParts},
    platform::{BindLayerOptions, VirtualAnchor, bind_layer, position},
};
use std::{cell::Cell, rc::Rc};

const TASKS: [(&str, &str, &str); 6] = [
    ("Write homepage copy", "You", "Today"),
    ("Review pricing page", "Maya", "Thu"),
    ("Plan launch email", "Leo", "Fri"),
    ("Record product tour", "Priya", "Mon"),
    ("Update help articles", "Sam", "Mon"),
    ("Send press kit", "You", "Tue"),
];
const UPDATES: [(&str, &str, &str); 4] = [
    ("Maya", "commented on Launch plan", "2 min ago"),
    ("Leo", "assigned you Homepage copy", "18 min ago"),
    ("Priya", "shared Spring roadmap", "1 hour ago"),
    ("Sam", "replied to your comment", "Yesterday"),
];

struct Notifications {
    open: bool,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    unread: Rc<Cell<[bool; 4]>>,
    muted: Rc<Cell<[bool; 4]>>,
    menus: Vec<Entity<Menu>>,
}

impl Render for Notifications {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let unread = self.unread.get();
        let count = unread.iter().filter(|&&unread| unread).count();
        let muted = self.muted.get();
        let measure = self.bounds.clone();
        let trigger = div()
            .id("notification-bell")
            .debug_selector(|| "notification-bell".into())
            .role(gpui::Role::Button)
            .track_focus(&self.focus)
            .tab_stop(true)
            .aria_expanded(self.open)
            .aria_label(if count == 0 {
                "Notifications".into()
            } else {
                format!("Notifications, {count} unread")
            })
            .relative()
            .border_1()
            .border_color(colors.line)
            .rounded_full()
            .px_2()
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(if count == 0 {
                "♧".to_string()
            } else {
                format!("♧ {count}")
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.open = !this.open;
                cx.notify();
            }));
        let popup = self.open.then(|| {
            let bounds = self.bounds.clone();
            let anchor = bounds.clone();
            let menus = self.menus.clone();
            let dismiss = cx.weak_entity();
            let clear = dismiss.clone();
            position(
                VirtualAnchor::Rect(Rc::new(move || anchor.get())),
                move |_, _, _| {
                    let dismiss = dismiss.clone();
                    let mut options = BindLayerOptions::new(move |_, _, window, cx| {
                        let _ = dismiss.update(cx, |this, cx| {
                            this.open = false;
                            this.focus.focus(window, cx);
                            cx.notify();
                        });
                    });
                    let bounds = bounds.clone();
                    options.contains = Some(Rc::new(move |point| bounds.get().contains(&point)));
                    let clear = clear.clone();
                    bind_layer(
                        styles::stack()
                            .id("notifications-panel")
                            .debug_selector(|| "notifications-panel".into())
                            .aria_label("Notifications")
                            .role(gpui::Role::Dialog)
                            .bg(colors.paper)
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .p_2()
                            .child("Notifications")
                            .child(
                                styles::button(Button::new(), false)
                                    .child("Mark All as Read")
                                    .disabled(count == 0)
                                    .on_click(move |_, _, cx| {
                                        let _ = clear.update(cx, |this, cx| {
                                            this.unread.set([false; 4]);
                                            cx.notify();
                                        });
                                    }),
                            )
                            .children(UPDATES.into_iter().zip(menus.iter()).enumerate().map(
                                |(index, ((name, text, time), menu))| {
                                    styles::row()
                                        .child(
                                            div().text_sm().child(format!("{name} {text}")).child(
                                                div().text_xs().text_color(colors.muted).child(
                                                    format!(
                                                        "{time}{}{}",
                                                        if muted[index] { ", muted" } else { "" },
                                                        if unread[index] {
                                                            " · unread"
                                                        } else {
                                                            ""
                                                        }
                                                    ),
                                                ),
                                            ),
                                        )
                                        .child(
                                            div()
                                                .debug_selector(move || {
                                                    format!("notification-row-options-{index}")
                                                })
                                                .child(menu.clone()),
                                        )
                                },
                            )),
                        options,
                    )
                },
                Default::default(),
                None,
            )
        });

        styles::stack()
            .child(styles::row().child("Launch Plan").child(trigger))
            .child("Task · Owner · Due")
            .children(TASKS.map(|(name, owner, due)| {
                div().text_sm().child(format!("{name} · {owner} · {due}"))
            }))
            .children(popup)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let unread = Rc::new(Cell::new([true, true, false, false]));
        let muted = Rc::new(Cell::new([false; 4]));
        let view = cx.weak_entity();
        let colors = styles::colors();
        let menus = UPDATES
            .into_iter()
            .enumerate()
            .map(|(index, (name, _, _))| {
                let unread = unread.clone();
                let muted = muted.clone();
                let update = view.clone();
                let app = cx.to_async();
                let labels_unread = unread.clone();
                let labels_muted = muted.clone();
                cx.new(|cx| {
                    Menu::from_options(
                        format!("Options for {name}'s notification"),
                        MenuOptions {
                            items: vec![
                                MenuItem::action("read", "Mark as Read").into(),
                                MenuItem::action("mute", "Mute Thread").into(),
                            ],
                            on_action: Some(Rc::new(move |value, _| {
                                let values = if value.as_ref() == "read" {
                                    &unread
                                } else {
                                    &muted
                                };
                                let mut next = values.get();
                                next[index] = !next[index];
                                values.set(next);
                                let update = update.clone();
                                app.spawn(async move |cx| {
                                    let _ = update.update(cx, |_, cx| cx.notify());
                                })
                                .detach();
                                None
                            })),
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                    .parts(MenuParts {
                        trigger: Rc::new(move |_| {
                            div()
                                .debug_selector(move || format!("notification-options-{index}"))
                                .px_2()
                                .border_1()
                                .border_color(colors.line)
                                .rounded_md()
                                .child("⋯")
                        }),
                        content: Rc::new(move |_| {
                            div()
                                .p_1()
                                .bg(colors.paper)
                                .border_1()
                                .border_color(colors.line)
                                .rounded_md()
                        }),
                        item: Rc::new(move |state| {
                            let label = if state.item.value.as_ref() == "read" {
                                if labels_unread.get()[index] {
                                    "Mark as Read"
                                } else {
                                    "Mark as Unread"
                                }
                            } else if labels_muted.get()[index] {
                                "Unmute Thread"
                            } else {
                                "Mute Thread"
                            };
                            div()
                                .px_2()
                                .py_1()
                                .when(state.highlighted, |row| row.bg(colors.surface_2))
                                .child(label)
                        }),
                        group_label: Rc::new(|label| (label.clone(), div().child(label))),
                        separator: Rc::new(move || div().h_1().bg(colors.line)),
                    })
                })
            })
            .collect();
        Notifications {
            open: false,
            focus: cx.focus_handle().tab_stop(true),
            bounds: Rc::default(),
            unread,
            muted,
            menus,
        }
    })
}
