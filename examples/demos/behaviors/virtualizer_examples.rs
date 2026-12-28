// Adapted from UI SDK's Create Virtualizer examples (Apache-2.0).
use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Context, Entity, Focusable, Refineable, Render, Role, Window, div, prelude::*,
    px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{VirtualAlign, VirtualItem, Virtualizer, VirtualizerOptions, create_virtualizer},
};

const SENTENCES: [&str; 7] = [
    "Moved the launch review to Thursday.",
    "Hollis wants the pricing page copy by Friday.",
    "Inès shared the onboarding survey; week-two retention is up.",
    "Kofi is pairing on the billing migration.",
    "Wren flagged two broken links in the help center.",
    "Tomasz will draft the release notes.",
    "Ship the dark mode fixes before the freeze.",
];
const CONTACTS: [&str; 5] = ["Hollis", "Inès", "Kofi", "Wren", "Tomasz"];
const CUSTOMERS: [&str; 8] = [
    "Acme", "Globex", "Initech", "Umbrella", "Hooli", "Stark", "Wayne", "Tyrell",
];
const MONTHS: [(&str, usize); 12] = [
    ("Jan", 31),
    ("Feb", 28),
    ("Mar", 31),
    ("Apr", 30),
    ("May", 31),
    ("Jun", 30),
    ("Jul", 31),
    ("Aug", 31),
    ("Sep", 30),
    ("Oct", 31),
    ("Nov", 30),
    ("Dec", 31),
];

fn invoice(index: usize) -> (String, &'static str) {
    (
        format!("INV-{:05}", index + 1),
        CUSTOMERS[index % CUSTOMERS.len()],
    )
}

fn date(mut index: usize) -> String {
    for (month, days) in MONTHS {
        if index < days {
            return format!("{month} {}", index + 1);
        }
        index -= days;
    }
    String::new()
}

fn row(item: &VirtualItem, id: String, customer: &'static str) -> AnyElement {
    let colors = crate::shared::styles::colors();
    div()
        .id(("virtual-row", item.index))
        .role(Role::ListItem)
        .aria_label(format!("{id} {customer}"))
        .aria_position_in_set(item.index + 1)
        .aria_size_of_set(10_000)
        .when(item.found, |row| {
            row.bg(colors.option_fill).aria_description("Current match")
        })
        .flex()
        .items_center()
        .gap_2()
        .h(px(36.))
        .border_b_1()
        .border_color(colors.line_faint)
        .px_4()
        .text_sm()
        .child(
            div()
                .font_family(crate::shared::MONO_FONT)
                .text_xs()
                .text_color(colors.muted)
                .child(id),
        )
        .child(crate::shared::styles::hint().child(customer))
        .into_any_element()
}

pub(super) fn invoices(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let list = window.use_keyed_state("demo-invoices", cx, |_, cx| {
        create_virtualizer(
            VirtualizerOptions {
                count: Box::new(|| 10_000),
                estimate: Box::new(|_| 36.),
                findable: Some(Rc::new(|index| {
                    let (id, customer) = invoice(index);
                    vec![id, customer.to_owned()]
                })),
                ..Default::default()
            },
            |item, _, _| {
                let (id, customer) = invoice(item.index);
                row(item, id, customer)
            },
            cx,
        )
    });
    viewport("Invoices", 288., list.read(cx).clone())
}

pub(super) fn days(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let list = window.use_keyed_state("demo-days", cx, |_, cx| {
        create_virtualizer(
            VirtualizerOptions {
                count: Box::new(|| 365),
                estimate: Box::new(|_| 56.),
                horizontal: true,
                ..Default::default()
            },
            |item, _, _| {
                let colors = crate::shared::styles::colors();
                let date = date(item.index);
                div()
                    .id(("date", item.index))
                    .aria_label(date.clone())
                    .font_features(gpui::FontFeatures(vec![("tnum".into(), 1)].into()))
                    .role(Role::ListItem)
                    .w(px(56.))
                    .h_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .border_r_1()
                    .border_color(colors.line_faint)
                    .text_sm()
                    .child(date)
                    .into_any_element()
            },
            cx,
        )
    });
    viewport("Days", 64., list.read(cx).clone())
}

