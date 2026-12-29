use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Div, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    calendar::{
        Calendar, CalendarController, CalendarDay, CalendarDayState, CalendarGrid, CalendarHeading,
        CalendarMode, CalendarMonthSelect, CalendarNext, CalendarOptions, CalendarPageBy,
        CalendarPrevious, CalendarSelectState, CalendarValue, CalendarWeek, CalendarWeekday,
        CalendarWeekdays, CalendarYearSelect, DateMatcher, create_calendar_controller,
    },
    date::{NameWidth, WeekdayWidth, date_parts, today_date},
    select::{Select, SelectContent, SelectItem, SelectTrigger},
};
use std::{cell::RefCell, rc::Rc};

const DAY: &str = "2026-10-16";
const EXAMPLES: &[(&str, Example)] = &[
    ("basic", |_, _| standard(selected()).into_any_element()),
    ("controlled", |window, cx| controlled(false, window, cx)),
    ("controller", |window, cx| shortcuts(false, window, cx)),
    ("custom-day", |_, _| {
        render(
            Calendar::with_options(selected()).today(DAY),
            1,
            true,
            false,
            None,
        )
        .into_any_element()
    }),
    ("custom-grid", |_, _| custom_grid().into_any_element()),
    ("custom-select", |window, cx| selectors(true, window, cx)),
    ("disabled", |_, _| {
        standard(CalendarOptions {
            disabled: true,
            ..selected()
        })
        .into_any_element()
    }),
    ("fixed-weeks", |_, _| {
        standard(CalendarOptions {
            default_month: Some("2026-02".into()),
            fixed_weeks: true,
            show_outside_days: false,
            ..Default::default()
        })
        .into_any_element()
    }),
    ("formats", |window, _| {
        responsive_two_months(
            CalendarOptions {
                weekday_format: Some(WeekdayWidth::TwoLetter),
                ..two_months()
            },
            window,
        )
        .into_any_element()
    }),
    ("locale", |_, _| {
        standard(CalendarOptions {
            locale: Some("de-DE".into()),
            week_starts_on: Some(1),
            weekday_format: Some(WeekdayWidth::Narrow),
            ..selected()
        })
        .into_any_element()
    }),
    ("min-max", |_, _| {
        standard(CalendarOptions {
            min: Some("2026-10-05".into()),
            max: Some("2026-11-20".into()),
            ..selected()
        })
        .into_any_element()
    }),
    ("month-year-select", |window, cx| {
        selectors(false, window, cx)
    }),
    ("multiple", |window, cx| controlled(true, window, cx)),
    ("presets", |window, cx| shortcuts(true, window, cx)),
    ("range-limits", |_, _| {
        standard(CalendarOptions {
            mode: CalendarMode::Range,
            min_days: Some(3),
            max_days: Some(8),
            unavailable: Rc::new(vec![DateMatcher::Range {
                from: time::Date::from_calendar_date(2026, time::Month::October, 17).unwrap(),
                to: time::Date::from_calendar_date(2026, time::Month::October, 18).unwrap(),
            }]),
            allow_unavailable: true,
            ..Default::default()
        })
        .into_any_element()
    }),
    ("range-progress", |_, _| {
        let calendar = Calendar::new()
            .mode(CalendarMode::Range)
            .on_anchor_change(|anchor, _| {
                log(anchor.map_or_else(
                    || "Range finished".into(),
                    |day| format!("Started on {day}"),
                ))
            })
            .on_focused_change(|day, _| log(format!("Focus on {day}")));
        render(calendar, 1, false, false, None).into_any_element()
    }),
    ("range", |window, _| {
        responsive_two_months(
            CalendarOptions {
                mode: CalendarMode::Range,
                months: Some(2),
                month_format: Some(NameWidth::Short),
                default_value: Some(range("2026-10-12", DAY)),
                ..Default::default()
            },
            window,
        )
        .into_any_element()
    }),
    ("read-only", |_, _| {
        standard(CalendarOptions {
            read_only: true,
            ..selected()
        })
        .into_any_element()
    }),
    ("rtl", |_, _| {
        let calendar = Calendar::with_options(selected()).locale("ar");
        render(calendar, 1, false, true, None).into_any_element()
    }),
    ("time-zone", |_, _| {
        styles::stack()
            .child(standard(CalendarOptions {
                time_zone: Some("Pacific/Kiritimati".into()),
                ..Default::default()
            }))
            .child(styles::hint().child(
                "Today is marked as it is in Kiritimati, the first place to see each new day.",
            ))
            .into_any_element()
    }),
    ("two-months", |window, _| {
        responsive_two_months(two_months(), window).into_any_element()
    }),
    ("unavailable", |_, _| {
        standard(CalendarOptions {
            unavailable: Rc::new(vec![
                DateMatcher::Range {
                    from: time::Date::from_calendar_date(2026, time::Month::October, 20).unwrap(),
                    to: time::Date::from_calendar_date(2026, time::Month::October, 23).unwrap(),
                },
                DateMatcher::Predicate(Box::new(|day| {
                    matches!(day.weekday().number_days_from_sunday(), 0 | 6)
                })),
            ]),
            ..Default::default()
        })
        .into_any_element()
    }),
];

