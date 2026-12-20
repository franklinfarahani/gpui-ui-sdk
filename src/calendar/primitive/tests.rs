use super::*;
use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, div, px};

fn opts() -> CalendarOptions {
    CalendarOptions {
        default_month: Some("2026-10".into()),
        today: Some("2026-10-16".into()),
        ..Default::default()
    }
}

fn range(a: &str, b: &str) -> CalendarValue {
    CalendarValue::Range(Some([a.into(), b.into()]))
}

#[test]
fn calendar_normalizes_value_shapes_and_selects_initial_month() {
    let mut o = opts();
    o.mode = CalendarMode::Range;
    o.default_value = Some(CalendarValue::Single(Some("2026-10-16".into())));
    assert_eq!(
        CalendarApi::state(&o).root.value,
        CalendarValue::Range(None)
    );
    o.mode = CalendarMode::Multiple;
    assert_eq!(
        CalendarApi::state(&o).root.value,
        CalendarValue::Multiple(vec!["2026-10-16".into()])
    );
    o.default_month = None;
    o.default_value = Some(CalendarValue::Multiple(vec![
        "2026-12-16".into(),
        "bad".into(),
        "2026-11-06".into(),
        "2026-12-16".into(),
    ]));
    let s = CalendarApi::state(&o);
    assert_eq!(s.root.month, "2026-11");
    assert_eq!(
        s.root.value,
        CalendarValue::Multiple(vec!["2026-11-06".into(), "2026-12-16".into()])
    );
    o.default_value = None;
    o.min = Some("2026-11-07".into());
    let clamped = CalendarApi::state(&o);
    assert_eq!(clamped.root.month, "2026-11");
    assert_eq!(clamped.preferred(), "2026-11-07");
}

#[test]
fn calendar_default_stop_uses_selection_today_and_first_pickable_day() {
    let mut o = opts();
    o.default_value = Some(CalendarValue::Single(Some("2026-10-20".into())));
    assert_eq!(CalendarApi::state(&o).tab_stop(), "2026-10-20");
    o.default_value = Some(CalendarValue::Single(Some("2026-11-20".into())));
    assert_eq!(CalendarApi::state(&o).tab_stop(), "2026-10-16");
    o.min = Some("2026-10-22".into());
    o.unavailable = Rc::new(vec![DateMatcher::Date(
        parse_iso_date("2026-10-22").unwrap(),
    )]);
    assert_eq!(CalendarApi::state(&o).tab_stop(), "2026-10-23");
}

#[gpui::test]
fn calendar_primitive_waits_for_controlled_month_and_value(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let month_requests = requests.clone();
        let controller = create_calendar_controller();
        let mut o = CalendarOptions {
            value: Some(CalendarValue::Single(None)),
            month: Some("2026-10".into()),
            controller: Some(controller.clone()),
            on_month_change: Some(Rc::new(move |month, details| {
                month_requests.borrow_mut().push((month, details.reason));
            })),
            ..opts()
        };
        let instance = crate::kernel::define_primitive::<CalendarApi>().create("cal", o.clone());
        assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
        assert!(controller.next(Default::default(), cx));
        assert_eq!(
            *requests.borrow(),
            [("2026-11".into(), CalendarMonthChangeReason::Imperative)]
        );
        assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
        let picked = CalendarValue::Single(Some("2026-10-16".into()));
        assert!(controller.set_value(picked.clone(), Default::default(), cx));
        assert_eq!(controller.get_value(), Some(CalendarValue::Single(None)));
        o.value = Some(picked.clone());
        o.month = Some("2026-11".into());
        instance.set_options(o);
        assert_eq!(controller.get_month().as_deref(), Some("2026-11"));
        assert_eq!(controller.get_value(), Some(picked));
    });
}

#[gpui::test]
fn calendar_primitive_range_retries_and_clears_a_cancelable_anchor(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let reject_clear = Rc::new(std::cell::Cell::new(true));
        let reject = reject_clear.clone();
        let o = CalendarOptions {
            mode: CalendarMode::Range,
            min_days: Some(2),
            max_days: Some(5),
            on_anchor_change: Some(Rc::new(move |value, details| {
                if reject.get() && value.is_none() {
                    details.cancel();
                }
            })),
            ..opts()
        };
        let instance = crate::kernel::define_primitive::<CalendarApi>().create("cal", o);
        instance.pick("2026-10-18", None, cx);
        instance.hover(Some("2026-10-15".into()), cx);
        assert_eq!(
            instance.get().shown_range(),
            Some(["2026-10-15".into(), "2026-10-18".into()])
        );
        instance.pick("2026-10-10", None, cx);
        assert_eq!(instance.get().root.anchor.as_deref(), Some("2026-10-18"));
        assert_eq!(instance.get_value(), CalendarValue::Range(None));
        instance.pick("2026-10-15", None, cx);
        assert_eq!(instance.get_value(), CalendarValue::Range(None));
        reject_clear.set(false);
        instance.pick("2026-10-15", None, cx);
        assert_eq!(instance.get_value(), range("2026-10-15", "2026-10-18"));
        assert!(instance.get().root.anchor.is_none());
        instance.pick("2026-10-23", None, cx);
        assert!(instance.set_anchor(None, None, CalendarAnchorChangeReason::EscapeKey, cx));
        assert_eq!(instance.get_value(), range("2026-10-15", "2026-10-18"));
    });
}

