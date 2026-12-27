// Adapted from UI SDK's grid-focus-month example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    Render, Role, Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    date::{
        DateTimeFormatOptions, ISODate, MonthFormat, NameWidth, NumericFormat, WeekdayWidth,
        add_days, add_months, date_parts, days_between, format_date, is_same_month, start_of_month,
        start_of_week, weekday_names,
    },
    focus::{
        GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
        create_grid_focus,
    },
    kernel::InputEvent,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const EVENTS: [(&str, &str); 10] = [
    ("2026-05-16", "Game night"),
    ("2026-05-28", "Dentist"),
    ("2026-06-03", "Book club"),
    ("2026-06-09", "Haircut"),
    ("2026-06-13", "Picnic"),
    ("2026-06-18", "Recital"),
    ("2026-06-24", "Vet visit"),
    ("2026-06-27", "Road trip"),
    ("2026-07-04", "Fireworks"),
    ("2026-07-15", "Camping"),
];
const LOCALE: Option<&str> = Some("en-US");
const WEEK_START: u32 = 0;
const ROWS: usize = 6;
const COLS: usize = 7;

fn event_for(date: &str) -> Option<&'static str> {
    EVENTS
        .iter()
        .find(|(day, _)| *day == date)
        .map(|(_, event)| *event)
}

fn date_at(month: &str, cell: GridCell) -> ISODate {
    add_days(
        &start_of_week(month, WEEK_START),
        (cell.row * COLS + cell.col) as i64,
    )
}

fn cell_of(date: &str) -> GridCell {
    let days = days_between(&start_of_week(&start_of_month(date), WEEK_START), date) as usize;
    GridCell::new(days / COLS, days % COLS)
}

fn day_name(date: &str) -> String {
    format_date(
        date,
        LOCALE,
        Some(DateTimeFormatOptions {
            weekday: Some(NameWidth::Long),
            month: Some(MonthFormat::Long),
            day: Some(NumericFormat::Numeric),
            ..Default::default()
        }),
    )
}

struct Month {
    month: Rc<RefCell<ISODate>>,
    active: Rc<Cell<Option<GridCell>>>,
    picked: ISODate,
    focus: GridFocus,
    handles: Vec<(FocusHandle, Subscription)>,
    weekdays: Vec<String>,
}

impl Month {
    fn show(&mut self, date: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.month.replace(start_of_month(date));
        self.focus
            .focus(cell_of(date), GridFocusMove::default(), window, cx);
        cx.notify();
    }

    fn turn(&mut self, by: i64, cx: &mut Context<Self>) {
        let month = self.month.borrow();
        let next = add_months(&month, by);
        if let Some(active) = self.active.get() {
            self.active
                .set(Some(cell_of(&add_months(&date_at(&month, active), by))));
        }
        drop(month);
        self.month.replace(next);
        cx.notify();
    }