pub(crate) fn names() -> Vec<String> {
    EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
}

pub(crate) fn example(name: &str) -> Option<Example> {
    EXAMPLES
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, example)| *example)
}

fn selected() -> CalendarOptions {
    CalendarOptions {
        default_value: Some(single(DAY)),
        ..Default::default()
    }
}

fn two_months() -> CalendarOptions {
    CalendarOptions {
        months: Some(2),
        page_by: CalendarPageBy::Page,
        month_format: Some(NameWidth::Short),
        ..selected()
    }
}

fn single(date: &str) -> CalendarValue {
    CalendarValue::Single(Some(date.into()))
}

fn range(start: &str, end: &str) -> CalendarValue {
    CalendarValue::Range(Some([start.into(), end.into()]))
}

const DAY_WIDTH: f32 = 37.;
const MONTH_GAP: f32 = 16.;
pub(crate) const TWO_MONTH_WIDTH: f32 = 14. * DAY_WIDTH + MONTH_GAP;

fn responsive_two_months(options: CalendarOptions, window: &Window) -> Calendar {
    render_months(
        Calendar::with_options(options),
        2,
        false,
        false,
        None,
        window.viewport_size().width < px(TWO_MONTH_WIDTH),
    )
}

pub(crate) fn standard(options: CalendarOptions) -> Calendar {
    let count = options.months.unwrap_or(1);
    render(Calendar::with_options(options), count, false, false, None)
}

fn render(
    calendar: Calendar,
    count: usize,
    prices: bool,
    rtl: bool,
    selectors: Option<Div>,
) -> Calendar {
    render_months(calendar, count, prices, rtl, selectors, false)
}

fn render_months(
    calendar: Calendar,
    count: usize,
    prices: bool,
    rtl: bool,
    selectors: Option<Div>,
    stack_months: bool,
) -> Calendar {
    let nav = styles::row()
        .justify_between()
        .child(
            CalendarPrevious::new()
                .px(px(8.))
                .child(if rtl { "›" } else { "‹" }),
        )
        .child(
            CalendarHeading::new().with_state(|heading, state| heading.child(state.label.clone())),
        )
        .child(
            CalendarNext::new()
                .px(px(8.))
                .child(if rtl { "‹" } else { "›" }),
        );
    calendar
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(nav)
        .children(selectors)
        .child(
            styles::row()
                .gap(px(MONTH_GAP))
                .when(stack_months, |months| months.flex_col().items_center())
                .when(!stack_months, |months| months.items_start())
                .children((0..count).map(|offset| {
                    CalendarGrid::new(offset).with_state(move |grid, state| {
                        let row = |root: CalendarWeek| {
                            root.flex().when(rtl, |row| row.flex_row_reverse())
                        };
                        grid.flex()
                            .flex_col()
                            .child(
                                CalendarWeekdays::new()
                                    .flex()
                                    .when(rtl, |row| row.flex_row_reverse())
                                    .children((0..7).map(|index| {
                                        CalendarWeekday::new(index)
                                            .w(px(DAY_WIDTH))
                                            .text_center()
                                            .with_state(move |part, state| {
                                                part.when(
                                                    prices && !matches!(state.weekday, 0 | 6),
                                                    |part| part.text_color(styles::colors().muted),
                                                )
                                                .child(state.label.clone())
                                            })
                                    })),
                            )
                            .children(state.weeks.iter().map(|week| {
                                row(CalendarWeek::new()).children(week.iter().map(|cell| {
                                    if cell.hidden {
                                        div()
                                            .w(px(DAY_WIDTH))
                                            .h(day_height(prices))
                                            .into_any_element()
                                    } else {
                                        day(cell.date.clone(), offset, prices).into_any_element()
                                    }
                                }))
                            }))
                    })
                })),
        )
}

