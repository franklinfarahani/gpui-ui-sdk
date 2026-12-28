// Adapted from UI SDK's virtualizer-logs example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, Render, Role, ScrollHandle, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    label::Label,
    lists::{VirtualAlign, Virtualizer, VirtualizerOptions, create_virtualizer},
    segmented_control::{SegmentedControl, SegmentedControlIndicator, SegmentedControlItem},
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
    "Memory at 82% of the worker's limit.",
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

const FILTERS: [(&str, &str); 3] = [("all", "All"), ("warn", "Warnings"), ("error", "Errors")];
const HEADER: f32 = 28.;

fn timestamp(index: usize) -> String {
    let seconds = index * 4 + index % 3;
    format!(
        "{:02}:{:02}:{:02}",
        9 + seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

struct ServerLog {
    list: Entity<Virtualizer>,
    handle: ScrollHandle,
    focus: FocusHandle,
    entries: Rc<RefCell<Vec<usize>>>,
    wrap: Rc<Cell<bool>>,
    filter: usize,
}

impl ServerLog {
    fn filter(&mut self, filter: usize, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.entries.replace(logs(filter));
        self.list.update(cx, |list, cx| {
            list.refresh(cx);
            list.scroll_to_index(0, VirtualAlign::Start, cx);
        });
        cx.notify();
    }

    fn set_wrap(&mut self, wrap: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.wrap.replace(wrap) == wrap {
            return;
        }
        let top = -f64::from(self.handle.offset().y);
        let first = self.list.update(cx, |list, cx| {
            // Item starts and the offset both exclude the sticky header.
            let first = list
                .items()
                .iter()
                .find(|item| item.start + item.size > top)
                .map(|item| item.index);
            list.reset(cx);
            first
        });
        if let Some(index) = first {
            // Wait for the new heights above the anchor before aligning the row.
            let owner = cx.weak_entity();
            let filter = self.filter;
            window.on_next_frame(move |_, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.filter == filter && this.wrap.get() == wrap {
                        this.list.update(cx, |list, cx| {
                            list.scroll_to_index(index, VirtualAlign::Start, cx)
                        });
                    }
                });
            });
        }
        cx.notify();
    }

    fn controls(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let update = owner.clone();
        let app = cx.to_async();
        let colors = styles::colors();
        let filters = SegmentedControl::new()
            .aria_label("Show")
            .value(Some(FILTERS[self.filter].0))
            .on_value_change(move |value, _| {
                let Some(filter) = FILTERS
                    .iter()
                    .position(|(key, _)| Some(*key) == value.as_deref())
                else {
                    return;
                };
                let update = update.clone();
                app.spawn(async move |cx| {
                    let _ = update.update(cx, |this, cx| this.filter(filter, cx));
                })
                .detach();
            })
            .relative()
            .flex()
            .gap_1()
            .p_1()
            .rounded_md()
            .bg(colors.tint)
            .child(
                SegmentedControlIndicator::new()
                    .rounded_sm()
                    .bg(colors.surface_1),
            )
            .children(FILTERS.map(|(value, label)| {
                SegmentedControlItem::new(value)
                    .rounded_sm()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .with_state(move |item, state| {
                        item.when(state.checked, |item| {
                            item.bg(colors.surface_1)
                                .font_weight(gpui::FontWeight::MEDIUM)
                        })
                    })
                    .focus_visible(move |style| styles::search_focus(style.bg(colors.surface_1)))
                    .child(label)
            }));
        let wrap = Label::new()
            .map(styles::check_label)
            .child(
                Checkbox::new()
                    .aria_label("Wrap Lines")
                    .checked(self.wrap.get())
                    .map(styles::checkbox)
                    .on_checked_change(move |checked, _, window, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.set_wrap(*checked == true.into(), window, cx)
                        });
                    })
                    .child(
                        CheckboxIndicator::new()
                            .map(styles::checkbox_indicator)
                            .child(styles::check_icon()),
                    ),
            )
            .child("Wrap Lines");
        styles::row()
            .flex_wrap()
            .justify_center()
            .child(filters)
            .child(wrap)
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut offset = self.handle.offset();
        let page = self.handle.bounds().size.height;
        let bottom = -self.handle.max_offset().y;
        offset.y = match event.keystroke.key.as_str() {
            "home" => px(0.),
            "end" => bottom,
            "up" => offset.y + px(40.),
            "down" => offset.y - px(40.),
            "pageup" => offset.y + page,
            "pagedown" => offset.y - page,
            _ => return,
        }
        .clamp(bottom, px(0.));
        self.handle.set_offset(offset);
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

