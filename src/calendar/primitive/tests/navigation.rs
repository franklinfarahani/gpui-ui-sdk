use super::*;
use crate::field::FieldSet;
use gpui::{Modifiers, VisualTestContext};
use std::cell::RefCell;

#[derive(Default)]
struct ObservedParts {
    heading: String,
    grid: Option<CalendarGridState>,
    month: Option<CalendarSelectState>,
    year: Option<CalendarSelectState>,
}

pub(super) struct NavigationCalendar {
    pub(super) options: CalendarOptions,
    parts: Rc<RefCell<ObservedParts>>,
    field_disabled: bool,
}

impl Render for NavigationCalendar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let heading = self.parts.clone();
        let month = self.parts.clone();
        let year = self.parts.clone();
        let grid = self.parts.clone();
        FieldSet::new().disabled(self.field_disabled).child(
            Calendar::with_options(self.options.clone())
                .child(CalendarHeading::new().with_state(move |part, state| {
                    heading.borrow_mut().heading.clone_from(&state.label);
                    part.child(state.label.clone())
                }))
                .child(CalendarPrevious::new().size(px(24.)))
                .child(CalendarNext::new().size(px(24.)))
                .child(CalendarMonthSelect::new().with_state(move |part, state| {
                    month.borrow_mut().month = Some(state.clone());
                    part
                }))
                .child(CalendarYearSelect::new().with_state(move |part, state| {
                    year.borrow_mut().year = Some(state.clone());
                    part
                }))
                .children((0..self.options.months.unwrap_or(1)).map(move |offset| {
                    let observed = grid.clone();
                    CalendarGrid::new(offset).with_state(move |grid, state| {
                        if offset == 0 {
                            observed.borrow_mut().grid = Some(state.clone());
                        }
                        grid.flex()
                            .flex_col()
                            .child(
                                CalendarWeekdays::new().flex().children(
                                    (0..7).map(|i| CalendarWeekday::new(i).size(px(20.))),
                                ),
                            )
                            .children(state.weeks.iter().map(|week| {
                                CalendarWeek::new().flex().children(week.iter().map(|day| {
                                    if day.hidden {
                                        div().size(px(20.)).into_any_element()
                                    } else {
                                        CalendarDay::new(&day.date, offset)
                                            .size(px(20.))
                                            .into_any_element()
                                    }
                                }))
                            }))
                    })
                })),
        )
    }
}

pub(super) fn calendar(options: CalendarOptions) -> NavigationCalendar {
    NavigationCalendar {
        options,
        parts: Rc::default(),
        field_disabled: false,
    }
}

pub(super) fn repaint(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

pub(super) fn snapshot(controller: &CalendarController) -> CalendarStore {
    controller.0.instance().expect("mounted calendar").get()
}

pub(super) fn focus(controller: &CalendarController, date: &str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.activate_window();
        controller.focus(Some(date), window, cx);
    });
}

pub(super) fn keys(inputs: &str, cx: &mut VisualTestContext) {
    for key in inputs.split_whitespace() {
        cx.simulate_keystrokes(key);
        repaint(cx);
    }
}

