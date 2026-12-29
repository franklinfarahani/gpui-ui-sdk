use super::{
    navigation::{calendar, focus, keys, repaint, snapshot},
    *,
};
use gpui::{Modifiers, MouseButton, VisualTestContext};
use std::cell::Cell;

fn mounted(
    options: CalendarOptions,
    cx: &mut TestAppContext,
) -> (CalendarController, &mut VisualTestContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            controller: Some(controller.clone()),
            ..options
        })
    });
    focus(&controller, "2026-10-16", cx);
    repaint(cx);
    (controller, cx)
}

fn part(controller: &CalendarController, day: &str) -> Rc<crate::kernel::PartHandle> {
    controller
        .0
        .instance()
        .unwrap()
        .context
        .parts()
        .get("day", day)
        .unwrap()
}

fn press(controller: &CalendarController, day: &str, cx: &mut VisualTestContext) {
    cx.simulate_click(
        part(controller, day).bounds().unwrap().center(),
        Modifiers::none(),
    );
    repaint(cx);
}

fn assert_focus(controller: &CalendarController, day: &str, cx: &mut VisualTestContext) {
    assert_eq!(snapshot(controller).root.focused.as_deref(), Some(day));
    cx.update(|w, _| {
        assert!(
            part(controller, day).focus().is_focused(w),
            "expected native focus on {day}"
        )
    });
}

fn unavailable(day: &str) -> Rc<DateMatchers> {
    Rc::new(vec![DateMatcher::Date(parse_iso_date(day).unwrap())])
}

#[gpui::test]
fn calendar_click_and_enter_select_with_native_focus(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(opts(), cx);
    press(&controller, "2026-10-18", cx);
    assert_focus(&controller, "2026-10-18", cx);
    assert_eq!(
        snapshot(&controller).root.value,
        CalendarValue::Single(Some("2026-10-18".into()))
    );
    keys("left enter", cx);
    assert_eq!(
        snapshot(&controller).root.value,
        CalendarValue::Single(Some("2026-10-17".into()))
    );
}

#[gpui::test]
fn single_selection_rejects_blocked_dates_and_can_deselect(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            min: Some("2026-10-16".into()),
            unavailable: unavailable("2026-10-17"),
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    repaint(cx);
    press(&controller, "2026-10-15", cx);
    press(&controller, "2026-10-17", cx);
    assert_eq!(controller.get_value(), Some(CalendarValue::Single(None)));
    press(&controller, "2026-10-16", cx);
    press(&controller, "2026-10-16", cx);
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Single(Some("2026-10-16".into())))
    );
    view.update(cx, |view, cx| {
        view.options.deselectable = true;
        cx.notify();
    });
    repaint(cx);
    press(&controller, "2026-10-16", cx);
    assert_eq!(controller.get_value(), Some(CalendarValue::Single(None)));
}

#[gpui::test]
fn calendar_unavailable_day_takes_focus_without_committing(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            unavailable: unavailable("2026-10-18"),
            ..opts()
        },
        cx,
    );
    press(&controller, "2026-10-18", cx);
    assert_focus(&controller, "2026-10-18", cx);
    keys("enter", cx);
    assert_eq!(
        snapshot(&controller).root.value,
        CalendarValue::Single(None)
    );
}

#[gpui::test]
fn calendar_pressing_days_outside_bounds_keeps_native_focus(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            min: Some("2026-10-15".into()),
            max: Some("2026-10-17".into()),
            ..opts()
        },
        cx,
    );
    for day in ["2026-10-14", "2026-10-18"] {
        press(&controller, day, cx);
        assert_focus(&controller, "2026-10-16", cx);
        assert_eq!(
            snapshot(&controller).root.value,
            CalendarValue::Single(None)
        );
    }
}

