// Adapted from UI SDK's focus-recovery-notifications example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, ClickEvent, Context, FocusHandle, FontWeight, KeyboardButton, Render, Role, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    focus::{FocusRecovery, LostFocus, create_focus_recovery},
    platform::{AnnounceOptions, announce, prepare_announcements},
};
use std::{cell::RefCell, rc::Rc};

struct Notice {
    key: &'static str,
    title: &'static str,
    detail: &'static str,
    icon: &'static str,
}

const NOTICES: [Notice; 5] = [
    Notice {
        key: "review",
        title: "Maya asked for a review",
        detail: "Homepage copy · 2m",
        icon: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
    },
    Notice {
        key: "build",
        title: "Build finished",
        detail: "All checks passed · 14m",
        icon: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0ZM9 12l2 2 4-4",
    },
    Notice {
        key: "lunch",
        title: "Team lunch on Friday",
        detail: "From Noor · 1h",
        icon: "M8 2v4m8-4v4M3 10h18M5 4h14a2 2 0 0 1 2 2v14H3V6a2 2 0 0 1 2-2Zm3 10h.01m4 0h.01m4 0h.01m-8 3h.01m4 0h.01m4 0h.01",
    },
    Notice {
        key: "storage",
        title: "Storage is almost full",
        detail: "2 GB left · Yesterday",
        icon: "M22 13H2l3-8h14l3 8v5a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5Zm-16 3h.01m4 0h.01",
    },
    Notice {
        key: "parcel",
        title: "Package delivered",
        detail: "At the front desk · Mon",
        icon: "M12 22 3 17V7l9-5 9 5v10l-9 5Zm0 0V12M3 7l9 5 9-5M7.5 4.5l9 5",
    },
];

const EMPTY: &str = "You're all caught up.";

struct Notifications {
    items: Rc<RefCell<Vec<usize>>>,
    dismiss: [FocusHandle; NOTICES.len()],
    empty: FocusHandle,
    recovery: FocusRecovery<usize>,
}

impl Notifications {
    fn dismiss(&mut self, id: usize, window: &Window, cx: &mut Context<Self>) {
        self.items.borrow_mut().retain(|item| *item != id);
        self.recovery.unbind(&self.dismiss[id], window, cx);
        Self::announce(format!("{} dismissed.", NOTICES[id].title), window, cx);
        cx.notify();
    }

    fn clear(&mut self, window: &Window, cx: &mut Context<Self>) {
        let dismissed = self.items.take();
        if dismissed.is_empty() {
            return;
        }
        for id in dismissed {
            self.recovery.unbind(&self.dismiss[id], window, cx);
        }
        Self::announce("All notifications cleared.", window, cx);
        cx.notify();
    }

    fn announce(text: impl Into<gpui::SharedString>, window: &Window, cx: &mut App) {
        announce(
            text,
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
    }
}

impl Render for Notifications {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let items = self.items.borrow();
        let count = items.len();
        let clear = cx.weak_entity();
        let list = div()
            .id("notices").role(Role::List)
            .children(items.iter().enumerate().map(|(index, &id)| {
                let notice = &NOTICES[id];
                let focus = &self.dismiss[id];
                self.recovery.bind(notice.key, index, focus.clone(), window, cx);
                let label = format!("Dismiss {}", notice.title);
                let selector = label.clone();
                styles::row()
                    .id(notice.key).role(Role::ListItem)
                    .gap_3()
                    .pl_4()
                    .pr_2()
                    .py_2()
                    .when(index > 0, |row| row.border_t_1().border_color(c.tint))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(36.))
                            .rounded_md()
                            .bg(c.tint)
                            .text_color(c.muted)
                            .child(styles::Icon(notice.icon, 17.)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(notice.title))
                            .child(styles::hint().child(notice.detail)),
                    )
                    .child(
                        div()
                            .id(notice.key)
                            .debug_selector(move || selector.clone())
                            .role(Role::Button)
                            .aria_label(label)
                            .track_focus(focus)
                            .tab_stop(true)
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded_md()
                            .text_color(c.muted)
                            .hover(move |style| style.bg(c.tint).text_color(c.ink))
                            .focus_visible(move |style| style.border_1().border_color(c.ink))
                            .child(styles::x_icon())
                            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                                if event.keystroke.key == "enter"
                                    && !event.keystroke.modifiers.modified()
                                    && !window.default_prevented()
                                {
                                    if !event.is_held {
                                        this.dismiss(id, window, cx);
                                    }
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            }))
                            .on_click(cx.listener(move |this, event, window, cx| {
                                if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                                    this.dismiss(id, window, cx);
                                }
                            })),
                    )
            }));
        div()
            .id("notifications")
            .role(Role::Group)
            .aria_label("Notifications")
            .w_full()
            .min_h(px(328.))
            .flex()
            .flex_col()
            .rounded_lg()
            .bg(c.surface_1)
            .shadow_sm()
            .child(
                styles::row()
                    .pl_4()
                    .pr_2()
                    .py_2()
                    .border_b_1()
                    .border_color(c.tint)
                    .child(
                        div()
                            .id("notification-title")
                            .role(Role::Heading)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Notifications"),
                    )
                    .when(count > 0, |row| {
                        row.child(
                            div()
                                .rounded_full()
                                .bg(c.tint)
                                .px_2()
                                .text_xs()
                                .child(count.to_string()),
                        )
                    })
                    .child(
                        Button::new()
                            .id("clear-notifications")
                            .aria_label("Clear All")
                            .disabled(count == 0)
                            .focusable_when_disabled(true)
                            .child("Clear All")
                            .render(move |props, _, _, _| {
                                let button = div()
                                    .ml_auto()
                                    .flex()
                                    .items_center()
                                    .h(px(32.))
                                    .px(px(11.))
                                    .rounded_md()
                                    .text_sm()
                                    .text_color(if count == 0 { c.muted } else { c.ink })
                                    .when(count > 0, |button| {
                                        button.hover(move |style| style.bg(c.tint))
                                    });
                                props.apply(button).debug_selector(|| "Clear All".into())
                            })
                            .on_click(move |_, window, cx| {
                                let _ = clear.update(cx, |this, cx| this.clear(window, cx));
                            }),
                    ),
            )
            .child(list)
            .when(count == 0, |panel| {
                panel.child(
                    styles::hint()
                        .id("notifications-empty")
                        .debug_selector(|| EMPTY.into())
                        .role(Role::Paragraph)
                        .aria_label(EMPTY)
                        .track_focus(&self.empty)
                        .m_auto()
                        .child(EMPTY),
                )
            })
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let items: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new((0..NOTICES.len()).collect()));
        let dismiss: [_; NOTICES.len()] = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
        let empty = cx.focus_handle();
        let (items_after, dismiss_after, empty_after) =
            (items.clone(), dismiss.clone(), empty.clone());
        let recovery = create_focus_recovery(move |lost: &LostFocus<usize>, _, _| {
            let items = items_after.borrow();
            Some(
                items
                    .get(lost.props)
                    .or_else(|| items.last())
                    .map_or_else(|| empty_after.clone(), |id| dismiss_after[*id].clone()),
            )
        });
        Notifications {
            items,
            dismiss,
            empty,
            recovery,
        }
    })
}