fn labels(cx: &mut VisualTestContext) -> Vec<String> {
    cx.simulate_accessibility_activation();
    repaint(cx);
    cx.update(|window, _| {
        let json: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        json["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter_map(|node| node["aria"]["label"].as_str().map(str::to_owned))
            .collect()
    })
}

fn click(controller: &CalendarController, part: &'static str, cx: &mut VisualTestContext) {
    let instance = controller.0.instance().expect("mounted calendar");
    let center = instance
        .context
        .parts()
        .first(part)
        .and_then(|handle| handle.bounds())
        .expect("calendar navigation part")
        .center();
    cx.simulate_click(center, Modifiers::none());
    repaint(cx);
}

#[gpui::test]
fn calendar_field_disabling_retains_latest_owner_setting(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            default_value: Some(CalendarValue::Single(Some("2026-10-16".into()))),
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    for disabled in [true, false] {
        view.update(cx, |view, cx| {
            view.field_disabled = true;
            view.options.disabled = disabled;
            cx.notify();
        });
        repaint(cx);
        cx.update(|_, cx| {
            assert!(!controller.set_value(CalendarValue::Single(None), Default::default(), cx));
            assert!(!controller.next(Default::default(), cx));
        });
        view.update(cx, |view, cx| {
            view.field_disabled = false;
            cx.notify();
        });
        repaint(cx);
        assert_eq!(snapshot(&controller).root.disabled, disabled);
    }
}

#[gpui::test]
fn calendar_renders_its_month_weekday_and_day_labels(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| calendar(opts()));
    let labels = labels(cx);
    for label in [
        "October 2026",
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Friday, October 16, 2026",
    ] {
        assert!(
            labels.iter().any(|actual| actual == label),
            "{label} missing from {labels:?}"
        );
    }
}

#[gpui::test]
fn calendar_shows_edge_dates_by_default_and_can_hide_them_live(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            controller: Some(controller.clone()),
            months: Some(2),
            fixed_weeks: true,
            week_starts_on: Some(0),
            ..opts()
        })
    });
    repaint(cx);
    let instance = controller.0.instance().unwrap();
    assert_eq!(instance.context.parts().all("weekday").len(), 14);
    view.read_with(cx, |view, _| {
        let parts = view.parts.borrow();
        let grid = parts.grid.as_ref().unwrap();
        assert_eq!(grid.weeks[0][0].date, "2026-09-27");
        assert!(!grid.weeks[0][0].hidden);
        assert!(
            grid.weeks
                .iter()
                .flatten()
                .any(|day| day.date == "2026-11-01" && day.hidden)
        );
    });
    view.update(cx, |view, cx| {
        view.options.show_outside_days = false;
        cx.notify();
    });
    repaint(cx);
    view.read_with(cx, |view, _| {
        let parts = view.parts.borrow();
        assert!(parts.grid.as_ref().unwrap().weeks[0][0].hidden);
    });
}

#[gpui::test]
fn calendar_locale_updates_heading_and_home_navigation(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            locale: Some("de-DE".into()),
            week_starts_on: Some(0),
            weekday_format: Some(WeekdayWidth::TwoLetter),
            show_outside_days: true,
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    repaint(cx);
    assert_eq!(snapshot(&controller).week_start(), 0);
    view.update(cx, |view, cx| {
        view.options.week_starts_on = None;
        cx.notify();
    });
    repaint(cx);
    assert_eq!(snapshot(&controller).week_start(), 1);
    view.read_with(cx, |view, _| {
        let state = view.parts.borrow();
        assert_eq!(state.heading, "Oktober 2026");
        assert_eq!(state.grid.as_ref().unwrap().weeks[0][0].date, "2026-09-28");
    });
    let names = labels(cx);
    assert!(names.iter().any(|label| label.contains("16. Oktober 2026")));
    focus(&controller, "2026-10-16", cx);
    keys("home", cx);
    assert_eq!(
        snapshot(&controller).root.focused.as_deref(),
        Some("2026-10-12")
    );
    view.update(cx, |view, cx| {
        view.options.locale = Some("en-US".into());
        cx.notify();
    });
    repaint(cx);
    keys("home", cx);
    assert_eq!(
        snapshot(&controller).root.focused.as_deref(),
        Some("2026-10-11")
    );
}

#[gpui::test]
fn calendar_month_heading_shares_the_year_only_within_a_year(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            month: Some("2026-10".into()),
            month_format: Some(NameWidth::Short),
            ..opts()
        })
    });
    repaint(cx);
    let heading = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| view.parts.borrow().heading.clone())
    };
    assert_eq!(heading(cx), "Oct 2026");
    view.update(cx, |view, cx| {
        view.options.months = Some(2);
        cx.notify();
    });
    repaint(cx);
    assert_eq!(heading(cx), "Oct – Nov 2026");
    view.update(cx, |view, cx| {
        view.options.month_format = Some(NameWidth::Long);
        cx.notify();
    });
    repaint(cx);
    assert_eq!(heading(cx), "October – November 2026");
    view.update(cx, |view, cx| {
        view.options.month = Some("2026-12".into());
        cx.notify();
    });
    repaint(cx);
    assert_eq!(heading(cx), "December 2026 – January 2027");
}