fn custom_grid() -> Calendar {
    Calendar::with_options(selected())
        .week_starts_on(1)
        .flex()
        .flex_col()
        .child(
            styles::row()
                .child(CalendarPrevious::new().child("‹"))
                .child(
                    CalendarHeading::new()
                        .with_state(|part, state| part.child(state.label.clone())),
                )
                .child(CalendarNext::new().child("›")),
        )
        .child(CalendarGrid::new(0).with_state(|part, state| {
            part.flex()
                .flex_col()
                .child(
                    CalendarWeekdays::new()
                        .flex()
                        .child(
                            div()
                                .id("calendar-week-column")
                                .role(gpui::Role::ColumnHeader)
                                .aria_label("Week")
                                .w(px(37.))
                                .child("Wk"),
                        )
                        .children(state.weekdays.iter().enumerate().map(|(index, _)| {
                            CalendarWeekday::new(index)
                                .w(px(37.))
                                .text_center()
                                .with_state(|part, state| part.child(state.label.clone()))
                        })),
                )
                .children(state.weeks.iter().map(|week| {
                    let date = date_parts(week[0].date.as_str()).and_then(|parts| {
                        let month = time::Month::try_from(parts.month as u8).ok()?;
                        time::Date::from_calendar_date(parts.year, month, parts.day as u8).ok()
                    });
                    CalendarWeek::new()
                        .flex()
                        .child(
                            styles::hint()
                                .id(week[0].date.clone())
                                .role(gpui::Role::RowHeader)
                                .w(px(37.))
                                .child(
                                    date.map_or_else(String::new, |date| {
                                        date.iso_week().to_string()
                                    }),
                                ),
                        )
                        .children(week.iter().map(|cell| {
                            if cell.hidden {
                                div().size(px(37.)).into_any_element()
                            } else {
                                day(cell.date.clone(), 0, false).into_any_element()
                            }
                        }))
                }))
        }))
}

pub(super) fn style_day(day: CalendarDay, state: &CalendarDayState) -> CalendarDay {
    let colors = styles::colors();
    day.when(state.today, |day| day.border_1().border_color(colors.line))
        .when(state.in_range, |day| day.bg(colors.tint))
        .when(state.range_start || state.range_end, |day| {
            day.bg(colors.line_faint)
                .font_weight(gpui::FontWeight::SEMIBOLD)
        })
        .when(state.selected && !state.in_range, |day| {
            day.bg(colors.tint).border_1().border_color(colors.ink)
        })
        .when(state.disabled || state.outside, |day| day.opacity(0.55))
        .when(state.unavailable, |day| {
            day.text_color(colors.muted).line_through()
        })
        .focus_visible(move |day| day.border_1().border_color(colors.ink))
}

fn day(date: String, offset: usize, prices: bool) -> CalendarDay {
    CalendarDay::new(date, offset)
        .w(px(DAY_WIDTH))
        .h(day_height(prices))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .rounded_sm()
        .with_state(move |part, state| {
            style_day(part, state).child(state.label.clone()).when(
                prices && !state.outside && !state.disabled,
                |part| {
                    let day = state.date[8..].parse::<u32>().unwrap_or_default();
                    part.child(styles::hint().child(format!("${}", 80 + day * 7 % 5 * 10)))
                },
            )
        })
}
fn day_height(prices: bool) -> gpui::Pixels {
    px(if prices { 44. } else { DAY_WIDTH })
}

fn controlled(multiple: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let value = window
        .use_keyed_state("calendar-demo-value", cx, |_, _| {
            Rc::new(RefCell::new(if multiple {
                CalendarValue::Multiple(["2026-10-07", DAY, "2026-10-26"].map(str::to_owned).into())
            } else {
                single(DAY)
            }))
        })
        .read(cx)
        .clone();
    let held = value.borrow().clone();
    let calendar = Calendar::new()
        .mode(if multiple {
            CalendarMode::Multiple
        } else {
            CalendarMode::Single
        })
        .value(held)
        .on_value_change(move |next, details| {
            if !multiple {
                let day = match &next {
                    CalendarValue::Single(Some(day)) => day.as_str(),
                    _ => "",
                };
                log(format!("Selected {day} ({:?})", details.reason));
            }
            value.replace(next);
        });
    let calendar = if multiple {
        calendar
    } else {
        let month = window
            .use_keyed_state("calendar-demo-month", cx, |_, _| {
                Rc::new(RefCell::new(String::from("2026-10")))
            })
            .read(cx)
            .clone();
        let held = month.borrow().clone();
        calendar.month(held).on_month_change(move |next, details| {
            log(format!("Showing {next} ({:?})", details.reason));
            month.replace(next);
        })
    };
    render(calendar, 1, false, false, None).into_any_element()
}