fn columns(narrow: bool, time: impl IntoElement, level: impl IntoElement) -> Div {
    div()
        .flex()
        .gap_2()
        .px_3()
        .w_full()
        .text_xs()
        .line_height(px(16.))
        .when(!narrow, |row| {
            row.child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .text_color(styles::colors().muted)
                    .child(time),
            )
        })
        .child(
            div()
                .w(px(if narrow { 40. } else { 44. }))
                .flex_none()
                .child(level),
        )
}

impl Render for ServerLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let header = columns(window.viewport_size().width < px(360.), "Time", "Level")
            .debug_selector(|| "log-header".into())
            .absolute()
            .top_0()
            .left_0()
            .h(px(HEADER))
            .items_center()
            .border_b_1()
            .border_color(colors.line_faint)
            .text_color(colors.muted)
            .bg(colors.surface_1)
            .child("Message");
        styles::stack().child(self.controls(cx)).child(
            div()
                .id("virtual-workbench")
                .debug_selector(|| "virtual-workbench".into())
                .role(Role::Region)
                .aria_label("Server log")
                .track_focus(&self.focus)
                .tab_stop(true)
                .focus_visible(styles::search_focus)
                .relative()
                .w_full()
                .h(px(300.))
                .rounded_md()
                .bg(colors.surface_1)
                .overflow_hidden()
                .on_key_down(cx.listener(Self::key))
                .child(
                    div()
                        .id("log-lines")
                        .role(Role::List)
                        .aria_label("Log lines")
                        .size_full()
                        .child(self.list.clone()),
                )
                .child(header),
        )
    }
}

fn row(line: usize, index: usize, count: usize, wrap: bool, narrow: bool) -> impl IntoElement {
    let colors = styles::colors();
    let time = timestamp(line);
    let (message, trace) = detail(line);
    let severity = level(line);
    let name = ["Info", "Warn", "Error"][severity];
    let warning = if colors.paper.r > 0.5 {
        gpui::rgb(0x995500)
    } else {
        gpui::rgb(0xffc06a)
    };
    let accent = [colors.muted, warning, colors.danger][severity];
    let label = format!("{time} {name} {message}");
    let level = div()
        .text_color(accent)
        .when(severity > 0, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
        .child(name);
    columns(narrow, time, level)
        .id(("log-line", line))
        .debug_selector(move || format!("log-line-{line}"))
        .role(Role::ListItem)
        .aria_label(label)
        .aria_position_in_set(index + 1)
        .aria_size_of_set(count)
        .font_family(crate::shared::MONO_FONT)
        .py(px(6.))
        .border_b_1()
        .border_color(colors.line_faint)
        .when(severity > 0, |d| d.bg(accent.opacity(0.09)))
        .when(wrap && !trace.is_empty(), |d| {
            d.aria_description(trace.join("\n"))
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().when(!wrap, |d| d.truncate()).child(message))
                .when(wrap, |d| {
                    d.children(
                        trace
                            .iter()
                            .map(|line| div().pl_3().text_color(colors.muted).child(*line)),
                    )
                }),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let entries = Rc::new(RefCell::new(logs(0)));
        let wrap = Rc::new(Cell::new(true));
        let count = entries.clone();
        let estimates = entries.clone();
        let keys = entries.clone();
        let rows = entries.clone();
        let estimate_wrap = wrap.clone();
        let row_wrap = wrap.clone();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(move || count.borrow().len()),
                estimate: Box::new(move |index| {
                    let line = estimates.borrow()[index];
                    let traces = if estimate_wrap.get() && level(line) == 2 {
                        FAILURES[line % FAILURES.len()].1.len()
                    } else {
                        0
                    };
                    29. + 16. * traces as f64
                }),
                key: Some(Box::new(move |index| {
                    format!("line-{}", keys.borrow()[index]).into()
                })),
                overscan: 6,
                scroll_margin: f64::from(HEADER),
                ..Default::default()
            },
            move |item, window, _| {
                let rows = rows.borrow();
                row(
                    rows[item.index],
                    item.index,
                    rows.len(),
                    row_wrap.get(),
                    window.viewport_size().width < px(360.),
                )
                .into_any_element()
            },
            cx,
        );
        let _ = list.read(cx).focus_handle(cx).tab_stop(false);
        let handle = ScrollHandle::new();
        list.update(cx, |list, cx| list.connect(handle.clone(), cx));
        ServerLog {
            list,
            handle,
            focus: cx.focus_handle().tab_stop(true),
            entries,
            wrap,
            filter: 0,
        }
    })
}
