use super::virtualizer_names::{FIRST, LAST, TEAMS};
use crate::shared::{log, styles};
use gpui::{
    App, Context, Entity, FocusHandle, Render, ScrollHandle, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{VirtualAlign, Virtualizer, VirtualizerOptions, create_virtualizer},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Contacts,
    Logs,
    Frames,
}

const SCENES: [&str; 18] = [
    "First Light",
    "Harbor at Dawn",
    "Fish Market",
    "Train North",
    "Wheat Fields",
    "Storm",
    "Lighthouse",
    "Morning After",
    "Mountain Road",
    "Village Fair",
    "Night Swim",
    "Letters Home",
    "Desert Crossing",
    "Rooftops",
    "Snowfall",
    "Long Way Home",
    "Sunset Pier",
    "End Credits",
];
const SCENE_LENGTH: usize = 300;
const ROUTES: [&str; 5] = ["/orders", "/cart", "/invoices", "/search", "/profile"];
const NOTES: [&str; 5] = [
    "Cache warmed with 4,096 keys from the product catalog.",
    "Deployed build 7f3a2c to three regions. Health checks passed in every region after 41 seconds, and traffic moved over without dropped requests.",
    "Connected to the read replica.",
    "Nightly export finished: 18,240 rows written to the reports bucket.",
    "Scheduled 12 reminder emails for tomorrow morning.",
];
const WARNINGS: [&str; 4] = [
    "Slow query on orders took 1,840ms. Add an index on customer_id and created_at to speed up the order history page.",
    "Retrying job after a timeout talking to the payments service (attempt 2 of 5).",
    "Memory at 82% of the worker’s limit.",
    "Rate limit almost reached for the search endpoint: 940 of 1,000 requests this minute.",
];
const FAILURES: [(&str, &[&str]); 2] = [
    (
        "Could not apply discount: cannot read properties of undefined.",
        &[
            "at applyDiscount (cart/discount.ts:42:17)",
            "at checkout (cart/checkout.ts:118:9)",
            "at run (queue/worker.ts:64:5)",
        ],
    ),
    (
        "Payment request failed after 5 attempts. The order stays pending until someone retries it from the dashboard.",
        &[
            "at charge (billing/payments.ts:203:11)",
            "at settle (billing/invoice.ts:77:3)",
        ],
    ),
];

#[derive(Clone)]
enum Line {
    Heading(char),
    Contact {
        name: String,
        initials: String,
        team: &'static str,
    },
    Log(usize),
    Frame(usize),
}

fn contacts() -> Vec<Line> {
    let mut entries = Vec::new();
    let mut previous = None;
    for (row, first) in FIRST.into_iter().enumerate() {
        let initial = first.chars().next().unwrap();
        if previous != Some(initial) {
            entries.push(Line::Heading(initial));
            previous = Some(initial);
        }
        entries.extend(
            LAST.into_iter()
                .enumerate()
                .map(|(column, last)| Line::Contact {
                    name: format!("{first} {last}"),
                    initials: format!("{initial}{}", last.chars().next().unwrap()),
                    team: TEAMS[((row * LAST.len() + column) * 7) % TEAMS.len()],
                }),
        );
    }
    entries
}

fn level(index: usize) -> usize {
    if index % 37 == 19 {
        2
    } else if index % 11 == 6 {
        1
    } else {
        0
    }
}

fn logs(filter: usize) -> Vec<Line> {
    (0..5000)
        .filter(|&index| filter == 0 || level(index) == filter)
        .map(Line::Log)
        .collect()
}

fn detail(index: usize) -> (String, &'static [&'static str]) {
    match level(index) {
        2 => {
            let (message, trace) = FAILURES[index % FAILURES.len()];
            (message.to_owned(), trace)
        }
        1 => (WARNINGS[index % WARNINGS.len()].to_owned(), &[]),
        _ if index.is_multiple_of(3) => (NOTES[index % NOTES.len()].to_owned(), &[]),
        _ => (
            format!(
                "GET {}/{} 200 in {}ms",
                ROUTES[index % ROUTES.len()],
                1000 + index,
                12 + index * 17 % 180
            ),
            &[],
        ),
    }
}

