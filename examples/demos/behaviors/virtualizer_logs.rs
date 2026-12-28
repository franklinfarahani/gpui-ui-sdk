// Adapted from UI SDK's virtualizer-logs example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Render, ScrollHandle, Subscription, Window, div, prelude::*,
    px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{VirtualAlign, Virtualizer, VirtualizerOptions, create_virtualizer},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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

fn level(index: usize) -> usize {
    if index % 37 == 19 {
        2
    } else if index % 11 == 6 {
        1
    } else {
        0
    }
}

fn logs(filter: usize) -> Vec<usize> {
    (0..5000)
        .filter(|&index| filter == 0 || level(index) == filter)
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

fn extent(index: usize, wrap: bool) -> f64 {
    let (message, trace) = detail(index);
    let wrapped = if wrap {
        (message.len() / 57) as f64 * 17.
    } else {
        0.
    };
    29. + trace.len() as f64 * 16. + wrapped
}

struct ServerLog {
    list: Entity<Virtualizer>,
    _subscription: Subscription,
    handle: ScrollHandle,
    focus: FocusHandle,
    entries: Rc<RefCell<Vec<usize>>>,
    current: Rc<Cell<usize>>,
    wrap: Rc<Cell<bool>>,
    filter: usize,
    status: String,
}

impl ServerLog {
    fn select(&mut self, index: usize, align: VirtualAlign, cx: &mut Context<Self>) {
        let entries = self.entries.borrow();
        let index = index.min(entries.len().saturating_sub(1));
        self.current.set(index);
        if let Some(line) = entries.get(index) {
            self.status = format!("Line {}", line + 1);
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
            .and_then(|index| self.entries.borrow().get(index).copied());
        self.wrap.set(wrap);
        if filter != self.filter {
            self.entries.replace(logs(filter));
            self.filter = filter;
        }
        let next = anchor
            .and_then(|old| self.entries.borrow().iter().position(|&line| line >= old))
            .unwrap_or(0);
        self.list.update(cx, |list, cx| {
            list.reset(cx);
            list.scroll_to_index(next, VirtualAlign::Start, cx);
        });
        cx.notify();
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let index = self.top(cx).unwrap_or(0);
        let limit = self.entries.borrow().len().saturating_sub(1);
        let amount = if stroke.modifiers.shift { 10 } else { 1 };
        let next = match stroke.key.as_str() {
            "home" => 0,
            "end" => limit,
            "pageup" => index.saturating_sub(6),
            "pagedown" => (index + 6).min(limit),
            "up" | "left" => index.saturating_sub(amount),
            "down" | "right" => (index + amount).min(limit),
            _ => return,
        };
        self.select(next, VirtualAlign::Auto, cx);
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl Render for ServerLog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let viewport = div()
            .id("virtual-workbench")
            .debug_selector(|| "virtual-workbench".to_owned())
            .role(gpui::Role::List)
            .aria_label("Output log")
            .track_focus(&self.focus)
            .tab_stop(true)
            .h(px(221.))
            .w_full()
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .child(self.list.clone())
            .capture_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)));
        styles::stack()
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
            .child(viewport)
            .child(
                div()
                    .id("virtual-workbench-status")
                    .role(gpui::Role::Status)
                    .aria_label(self.status.clone())
                    .child(self.status.clone()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let entries = Rc::new(RefCell::new(logs(0)));
        let current = Rc::new(Cell::new(0));
        let wrap = Rc::new(Cell::new(true));
        let colors = styles::colors();
        let count = entries.clone();
        let estimates = entries.clone();
        let keys = entries.clone();
        let rows = entries.clone();
        let estimate_wrap = wrap.clone();
        let row_wrap = wrap.clone();
        let row_current = current.clone();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(move || count.borrow().len()),
                estimate: Box::new(move |index| {
                    extent(estimates.borrow()[index], estimate_wrap.get())
                }),
                key: Some(Box::new(move |index| {
                    format!("line-{}", keys.borrow()[index]).into()
                })),
                ..Default::default()
            },
            move |item, _, _| {
                let index = item.index;
                let line = rows.borrow()[index];
                let (message, trace) = detail(line);
                div()
                    .id(item.key.clone())
                    .role(gpui::Role::ListItem)
                    .rounded_md()
                    .when(row_current.get() == index, |row| row.bg(colors.option_fill))
                    .p_1()
                    .text_xs()
                    .child(
                        div()
                            .when(!row_wrap.get(), |line| line.truncate())
                            .child(format!(
                                "09:{:02}:{:02} · {} · {message}",
                                line * 4 / 60 % 60,
                                line * 4 % 60,
                                ["Info", "Warn", "Error"][level(line)]
                            )),
                    )
                    .children(trace.iter().map(|trace| {
                        div()
                            .line_height(px(16.))
                            .text_color(colors.muted)
                            .when(!row_wrap.get(), |line| line.truncate())
                            .child(*trace)
                    }))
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
        ServerLog {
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