fn shortcuts(presets: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let calendar = window
        .use_keyed_state("calendar-demo-controller", cx, |_, _| {
            create_calendar_controller()
        })
        .read(cx)
        .clone();
    let controls = styles::row().children(
        if presets {
            vec![
                ("Last 7 Days", range("2026-10-10", DAY), "2026-10-10".into()),
                (
                    "This Month",
                    range("2026-10-01", "2026-10-31"),
                    "2026-10-01".into(),
                ),
                ("Next 30 Days", range(DAY, "2026-11-14"), DAY.into()),
            ]
        } else {
            let today = today_date(None);
            vec![
                ("Go to Christmas", single("2026-12-25"), "2026-12-25".into()),
                ("Today", single(&today), today),
            ]
        }
        .into_iter()
        .map(|(label, value, date)| {
            let calendar = calendar.clone();
            styles::button(Button::new().id(label), false)
                .child(label)
                .on_click(move |_, window, cx| {
                    calendar.set_value(value.clone(), Default::default(), cx);
                    calendar.focus(Some(&date), window, cx);
                })
        }),
    );
    let options = CalendarOptions {
        controller: Some(calendar),
        default_month: Some("2026-10".into()),
        ..if presets {
            CalendarOptions {
                mode: CalendarMode::Range,
                today: Some(DAY.into()),
                ..Default::default()
            }
        } else {
            selected()
        }
    };
    styles::stack()
        .child(controls)
        .child(standard(options))
        .into_any_element()
}

fn selectors(custom: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let controller = window
        .use_keyed_state("calendar-demo-selectors", cx, |_, _| {
            create_calendar_controller()
        })
        .read(cx)
        .clone();
    let options = if custom {
        CalendarOptions {
            min: Some("2024-01-01".into()),
            max: Some("2028-12-31".into()),
            ..selected()
        }
    } else {
        CalendarOptions {
            default_month: Some("1990-06".into()),
            min: Some("1920-01-01".into()),
            max: Some(DAY.into()),
            ..Default::default()
        }
    };
    let month = controller.clone();
    let year = controller.clone();
    let selectors = styles::row()
        .child(CalendarMonthSelect::new().with_state(move |part, state| {
            part.child(select("Month", state, month, CalendarMonthSelect::select))
        }))
        .child(CalendarYearSelect::new().with_state(move |part, state| {
            part.child(select("Year", state, year, CalendarYearSelect::select))
        }));
    render(
        Calendar::with_options(options).controller(controller),
        1,
        false,
        false,
        Some(selectors),
    )
    .into_any_element()
}

fn select(
    label: &'static str,
    state: &CalendarSelectState,
    controller: CalendarController,
    set: fn(&CalendarController, i32, Option<gpui_ui_sdk::kernel::InputEvent>, &mut App) -> bool,
) -> Select {
    let value: SharedString = state.value.to_string().into();
    let selected = state
        .options
        .iter()
        .find(|option| option.value == state.value)
        .map_or_else(String::new, |option| option.label.clone());
    Select::new()
        .value(Some(value))
        .disabled(state.disabled)
        .on_value_change(move |value, details, _, cx| {
            if let Some(value) = value.as_ref().and_then(|value| value.parse().ok())
                && !set(&controller, value, details.event.clone(), cx)
            {
                details.cancel();
            }
        })
        .child(
            SelectTrigger::new()
                .aria_label(label)
                .map(styles::trigger)
                .child(selected),
        )
        .child(
            SelectContent::new()
                .map(styles::content)
                .children(state.options.iter().map(|choice| {
                    SelectItem::new(choice.value.to_string())
                        .disabled(choice.disabled)
                        .map(styles::item)
                        .child(choice.label.clone())
                })),
        )
}