impl Line {
    fn key(&self, index: usize) -> SharedString {
        match self {
            Self::Log(line) => format!("line-{line}").into(),
            _ => index.to_string().into(),
        }
    }

    fn extent(&self, wrap: bool) -> f64 {
        match self {
            Self::Heading(_) => 28.,
            Self::Contact { .. } => 48.,
            Self::Frame(_) => 104.,
            Self::Log(index) => {
                let (message, trace) = detail(*index);
                29. + trace.len() as f64 * 16.
                    + if wrap {
                        (message.len() / 57) as f64 * 17.
                    } else {
                        0.
                    }
            }
        }
    }
}

struct Workbench {
    kind: Example,
    list: Entity<Virtualizer>,
    _subscription: Subscription,
    handle: ScrollHandle,
    focus: FocusHandle,
    entries: Rc<RefCell<Vec<Line>>>,
    current: Rc<Cell<usize>>,
    wrap: Rc<Cell<bool>>,
    filter: usize,
    status: String,
}

impl Workbench {
    fn select(&mut self, index: usize, align: VirtualAlign, cx: &mut Context<Self>) {
        let entries = self.entries.borrow();
        let index = index.min(entries.len().saturating_sub(1));
        self.current.set(index);
        if let Some(entry) = entries.get(index) {
            self.status = match entry {
                Line::Contact { name, .. } => format!("Picked {name}"),
                Line::Heading(letter) => letter.to_string(),
                Line::Frame(frame) => format!("Frame {}", frame + 1),
                Line::Log(line) => format!("Line {}", line + 1),
            };
        }
        self.list
            .update(cx, |list, cx| list.scroll_to_index(index, align, cx));
        cx.notify();
    }

    fn top(&self, cx: &App) -> Option<usize> {
        let offset = -f64::from(self.handle.offset().y);
        self.list
            .read(cx)
            .items()
            .iter()
            .find(|item| item.start + item.size > offset)
            .map(|item| item.index)
    }

    fn refresh_logs(&mut self, filter: usize, wrap: bool, cx: &mut Context<Self>) {
        let anchor = self
            .top(cx)
            .and_then(|index| match self.entries.borrow().get(index) {
                Some(Line::Log(line)) => Some(*line),
                _ => None,
            });
        self.wrap.set(wrap);
        if filter != self.filter {
            self.entries.replace(logs(filter));
            self.filter = filter;
        }
        let next = anchor
            .and_then(|old| {
                self.entries
                    .borrow()
                    .iter()
                    .position(|entry| matches!(entry, Line::Log(line) if *line >= old))
            })
            .unwrap_or(0);
        self.list.update(cx, |list, cx| {
            list.reset(cx);
            list.scroll_to_index(next, VirtualAlign::Start, cx);
        });
        cx.notify();
    }