#[gpui::test]
fn month_buttons_restore_the_preferred_tab_stop(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            default_value: Some(CalendarValue::Single(Some("2026-10-20".into()))),
            max: Some("2026-11-30".into()),
            unavailable: Rc::new(
                [DateMatcher::Date(parse_iso_date("2026-11-01").unwrap())]
                    .into_iter()
                    .collect(),
            ),
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    repaint(cx);
    assert_eq!(snapshot(&controller).tab_stop(), "2026-10-20");
    click(&controller, "next", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-11"));
    assert_eq!(snapshot(&controller).tab_stop(), "2026-11-02");
    assert!(snapshot(&controller).step(1).disabled);
    click(&controller, "previous", cx);
    assert_eq!(snapshot(&controller).tab_stop(), "2026-10-20");
}

#[gpui::test]
fn calendar_live_bounds_move_the_tab_stop_to_a_pickable_day(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    repaint(cx);
    focus(&controller, "2026-10-16", cx);
    assert_eq!(snapshot(&controller).tab_stop(), "2026-10-16");

    view.update(cx, |view, cx| {
        view.options.min = Some("2026-10-17".into());
        cx.notify();
    });
    repaint(cx);
    assert_eq!(snapshot(&controller).tab_stop(), "2026-10-17");
    cx.update(|window, cx| {
        controller.focus(None, window, cx);
        let instance = controller.0.instance().unwrap();
        let part = instance.context.parts().get("day", "2026-10-17").unwrap();
        assert!(part.focus().is_focused(window));
    });
}

#[gpui::test]
fn calendar_month_and_year_options_expose_labels_and_bounds(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            min: Some("2024-03-10".into()),
            max: Some("2026-11-02".into()),
            month: Some("2026-10".into()),
            ..opts()
        })
    });
    repaint(cx);
    view.read_with(cx, |view, _| {
        let parts = view.parts.borrow();
        let month = parts.month.as_ref().unwrap();
        assert_eq!(month.value, 10);
        assert_eq!(
            (&month.options[0].label[..], &month.options[1].label[..]),
            ("January", "February")
        );
        assert_eq!(
            month
                .options
                .iter()
                .filter(|option| option.disabled)
                .map(|option| option.value)
                .collect::<Vec<_>>(),
            [12]
        );
        let year = parts.year.as_ref().unwrap();
        assert_eq!(
            year.options
                .iter()
                .map(|option| option.label.as_str())
                .collect::<Vec<_>>(),
            ["2024", "2025", "2026"]
        );
        assert_eq!(year.value, 2026);
    });
    view.update(cx, |view, cx| {
        view.options.min = None;
        view.options.max = None;
        view.options.month = Some("1990-06".into());
        cx.notify();
    });
    repaint(cx);
    view.read_with(cx, |view, _| {
        let parts = view.parts.borrow();
        let year = parts.year.as_ref().unwrap();
        assert_eq!(
            (
                &year.options.first().unwrap().label[..],
                &year.options.last().unwrap().label[..]
            ),
            ("1980", "2000")
        );
    });
    view.update(cx, |view, cx| {
        view.options.locale = Some("en-US".into());
        view.options.month = Some("0050-06".into());
        cx.notify();
    });
    repaint(cx);
    view.read_with(cx, |view, _| {
        let parts = view.parts.borrow();
        let year = parts.year.as_ref().unwrap();
        assert_eq!(
            year.options
                .iter()
                .find(|choice| choice.value == year.value)
                .unwrap()
                .label,
            "50"
        );
    });
}