fn viewport(label: &'static str, height: f32, list: Entity<Virtualizer>) -> impl IntoElement {
    let colors = crate::shared::styles::colors();
    div()
        .id(label)
        .debug_selector(move || label.into())
        .role(Role::List)
        .aria_label(label)
        .h(px(height))
        .w_full()
        .bg(colors.surface_1)
        .overflow_hidden()
        .rounded_lg()
        .shadow_sm()
        .child(list)
}

fn button(label: &'static str) -> Button {
    crate::shared::styles::button(Button::new(), false).child(label)
}

struct Notebook {
    list: Entity<Virtualizer>,
    newest: Rc<Cell<bool>>,
    large: Rc<Cell<bool>>,
}

impl Render for Notebook {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_center()
                    .child(
                        button(if self.newest.get() {
                            "Oldest First"
                        } else {
                            "Newest First"
                        })
                        .on_click(cx.listener(|notebook, _, _, cx| {
                            notebook.newest.set(!notebook.newest.get());
                            notebook.list.update(cx, |list, cx| list.refresh(cx));
                            cx.notify();
                        })),
                    )
                    .child(
                        button(if self.large.get() {
                            "Smaller Text"
                        } else {
                            "Larger Text"
                        })
                        .on_click(cx.listener(|notebook, _, _, cx| {
                            notebook.large.set(!notebook.large.get());
                            notebook.list.update(cx, |list, cx| list.reset(cx));
                            cx.notify();
                        })),
                    ),
            )
            .child(viewport("Notes", 256., self.list.clone()))
    }
}

pub(super) fn notes(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-notebook", cx, |_, cx| {
        let newest = Rc::new(Cell::new(false));
        let large = Rc::new(Cell::new(false));
        let newest_key = newest.clone();
        let newest_row = newest.clone();
        let large_row = large.clone();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(|| 500),
                estimate: Box::new(|_| 52.),
                overscan: 2,
                key: Some(Box::new(move |index| {
                    format!(
                        "note-{}",
                        if newest_key.get() {
                            500 - index
                        } else {
                            index + 1
                        }
                    )
                    .into()
                })),
                ..Default::default()
            },
            move |item, _, _| {
                let index = if newest_row.get() {
                    499 - item.index
                } else {
                    item.index
                };
                let text = (0..1 + (index * 5) % 4)
                    .map(|offset| SENTENCES[(index + offset) % SENTENCES.len()])
                    .collect::<Vec<_>>()
                    .join(" ");
                let colors = crate::shared::styles::colors();
                div()
                    .id(item.key.clone())
                    .debug_selector(move || format!("note-{}", index + 1))
                    .role(Role::ListItem)
                    .aria_label(format!("{}. {text}", index + 1))
                    .aria_position_in_set(item.index + 1)
                    .aria_size_of_set(500)
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .when(large_row.get(), |row| {
                        row.text_size(px(16.)).line_height(px(24.))
                    })
                    .when(!large_row.get(), |row| row.text_sm().line_height(px(20.)))
                    .child(format!("{}. {text}", index + 1))
                    .into_any_element()
            },
            cx,
        );
        Notebook {
            list,
            newest,
            large,
        }
    })
}

const HEADER_HEIGHT: f32 = 32.;

struct Jump {
    count: Rc<Cell<usize>>,
    list: Entity<Virtualizer>,
}