#[gpui::test]
fn outside_days_respect_bounds_but_can_focus_when_unavailable(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            show_outside_days: true,
            week_starts_on: Some(1),
            min: Some("2026-10-01".into()),
            unavailable: unavailable("2026-11-01"),
            ..opts()
        },
        cx,
    );
    press(&controller, "2026-09-30", cx);
    assert_focus(&controller, "2026-10-16", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
    press(&controller, "2026-11-01", cx);
    repaint(cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-11"));
    assert_focus(&controller, "2026-11-01", cx);
    assert_eq!(
        snapshot(&controller).root.value,
        CalendarValue::Single(None)
    );
}

#[gpui::test]
fn calendar_refused_press_does_not_block_a_later_native_day_focus(cx: &mut TestAppContext) {
    let refuse = Rc::new(Cell::new(true));
    let flag = refuse.clone();
    let (controller, cx) = mounted(
        CalendarOptions {
            on_focused_change: Some(Rc::new(move |date, details| {
                if flag.get() && date == "2026-10-20" {
                    details.cancel();
                }
            })),
            ..opts()
        },
        cx,
    );
    for (button, end) in [
        (MouseButton::Left, "2026-10-20"),
        (MouseButton::Left, "2026-10-21"),
        (MouseButton::Right, "2026-10-20"),
    ] {
        refuse.set(true);
        focus(&controller, "2026-10-16", cx);
        cx.simulate_mouse_down(
            part(&controller, "2026-10-20").bounds().unwrap().center(),
            button,
            Modifiers::none(),
        );
        cx.simulate_mouse_up(
            part(&controller, end).bounds().unwrap().center(),
            button,
            Modifiers::none(),
        );
        repaint(cx);
        assert_focus(&controller, "2026-10-16", cx);
        refuse.set(false);
        press(&controller, "2026-10-20", cx);
        assert_focus(&controller, "2026-10-20", cx);
    }
}

#[gpui::test]
fn calendar_refused_focus_and_anchor_proposals_keep_the_current_state(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            on_focused_change: Some(Rc::new(|date, details| {
                if date != "2026-10-16" {
                    details.cancel();
                }
            })),
            on_anchor_change: Some(Rc::new(|_, details| details.cancel())),
            ..opts()
        },
        cx,
    );
    keys("right space", cx);
    assert_focus(&controller, "2026-10-16", cx);
    assert!(snapshot(&controller).root.anchor.is_none());
    focus(&controller, "2026-11-05", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
    assert_focus(&controller, "2026-10-16", cx);
}

#[gpui::test]
fn range_hover_returns_to_keyboard_focus_when_pointer_leaves(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            ..opts()
        },
        cx,
    );
    keys("space right", cx);
    let range = || snapshot(&controller).shown_range().unwrap();
    assert_eq!(range()[1], "2026-10-17");
    cx.simulate_mouse_move(
        part(&controller, "2026-10-20").bounds().unwrap().center(),
        None,
        Modifiers::none(),
    );
    repaint(cx);
    assert_eq!(range()[1], "2026-10-20");
    cx.simulate_mouse_move(gpui::point(px(401.), px(410.)), None, Modifiers::none());
    repaint(cx);
    assert_eq!(range()[1], "2026-10-17");
}

#[gpui::test]
fn calendar_refused_range_end_retains_the_anchor_and_updates_preview(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            min: Some("2026-10-16".into()),
            min_days: Some(2),
            ..opts()
        },
        cx,
    );
    keys("space", cx);
    cx.simulate_mouse_move(
        part(&controller, "2026-10-20").bounds().unwrap().center(),
        None,
        Modifiers::none(),
    );
    repaint(cx);
    let range = || snapshot(&controller).shown_range().unwrap();
    assert_eq!(range()[1], "2026-10-20");

    // A key blocked by min leaves the pointer preview alone.
    keys("left", cx);
    assert_eq!(range()[1], "2026-10-20");

    // Enter attempts a one-day range on the still-focused anchor.
    keys("enter", cx);
    assert_eq!(
        snapshot(&controller).root.anchor.as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(snapshot(&controller).root.value, CalendarValue::Range(None));
    assert_eq!(range()[1], "2026-10-16");

    keys("right enter", cx);
    assert_eq!(
        snapshot(&controller).root.value,
        CalendarValue::Range(Some(["2026-10-16".into(), "2026-10-17".into()]))
    );
}