#[gpui::test]
fn month_selectors_jump_and_respect_partial_years(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            default_month: Some("2025-06".into()),
            min: Some("2024-11-12".into()),
            max: Some("2026-03-06".into()),
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    repaint(cx);
    cx.update(|_, cx| assert!(CalendarYearSelect::select(&controller, 2024, None, cx)));
    assert_eq!(controller.get_month().as_deref(), Some("2024-11"));
    cx.update(|_, cx| assert!(CalendarMonthSelect::select(&controller, 12, None, cx)));
    assert_eq!(controller.get_month().as_deref(), Some("2024-12"));
    assert_eq!(controller.get_value(), Some(CalendarValue::Single(None)));
}

#[gpui::test]
fn rtl_navigation_crosses_visible_months_before_turning_the_page(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            locale: Some("ar".into()),
            default_month: Some("2024-01".into()),
            months: Some(2),
            page_by: CalendarPageBy::Page,
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    focus(&controller, "2024-01-31", cx);
    keys("left enter", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2024-01"));
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Single(Some("2024-02-01".into())))
    );
    keys("pagedown enter", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2024-03"));
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Single(Some("2024-03-01".into())))
    );
}

#[gpui::test]
fn calendar_arrows_reveal_the_next_month_and_return_by_week(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            default_value: Some(CalendarValue::Single(Some("2026-10-30".into()))),
            on_month_change: Some({
                let changes = changes.clone();
                Rc::new(move |month, details| changes.borrow_mut().push((month, details.reason)))
            }),
            controller: Some(controller.clone()),
            ..opts()
        })
    });
    focus(&controller, "2026-10-30", cx);
    keys("right", cx);
    assert_eq!(
        snapshot(&controller).root.focused.as_deref(),
        Some("2026-10-31")
    );
    keys("right", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-11"));
    assert_eq!(
        snapshot(&controller).root.focused.as_deref(),
        Some("2026-11-01")
    );
    assert_eq!(
        *changes.borrow(),
        [("2026-11".into(), CalendarMonthChangeReason::ListNavigation)]
    );
    keys("up", cx);
    assert_eq!(controller.get_month().as_deref(), Some("2026-10"));
    assert_eq!(
        snapshot(&controller).root.focused.as_deref(),
        Some("2026-10-25")
    );
}

#[gpui::test]
fn keyboard_pages_and_clamps_single_selection(cx: &mut TestAppContext) {
    let controller = create_calendar_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        calendar(CalendarOptions {
            default_month: Some("2024-01".into()),
            max: Some("2025-02-26".into()),
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    focus(&controller, "2024-01-31", cx);
    keys("pagedown enter", cx);
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Single(Some("2024-02-29".into())))
    );
    keys("shift-pagedown right space", cx);
    assert_eq!(
        controller.get_value(),
        Some(CalendarValue::Single(Some("2025-02-26".into())))
    );
}

#[gpui::test]
fn calendar_keeps_extreme_month_counts_within_iso_boundaries(cx: &mut TestAppContext) {
    struct Page {
        options: CalendarOptions,
        grid: Rc<RefCell<Option<CalendarGridState>>>,
        offset: usize,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let grid = self.grid.clone();
            Calendar::with_options(self.options.clone()).child(
                CalendarGrid::new(self.offset).with_state(move |part, state| {
                    grid.replace(Some(state.clone()));
                    part
                }),
            )
        }
    }

    let controller = create_calendar_controller();
    let grid = Rc::new(RefCell::new(None));
    let (page, cx) = cx.add_window_view(|_, _| Page {
        options: CalendarOptions {
            default_month: Some("2026-10".into()),
            months: Some(0),
            page_by: CalendarPageBy::Page,
            controller: Some(controller.clone()),
            ..opts()
        },
        grid: grid.clone(),
        offset: 0,
    });
    repaint(cx);
    assert_eq!(grid.borrow().as_ref().unwrap().month, "2026-10");
    cx.update(|_, cx| assert!(controller.next(Default::default(), cx)));
    assert_eq!(controller.get_month().as_deref(), Some("2026-11"));

    page.update(cx, |page, cx| {
        page.options.months = Some(usize::MAX);
        page.offset = usize::MAX;
        cx.notify();
    });
    repaint(cx);
    assert_eq!(grid.borrow().as_ref().unwrap().month, "9999-12");
    cx.update(|_, cx| assert!(controller.next(Default::default(), cx)));
    assert_eq!(controller.get_month().as_deref(), Some("9999-12"));
    cx.update(|_, cx| assert!(!controller.next(Default::default(), cx)));
}