impl Render for Jump {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::shared::styles;
        let count = self.count.get();
        let colors = styles::colors();
        let focused = window.last_input_was_keyboard()
            && self.list.read(cx).focus_handle(cx).is_focused(window);
        div()
            .px_1()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex().flex_wrap().gap_1().children(
                    [
                        ("First", 0, VirtualAlign::Start),
                        ("Center 50", 49, VirtualAlign::Center),
                        ("Show 80", 79, VirtualAlign::Auto),
                        ("Last", count - 1, VirtualAlign::End),
                    ]
                    .map(|(label, index, align)| {
                        button(label)
                            .aria_label(label)
                            .focus_visible(styles::search_focus)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.list
                                    .update(cx, |list, cx| list.scroll_to_index(index, align, cx));
                            }))
                    }),
                ),
            )
            .child(
                div()
                    .id("jump-viewport")
                    .debug_selector(|| "jump-viewport".into())
                    .role(Role::List)
                    .aria_label("Contacts")
                    .aria_size_of_set(count)
                    .relative()
                    .w_full()
                    .h(px(224.))
                    .overflow_hidden()
                    .rounded_md()
                    .shadow_sm()
                    .when(focused, |mut viewport| {
                        viewport
                            .style()
                            .refine(&styles::search_focus(Default::default()));
                        viewport
                    })
                    .bg(colors.surface_1)
                    .child(self.list.clone())
                    .child(
                        div()
                            .id("count")
                            .debug_selector(|| "jump-count".into())
                            .block_mouse_except_scroll()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(HEADER_HEIGHT))
                            .flex()
                            .items_center()
                            .px_3()
                            .bg(colors.surface_1)
                            .border_b_1()
                            .border_color(colors.line)
                            .text_sm()
                            .text_color(colors.muted)
                            .child(format!("{count} contacts")),
                    ),
            )
    }
}

pub(super) fn jump(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-contact-jump", cx, |_, cx| {
        let count = Rc::new(Cell::new(100));
        let kept = Rc::new(Cell::new(None));
        let row_count = count.clone();
        let count_for_options = count.clone();
        let count_for_end = count.clone();
        let keep_row = kept.clone();
        let owner = cx.weak_entity();
        let row_owner = owner.clone();
        let app = cx.to_async();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(move || count_for_options.get()),
                estimate: Box::new(|_| 32.),
                keep: Some(Box::new(move || keep_row.get().into_iter().collect())),
                scroll_margin: f64::from(HEADER_HEIGHT),
                end_threshold: 5,
                on_end: Some(Rc::new(move || {
                    if count_for_end.get() == 300 {
                        return;
                    }
                    count_for_end.set(count_for_end.get() + 100);
                    let owner = owner.clone();
                    app.spawn(async move |cx| {
                        _ = owner.update(cx, |view: &mut Jump, cx| {
                            view.list.update(cx, |list, cx| list.refresh(cx));
                            cx.notify();
                        });
                    })
                    .detach();
                })),
                ..Default::default()
            },
            move |item, window, cx| {
                let index = item.index;
                let state = window.use_keyed_state(("jump-focus", index), cx, |window, cx| {
                    // Only the scrollport participates in Tab order. Any route to
                    // focusing a row, including accessibility, should keep it mounted.
                    let focus = cx.focus_handle();
                    let kept = kept.clone();
                    let owner = row_owner.clone();
                    let subscription = window.on_focus_in(&focus, cx, move |_, cx| {
                        if kept.replace(Some(index)) != Some(index) {
                            let _ = owner.update(cx, |view: &mut Jump, cx| {
                                view.list.update(cx, |list, cx| list.refresh(cx));
                            });
                        }
                    });
                    (focus, subscription)
                });
                let colors = crate::shared::styles::colors();
                let name = format!("{} {}", CONTACTS[index % CONTACTS.len()], index + 1);
                div()
                    .id(("contact", index))
                    .debug_selector(move || format!("jump-row-{}", index + 1))
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(row_count.get())
                    .track_focus(&state.read(cx).0)
                    .h(px(32.))
                    .pl(px(10.))
                    .pr_3()
                    .flex()
                    .items_center()
                    .text_sm()
                    .border_l_2()
                    .border_color(gpui::transparent_black())
                    .focus(move |row| row.bg(colors.tint).border_color(colors.ink))
                    .child(name)
                    .into_any_element()
            },
            cx,
        );
        Jump { count, list }
    })
}