#[gpui::test]
fn range_retries_invalid_end_then_commits_in_date_order(cx: &mut TestAppContext) {
    let original = range("2026-10-01", "2026-10-02");
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            default_value: Some(original.clone()),
            min_days: Some(2),
            max_days: Some(4),
            unavailable: unavailable("2026-10-11"),
            ..opts()
        },
        cx,
    );
    press(&controller, "2026-10-14", cx);
    for refused in ["2026-10-14", "2026-10-09", "2026-10-10"] {
        press(&controller, refused, cx);
        assert_eq!(
            snapshot(&controller).root.anchor.as_deref(),
            Some("2026-10-14")
        );
        assert_eq!(controller.get_value(), Some(original.clone()));
    }
    press(&controller, "2026-10-12", cx);
    let committed = range("2026-10-12", "2026-10-14");
    assert_eq!(controller.get_value(), Some(committed.clone()));
    assert!(snapshot(&controller).root.anchor.is_none());

    press(&controller, "2026-10-15", cx);
    assert_eq!(
        snapshot(&controller).root.anchor.as_deref(),
        Some("2026-10-15")
    );
    keys("escape", cx);
    assert!(snapshot(&controller).root.anchor.is_none());
    assert_eq!(controller.get_value(), Some(committed));
}

#[gpui::test]
fn keyboard_commits_and_cancels_ranges(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            ..opts()
        },
        cx,
    );
    keys("enter left left space", cx);
    let committed = range("2026-10-14", "2026-10-16");
    assert_eq!(snapshot(&controller).root.value, committed);
    keys("right enter right escape", cx);
    assert!(snapshot(&controller).root.anchor.is_none());
    assert_eq!(snapshot(&controller).root.value, committed);
}

#[gpui::test]
fn calendar_canceling_final_range_value_keeps_accepted_anchor_removal(cx: &mut TestAppContext) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            on_value_change: Some(Rc::new(|_, details| details.cancel())),
            ..opts()
        },
        cx,
    );
    keys("space right enter", cx);
    assert!(snapshot(&controller).root.anchor.is_none());
    assert_eq!(snapshot(&controller).root.value, CalendarValue::Range(None));
}

#[gpui::test]
fn calendar_accessible_range_dates_are_disabled_only_while_they_cannot_end_the_range(
    cx: &mut TestAppContext,
) {
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            min_days: Some(3),
            max_days: Some(5),
            unavailable: unavailable("2026-10-19"),
            ..opts()
        },
        cx,
    );
    let disabled = |date: &str| {
        parts::day_state(
            &snapshot(&controller),
            &CalendarDayProps {
                value: date.into(),
                offset: 0,
            },
        )
        .disabled
    };
    assert!(!disabled("2026-10-17"));
    keys("space", cx);
    assert!(!disabled("2026-10-16"));
    assert!(disabled("2026-10-17"));
    assert!(!disabled("2026-10-18"));
    assert!(disabled("2026-10-20"));
    assert!(disabled("2026-10-10"));
    for day in ["2026-10-17", "2026-10-20", "2026-10-10"] {
        press(&controller, day, cx);
        assert_eq!(
            snapshot(&controller).root.anchor.as_deref(),
            Some("2026-10-16")
        );
    }
    keys("escape", cx);
    assert!(!disabled("2026-10-17"));
    assert!(disabled("2026-10-19"));
}

#[gpui::test]
fn calendar_controller_rejects_blocked_dates_and_wrong_shapes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let controller = create_calendar_controller();
        let instance = crate::kernel::define_primitive::<CalendarApi>().create(
            "cal",
            CalendarOptions {
                mode: CalendarMode::Range,
                controller: Some(controller.clone()),
                unavailable: unavailable("2026-10-19"),
                ..opts()
            },
        );
        for bad in [
            CalendarValue::Single(Some("2026-10-16".into())),
            range("2026-10-17", "2026-10-20"),
            range("2026-10-19", "2026-10-20"),
            range("2026-10-10", "not a date"),
        ] {
            assert!(!controller.set_value(bad, Default::default(), cx));
        }
        assert_eq!(instance.get_value(), CalendarValue::Range(None));
        assert!(controller.set_value(range("2026-10-17", "2026-10-16"), Default::default(), cx));
        assert_eq!(instance.get_value(), range("2026-10-16", "2026-10-17"));
    });
}

#[gpui::test]
fn calendar_locked_views_guard_user_and_controller_changes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for disabled in [true, false] {
            let instance = crate::kernel::define_primitive::<CalendarApi>().create(
                "cal",
                CalendarOptions {
                    disabled,
                    read_only: !disabled,
                    ..opts()
                },
            );
            instance.pick("2026-10-16", None, cx);
            assert!(!instance.set_value(
                CalendarValue::Single(Some("2026-10-17".into())),
                Default::default(),
                cx
            ));
            assert_eq!(instance.get_value(), CalendarValue::Single(None));
            assert_eq!(instance.next(Default::default(), cx), !disabled);
        }
    });
}