#[gpui::test]
fn calendar_primitive_controller_validates_dates_and_locks(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for (disabled, read_only) in [(false, false), (true, false), (false, true)] {
            let controller = create_calendar_controller();
            let o = CalendarOptions {
                disabled,
                read_only,
                min: Some("2026-10-16".into()),
                max: Some("2026-10-30".into()),
                unavailable: Rc::new(vec![DateMatcher::Before(
                    parse_iso_date("2026-10-18").unwrap(),
                )]),
                controller: Some(controller.clone()),
                ..opts()
            };
            let _instance = crate::kernel::define_primitive::<CalendarApi>().create("cal", o);
            for invalid in [
                "2026-10-11",
                "2026-10-16",
                "2026-11-01",
                "2026-10-99",
                "text",
            ] {
                assert!(!controller.set_value(
                    CalendarValue::Single(Some(invalid.into())),
                    Default::default(),
                    cx
                ));
            }
            assert_eq!(
                controller.set_value(
                    CalendarValue::Single(Some("2026-10-20".into())),
                    Default::default(),
                    cx
                ),
                !(disabled || read_only)
            );
        }
    });
}

#[gpui::test]
fn calendar_primitive_selectors_and_pages_follow_native_month_limits(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let controller = create_calendar_controller();
        let o = CalendarOptions {
            min: Some("2026-09-15".into()),
            max: Some("2027-02-14".into()),
            months: Some(2),
            page_by: CalendarPageBy::Page,
            controller: Some(controller.clone()),
            ..opts()
        };
        let calendar = crate::kernel::define_primitive::<CalendarApi>().create("cal", o);
        assert!(controller.next(Default::default(), cx));
        assert_eq!(controller.get_month().as_deref(), Some("2026-12"));
        calendar.reveal(
            "2026-09-16",
            CalendarMonthChangeReason::Imperative,
            None,
            cx,
        );
        assert_eq!(controller.get_month().as_deref(), Some("2026-08"));
        assert!(!controller.previous(Default::default(), cx));
        assert!(CalendarMonthSelect::select(&controller, 10, None, cx));
        assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
        assert!(CalendarYearSelect::select(&controller, 2027, None, cx));
        assert_eq!(controller.get_month().as_deref(), Some("2027-02"));
        assert!(!controller.next(Default::default(), cx));
    });
}

struct MountedCalendar {
    controller: CalendarController,
}

impl Render for MountedCalendar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Calendar::new()
            .default_month("2026-10")
            .today("2026-10-16")
            .mode(CalendarMode::Multiple)
            .controller(self.controller.clone())
            .child(CalendarGrid::new(0).with_state(|grid, s| {
                grid.flex().flex_col().children(s.weeks.iter().map(|week| {
                    CalendarWeek::new().flex().children(week.iter().map(|day| {
                        if day.hidden {
                            div().size(px(20.)).into_any_element()
                        } else {
                            CalendarDay::new(&day.date, 0)
                                .size(px(20.))
                                .into_any_element()
                        }
                    }))
                }))
            }))
    }
}

#[gpui::test]
fn calendar_parts_focus_native_days_and_select_with_the_keyboard(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| MountedCalendar {
        controller: controller.clone(),
    });
    cx.run_until_parked();
    cx.update(|window, cx| controller.focus(None, window, cx));
    cx.simulate_keystrokes("space left enter");
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Multiple(vec![
            "2026-10-15".into(),
            "2026-10-16".into()
        ]))
    );
    cx.simulate_keystrokes("space");
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Multiple(vec!["2026-10-16".into()]))
    );
    cx.update(|window, cx| controller.focus(Some("2026-11-01"), window, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    assert_eq!(controller.get_month().as_deref(), Some("2026-11"));
    cx.simulate_keystrokes("space");
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Multiple(vec![
            "2026-10-16".into(),
            "2026-11-01".into()
        ]))
    );
}