#[gpui::test]
fn calendar_navigation_and_agent_actions_follow_root_and_fieldset_disabling(
    app: &mut TestAppContext,
) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use gpui::AppContext;
    use serde_json::json;

    struct CalendarAvailability {
        options: CalendarOptions,
        field_disabled: bool,
    }

    impl Render for CalendarAvailability {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let disabled = self.options.disabled || self.field_disabled;
            FieldSet::new().disabled(self.field_disabled).child(
                Calendar::with_options(self.options.clone())
                    .child(
                        CalendarHeading::new()
                            .with_state(|part, state| part.child(state.label.clone())),
                    )
                    .child(
                        CalendarPrevious::new().render(move |mut props, state, _, _| {
                            assert_eq!(state.disabled, disabled);
                            assert_eq!(props.attrs_mut().disabled, disabled);
                            props.apply(div().size(px(24.)).child("Previous"))
                        }),
                    )
                    .child(CalendarNext::new().render(move |mut props, state, _, _| {
                        assert_eq!(state.disabled, disabled);
                        assert_eq!(props.attrs_mut().disabled, disabled);
                        props.apply(div().size(px(24.)).child("Next"))
                    })),
            )
        }
    }

    let controller = create_calendar_controller();
    let proposals = Rc::new(std::cell::Cell::new(0));
    let (view, cx) = app.add_window_view(|_, _| CalendarAvailability {
        options: CalendarOptions {
            controller: Some(controller.clone()),
            on_month_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |_, _| proposals.set(proposals.get() + 1)
            })),
            ..opts()
        },
        field_disabled: false,
    });
    cx.update(|window, _| window.activate_window());
    repaint(cx);
    let instance = controller.0.instance().unwrap();
    let binding = cx.new(|_| instance.clone());
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(16);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });

    for (root_disabled, field_disabled) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        let disabled = root_disabled || field_disabled;
        view.update(cx, |view, cx| {
            view.options.disabled = root_disabled;
            view.field_disabled = field_disabled;
            cx.notify();
        });
        repaint(cx);
        let before = proposals.get();
        for (slot, month) in [("previous", "2026-09"), ("next", "2026-10")] {
            let bounds = instance.context().parts().all(slot)[0].bounds().unwrap();
            cx.simulate_click(bounds.center(), Modifiers::none());
            repaint(cx);
            assert_eq!(
                controller.get_month().as_deref(),
                Some(if disabled { "2026-10" } else { month })
            );
        }

        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let component = &snapshot[0];
            assert_eq!(component.state.properties["disabled"], disabled);
            assert_eq!(component.state.properties["month"], "2026-10");
            assert_eq!(component.state.actions.is_empty(), disabled);
            let step = |month: &str| AgentStep {
                r#ref: "calendar".into(),
                action: "setMonth".into(),
                args: vec![json!(month)],
            };
            let result = agent.act(&[step("2026-11")], cx);
            assert_eq!(result.is_err(), disabled);
            assert_eq!(
                controller.get_month().as_deref(),
                Some(if disabled { "2026-10" } else { "2026-11" })
            );
            if !disabled {
                agent.act(&[step("2026-10")], cx).unwrap();
            }
        });
        assert_eq!(proposals.get(), before + if disabled { 0 } else { 4 });
    }
}