#[gpui::test]
fn calendar_refreshes_callbacks_without_invalidating_unchanged_days(cx: &mut TestAppContext) {
    let instance = crate::kernel::define_primitive::<CalendarApi>().create("dates", opts());
    let calls = Rc::new(Cell::new(0));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let _guard = instance.store().subscribe({
        let changes = changes.clone();
        move |update| {
            changes
                .borrow_mut()
                .push((update.changed.clone(), update.delivered))
        }
    });
    let mut next = opts();
    next.on_value_change = Some(Rc::new({
        let calls = calls.clone();
        move |_, _| calls.set(calls.get() + 1)
    }));
    instance.set_options(next.clone());
    assert!(changes.borrow().is_empty());
    next.unavailable = unavailable("2026-10-16");
    next.today = Some("2026-10-17".into());
    instance.set_options(next.clone());
    instance.set_options(next);
    assert_eq!(changes.take(), [(vec!["options", "today"], true)]);
    cx.update(|cx| {
        let choose = |day: &str, cx: &mut App| {
            instance.set_value(
                CalendarValue::Single(Some(day.into())),
                Default::default(),
                cx,
            )
        };
        assert!(!choose("2026-10-16", cx));
        assert!(choose("2026-10-17", cx));
    });
    assert_eq!(calls.get(), 1);
}

#[gpui::test]
fn calendar_day_observers_follow_only_their_own_state(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, Part, part_state, subscribe};

    let sample = |part: &Part<CalendarApi, CalendarDayProps, CalendarDayState>| {
        let state = part.store().get();
        let value = &part.props().value;
        (
            state.root.focused.as_ref() == Some(value),
            part_state(part).selected,
            state.visible(value),
        )
    };
    let (controller, cx) = mounted(
        CalendarOptions {
            mode: CalendarMode::Range,
            ..opts()
        },
        cx,
    );
    let instance = controller.0.instance().unwrap();
    let parts = cx.update(|_, cx| {
        [15, 16, 17, 30].map(|day| {
            let props = CalendarDayProps {
                value: format!("2026-10-{day}"),
                offset: 0,
            };
            let part = instance
                .part::<CalendarDayProps, CalendarDayState>(
                    "day",
                    BaseSlotProps::default(),
                    Rc::new(props),
                    cx,
                )
                .unwrap();
            assert!(part.el().is_some());
            (day, Rc::new(part))
        })
    });
    let notified = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let _subscriptions = parts.map(|(day, part)| {
        let previous = Cell::new(sample(&part));
        let heard = changes.clone();
        let notified = notified.clone();
        let observed = part.clone();
        subscribe(&part, move |_| {
            notified.borrow_mut().push(day);
            let next = sample(&observed);
            if previous.replace(next) != next {
                heard.borrow_mut().push(day);
            }
        })
    });
    let received = || {
        let mut days = changes.take();
        days.sort_unstable();
        days
    };
    keys("right", cx);
    let mut focus_recipients = notified.take();
    focus_recipients.sort_unstable();
    assert_eq!(focus_recipients, [16, 17]);
    assert_eq!(received(), [16, 17]);
    cx.update(|_, cx| {
        assert!(controller.set_value(range("2026-10-15", "2026-10-17"), Default::default(), cx))
    });
    let range_recipients = notified.take();
    assert!(
        [15, 16, 17]
            .iter()
            .all(|day| range_recipients.contains(day))
    );
    assert_eq!(received(), [15, 16, 17]);
    cx.update(|_, cx| assert!(controller.next(Default::default(), cx)));
    let month_recipients = notified.take();
    assert!(
        [15, 16, 17, 30]
            .iter()
            .all(|day| month_recipients.contains(day))
    );
    assert_eq!(received(), [15, 16, 17, 30]);

    // With no remembered focus, every day may claim the fallback tab stop.
    instance.store().update(vec!["focused"], false, |s| {
        s.root.focused = Some("2026-10-17".into());
    });
    notified.borrow_mut().clear();
    instance
        .store()
        .update(vec!["focused"], false, |s| s.root.focused = None);
    for day in [15, 16, 17, 30] {
        assert!(notified.borrow().contains(&day), "missed day {day}");
    }
}