    fn pick(&mut self, date: ISODate, window: &mut Window, cx: &mut Context<Self>) {
        self.show(&date, window, cx);
        self.picked = date;
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cell) = window
            .focused(cx)
            .and_then(|handle| self.focus.place_of(&handle))
        else {
            return;
        };
        if window.default_prevented() {
            return;
        }
        let date = date_at(&self.month.borrow(), cell);
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if matches!(key, "enter" | "space") {
            self.pick(date, window, cx);
        } else {
            let next = if modifiers.alt || modifiers.control || modifiers.platform {
                None
            } else {
                match key {
                    "up" => Some(add_days(&date, -7)),
                    "down" => Some(add_days(&date, 7)),
                    "left" => Some(add_days(&date, -1)),
                    "right" => Some(add_days(&date, 1)),
                    "pageup" => Some(add_months(&date, -1)),
                    "pagedown" => Some(add_months(&date, 1)),
                    _ => None,
                }
            };
            if let Some(next) = next {
                self.show(&next, window, cx);
            } else if !self.focus.keydown(event, false, window, cx) {
                return;
            } else {
                cx.notify();
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn turn_button(
        cx: &mut Context<Self>,
        label: &'static str,
        by: i64,
    ) -> impl IntoElement + use<> {
        let path = if by < 0 {
            "m15 18-6-6 6-6"
        } else {
            "m9 18 6-6-6-6"
        };
        div().id(label).debug_selector(move || label.into()).child(
            styles::button(Button::new(), false)
                .id(label)
                .aria_label(label)
                .size(px(30.))
                .child(styles::Icon(path, 14.))
                .on_click(cx.listener(move |this, _, _, cx| this.turn(by, cx))),
        )
    }

    fn day(
        &self,
        cell: GridCell,
        tab_stop: Option<GridCell>,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let month = self.month.borrow();
        let date = date_at(&month, cell);
        let outside = !is_same_month(&date, &month);
        let event = event_for(&date);
        let name = day_name(&date);
        let label = event.map_or_else(|| name.clone(), |event| format!("{name}, {event}"));
        let selected = self.picked == date;
        let tab = tab_stop == Some(cell) && !outside;
        let handle = self.handles[cell.row * COLS + cell.col]
            .0
            .clone()
            .tab_stop(tab);
        let debug = date.clone();
        let number = date_parts(date.as_str()).expect("valid calendar date").day;

        div()
            .id(("month-day", cell.row * COLS + cell.col))
            .debug_selector(move || debug)
            .role(Role::Cell)
            .aria_label(label)
            .aria_selected(selected)
            .track_focus(&handle)
            .tab_stop(tab)
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h(px(44.))
            .gap(px(2.))
            .py_1()
            .text_sm()
            .line_height(px(16.))
            .border_1()
            .border_color(colors.line)
            .when_else(narrow, |day| day.items_center(), |day| day.px(px(6.)))
            .when(outside, |day| day.text_color(colors.muted))
            .when(selected, |day| {
                day.bg(colors.tint)
                    .border_color(colors.ink)
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .hover(move |style| style.bg(colors.tint))
            .focus_visible(move |style| style.border_2().border_color(colors.ink))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    this.focus.pointer_down(window, cx);
                    if this.focus.focus(
                        cell,
                        GridFocusMove {
                            reason: GridFocusReason::ItemPress,
                            event: Some(InputEvent::MouseDown(event.clone())),
                            ..Default::default()
                        },
                        window,
                        cx,
                    ) {
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(move |this, click, window, cx| {
                if !matches!(click, gpui::ClickEvent::Keyboard(_)) {
                    this.pick(date.clone(), window, cx);
                }
            }))
            .child(number.to_string())
            .when_some(event, |day, event| {
                day.child(if narrow {
                    div().size(px(6.)).rounded_full().bg(if outside {
                        colors.muted
                    } else {
                        colors.ink
                    })
                } else {
                    div()
                        .px_1()
                        .bg(colors.tint)
                        .text_size(px(11.))
                        .truncate()
                        .child(event)
                })
            })
    }
}

impl Render for Month {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let title = format_date(
            &self.month.borrow(),
            LOCALE,
            Some(DateTimeFormatOptions {
                month: Some(MonthFormat::Long),
                year: Some(NumericFormat::Numeric),
                ..Default::default()
            }),
        );
        let picked = day_name(&self.picked);
        let plan = event_for(&self.picked).unwrap_or("Nothing planned");
        let narrow = window.viewport_size().width < px(480.);
        let tab_stop = self.focus.tab_stop();
        styles::stack()
            .child(
                styles::row()
                    .child(
                        div()
                            .id("month-title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node().set_live(gpui::accesskit::Live::Polite)
                            })
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.clone()),
                    )
                    .child(Self::turn_button(cx, "Previous month", -1))
                    .child(Self::turn_button(cx, "Next month", 1)),
            )
            .child(
                div()
                    .id("month-grid")
                    .debug_selector(|| "month-grid".into())
                    .role(Role::Grid)
                    .aria_label(title)
                    .flex()
                    .flex_col()
                    .bg(colors.surface_1)
                    .on_key_down(cx.listener(Self::keydown))
                    .child(
                        div().id("weekdays").role(Role::Row).flex().children(
                            self.weekdays
                                .iter()
                                .cloned()
                                .enumerate()
                                .map(|(col, name)| {
                                    div()
                                        .id(("weekday", col))
                                        .role(Role::ColumnHeader)
                                        .aria_label(name.clone())
                                        .flex_1()
                                        .min_w_0()
                                        .py_1()
                                        .bg(colors.tint)
                                        .text_xs()
                                        .text_color(colors.muted)
                                        .when_else(
                                            narrow,
                                            |heading| heading.text_center(),
                                            |heading| heading.px(px(6.)),
                                        )
                                        .child(name)
                                }),
                        ),
                    )
                    .children((0..ROWS).map(|row| {
                        div()
                            .id(("month-week", row))
                            .role(Role::Row)
                            .flex()
                            .children(
                                (0..COLS).map(|col| {
                                    self.day(GridCell::new(row, col), tab_stop, narrow, cx)
                                }),
                            )
                    })),
            )
            .child(
                styles::row()
                    .id("month-agenda")
                    .debug_selector(|| "month-agenda".into())
                    .role(Role::Status)
                    .aria_label(format!("{picked}, {plan}"))
                    .flex_wrap()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(picked))
                    .child(styles::hint().child(plan)),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let month = Rc::new(RefCell::new(String::from("2026-06-01")));
        let picked: ISODate = "2026-06-13".into();
        let active = Rc::new(Cell::new(Some(cell_of(&picked))));
        let read = active.clone();
        let write = active.clone();
        let shown = Rc::clone(&month);
        let focus = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || read.get()),
                set: Rc::new(move |cell| write.set(cell)),
            },
            rows: Rc::new(|| ROWS),
            cols: Rc::new(|| COLS),
            disabled: Some(Rc::new(move |cell| {
                let month = shown.borrow();
                !is_same_month(&date_at(&month, cell), &month)
            })),
            page_size: None,
            reveal: None,
            on_move: None,
        });
        let handles = (0..ROWS * COLS)
            .map(|index| {
                let handle = cx.focus_handle();
                let binding = focus.bind(
                    handle.clone(),
                    GridCell::new(index / COLS, index % COLS),
                    window,
                );
                (handle, binding)
            })
            .collect();
        Month {
            month,
            active,
            picked,
            focus,
            handles,
            weekdays: weekday_names(LOCALE, WeekdayWidth::Short, WEEK_START),
        }
    })
}