    fn letter(&mut self, value: char, cx: &mut Context<Self>) {
        let next = self
            .entries
            .borrow()
            .iter()
            .position(|line| matches!(line, Line::Heading(letter) if *letter == value));
        if let Some(index) = next {
            self.select(index, VirtualAlign::Start, cx);
        }
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let index = if self.kind == Example::Logs {
            self.top(cx).unwrap_or(0)
        } else {
            self.current.get()
        };
        let limit = self.entries.borrow().len().saturating_sub(1);
        let amount = if stroke.modifiers.shift { 10 } else { 1 };
        let next = match stroke.key.as_str() {
            "home" => 0,
            "end" => limit,
            "pageup" => index.saturating_sub(6),
            "pagedown" => (index + 6).min(limit),
            "up" | "left" => index.saturating_sub(amount),
            "down" | "right" => (index + amount).min(limit),
            "enter" if self.kind == Example::Contacts => {
                if let Some(Line::Contact { name, .. }) = self.entries.borrow().get(index) {
                    self.status = format!("Picked {name}");
                    log(self.status.clone());
                }
                index
            }
            text if self.kind == Example::Contacts
                && text.len() == 1
                && !stroke.modifiers.modified() =>
            {
                self.letter(char::from(text.as_bytes()[0]).to_ascii_uppercase(), cx);
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        let next = if self.kind == Example::Contacts && next != index {
            let rows = self.entries.borrow();
            if next > index {
                (next..=limit)
                    .find(|index| matches!(rows.get(*index), Some(Line::Contact { .. })))
                    .unwrap_or(next)
            } else {
                (0..=next)
                    .rev()
                    .find(|index| matches!(rows.get(*index), Some(Line::Contact { .. })))
                    .unwrap_or(next)
            }
        } else {
            next
        };
        self.select(next, VirtualAlign::Auto, cx);
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn frame_color(frame: usize) -> gpui::Rgba {
    let scene = frame / SCENE_LENGTH;
    let r = (36 + scene * 19) % 180 + 35;
    let g = (79 + scene * 31) % 160 + 45;
    let b = (132 + frame / 50) % 120 + 75;
    gpui::rgb(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
}

impl Render for Workbench {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.kind;
        let height = match kind {
            Example::Frames => 74.,
            Example::Contacts => 286.,
            Example::Logs => 221.,
        };
        let viewport = div()
            .id("virtual-workbench")
            .debug_selector(|| "virtual-workbench".to_owned())
            .role(gpui::Role::List)
            .aria_label(match kind {
                Example::Contacts => "Contacts",
                Example::Logs => "Output log",
                Example::Frames => "Filmstrip",
            })
            .track_focus(&self.focus)
            .tab_stop(true)
            .h(px(height))
            .w_full()
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .child(self.list.clone())
            .capture_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)));
        let mut shell = styles::stack();
        match kind {
            Example::Contacts => {
                let rail = styles::stack()
                    .w(px(24.))
                    .flex_none()
                    .gap_0()
                    .h(px(height))
                    .children(
                        self.entries
                            .borrow()
                            .iter()
                            .filter_map(|entry| match entry {
                                Line::Heading(letter) => Some(*letter),
                                _ => None,
                            })
                            .map(|letter| {
                                div()
                                    .id(("jump-letter", letter as usize))
                                    .role(gpui::Role::Button)
                                    .aria_label(format!("Jump to {letter}"))
                                    .text_size(px(10.))
                                    .line_height(px(11.))
                                    .text_center()
                                    .h(px(11.))
                                    .child(letter.to_string())
                                    .on_mouse_down(
                                        gpui::MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| this.letter(letter, cx)),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |this, event: &gpui::MouseMoveEvent, _, cx| {
                                            if event.pressed_button == Some(gpui::MouseButton::Left)
                                            {
                                                this.letter(letter, cx);
                                            }
                                        },
                                    ))
                            }),
                    );
                shell = shell.child(
                    styles::row()
                        .items_start()
                        .child(viewport.flex_1().min_w_0())
                        .child(rail),
                );
            }
            Example::Logs => {
                shell = shell
                    .child(
                        styles::row()
                            .flex_wrap()
                            .children(["All", "Warnings", "Errors"].into_iter().enumerate().map(
                                |(index, label)| {
                                    styles::button(Button::new(), self.filter == index)
                                        .aria_label(label)
                                        .child(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.refresh_logs(index, this.wrap.get(), cx)
                                        }))
                                },
                            ))
                            .child(
                                styles::button(Button::new(), self.wrap.get())
                                    .aria_label("Wrap Lines")
                                    .child("Wrap Lines")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_logs(this.filter, !this.wrap.get(), cx)
                                    })),
                            ),
                    )
                    .child(viewport);
            }
            Example::Frames => {
                let frame = self.current.get();
                let scene = frame / SCENE_LENGTH;
                shell = shell
                    .child(styles::row().flex_wrap().child(SCENES[scene]).children(
                        [(-1, "Previous scene"), (1, "Next scene")].map(|(delta, label)| {
                            styles::button(Button::new(), false)
                                .aria_label(label)
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let scene = (this.current.get() / SCENE_LENGTH)
                                        .saturating_add_signed(delta)
                                        .min(SCENES.len() - 1);
                                    this.select(scene * SCENE_LENGTH, VirtualAlign::Center, cx);
                                }))
                        }),
                    ))
                    .child(
                        div()
                            .h(px(103.))
                            .bg(frame_color(frame))
                            .rounded_md()
                            .p_2()
                            .child(format!("Frame {}", frame + 1)),
                    )
                    .child(viewport);
            }
        }
        shell.child(
            div()
                .id("virtual-workbench-status")
                .role(gpui::Role::Status)
                .aria_label(self.status.clone())
                .child(self.status.clone()),
        )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let entries = Rc::new(RefCell::new(match kind {
            Example::Contacts => contacts(),
            Example::Logs => logs(0),
            Example::Frames => (0..SCENES.len() * SCENE_LENGTH).map(Line::Frame).collect(),
        }));
        let current = Rc::new(Cell::new(if kind == Example::Contacts { 1 } else { 0 }));
        let wrap = Rc::new(Cell::new(true));
        let colors = styles::colors();
        let count = entries.clone();
        let estimates = entries.clone();
        let keys = entries.clone();
        let rows = entries.clone();
        let estimate_wrap = wrap.clone();
        let row_wrap = wrap.clone();
        let row_current = current.clone();
        let owner: gpui::WeakEntity<Workbench> = cx.weak_entity();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(move || count.borrow().len()),
                estimate: Box::new(move |index| {
                    estimates.borrow()[index].extent(estimate_wrap.get())
                }),
                key: Some(Box::new(move |index| keys.borrow()[index].key(index))),
                horizontal: kind == Example::Frames,
                ..Default::default()
            },
            move |item, _, _| {
                let index = item.index;
                let mut row = div()
                    .id(item.key.clone())
                    .role(gpui::Role::ListItem)
                    .rounded_md()
                    .when(row_current.get() == index, |row| row.bg(colors.option_fill));
                match rows.borrow()[index].clone() {
                    Line::Heading(letter) => row = row.h(px(28.)).p_1().child(letter.to_string()),
                    Line::Contact {
                        name,
                        initials,
                        team,
                    } => {
                        row = row
                            .h(px(48.))
                            .p_1()
                            .child(div().truncate().child(format!("{initials} · {name}")))
                            .child(div().text_xs().truncate().child(team))
                    }
                    Line::Frame(frame) => {
                        row = row
                            .w(px(104.))
                            .h(px(74.))
                            .p_1()
                            .child(div().h(px(38.)).rounded_md().bg(frame_color(frame)))
                            .child(div().text_xs().child(format!("{}", frame + 1)))
                    }
                    Line::Log(line) => {
                        let (message, trace) = detail(line);
                        row = row
                            .p_1()
                            .text_xs()
                            .child(div().when(!row_wrap.get(), |line| line.truncate()).child(
                                format!(
                                    "09:{:02}:{:02} · {} · {message}",
                                    line * 4 / 60 % 60,
                                    line * 4 % 60,
                                    ["Info", "Warn", "Error"][level(line)]
                                ),
                            ))
                            .children(trace.iter().map(|trace| {
                                div()
                                    .line_height(px(16.))
                                    .text_color(colors.muted)
                                    .when(!row_wrap.get(), |line| line.truncate())
                                    .child(*trace)
                            }));
                    }
                }
                row.when(kind != Example::Logs, |row| {
                    let owner = owner.clone();
                    row.on_click(move |_, _, cx| {
                        let _ =
                            owner.update(cx, |this, cx| this.select(index, VirtualAlign::Auto, cx));
                    })
                })
                .into_any_element()
            },
            cx,
        );
        let handle = ScrollHandle::new();
        list.update(cx, |list, cx| list.connect(handle.clone(), cx));
        let view = cx.weak_entity();
        let subscription = Virtualizer::subscribe(
            &list,
            move |cx| {
                let _ = view.update(cx, |_, cx| cx.notify());
            },
            cx,
        );
        Workbench {
            kind,
            list,
            _subscription: subscription,
            handle,
            focus: cx.focus_handle().tab_stop(true),
            entries,
            current,
            wrap,
            filter: 0,
            status: String::new(),
        }
    })
}
