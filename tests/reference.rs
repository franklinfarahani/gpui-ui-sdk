//! Upstream calculations and interactions replayed against the port.

use gpui::{AppContext, TestAppContext};
use gpui_ui_sdk::{
    agent::{AgentCheckbox, ToggleOptions},
    color::{color_distance, contrast_ratio, parse_color},
    date::{
        DateTimeFormatOptions, MonthFormat, NameWidth, NumericFormat, ParseDateOptions,
        WeekdayWidth, add_days, add_months, add_years, end_of_week, format_date, format_date_range,
        month_names, parse_date, start_of_week, weekday, weekday_names,
    },
    forms::{CheckboxCheckedChangeReason, CheckedState},
    motion::gesture,
    number::StepRange,
};
use serde_json::{Value, json};

#[gpui::test]
fn upstream_calculations_and_interactions(cx: &mut TestAppContext) {
    let mut differences = Vec::new();
    for line in include_str!("reference.jsonl").lines() {
        let case: Vec<Value> = serde_json::from_str(line).unwrap();
        let number = |index: usize| case[index].as_f64().unwrap();
        let string = |index: usize| case[index].as_str().unwrap();
        let close = |actual: f64, expected: f64| {
            (actual - expected).abs() <= 1e-10 * expected.abs().max(1.)
        };
        let matches = match string(0) {
            "spring" => {
                let solver = gesture::solve_spring(number(1), number(2), number(3), number(4));
                case[5] == solver.settle_time()
                    && case[6].as_array().unwrap().iter().all(|sample| {
                        let (position, velocity) = solver.sample(sample[0].as_f64().unwrap());
                        close(position, sample[1].as_f64().unwrap())
                            && close(velocity, sample[2].as_f64().unwrap())
                    })
            }
            "sheet" => {
                let extent = number(1);
                let stops = &[100., 340., 600.];
                close(gesture::dim_amount(extent, stops, None), number(2))
                    && close(gesture::dim_amount(extent, stops, Some(1)), number(3))
                    && close(gesture::expand_amount(extent, stops), number(4))
                    && close(gesture::progress_amount(extent, stops), number(5))
            }
            "fling" => {
                let target = |skip| {
                    gesture::choose_snap_target(
                        number(1),
                        number(2),
                        &[0., 100., 340., 600.],
                        0.998,
                        0.25,
                        skip,
                    )
                };
                close(gesture::project_distance(number(2), 0.998), number(3))
                    && case[4] == json!(target(false))
                    && case[5] == json!(target(true))
            }
            "resistance" => {
                close(gesture::rubber_band(number(1), number(2)), number(3))
                    && close(
                        gesture::rubber_band_inverse(number(3), number(2), 0.55),
                        number(4),
                    )
                    && close(
                        gesture::rubber_band_slope(number(1), number(2), 0.55),
                        number(5),
                    )
            }
            "sector" => {
                let options = gesture::SectorOptions {
                    start: number(4),
                    ..Default::default()
                };
                let sector = gesture::sector_of(
                    number(1),
                    number(2),
                    case[3].as_u64().unwrap() as usize,
                    options,
                );
                case[5] == sector.map_or(-1, |i| i as i64)
            }
            "today" => {
                // `today_date` reads the clock, so `crate::date`'s unit tests replay these cases.
                true
            }
            "names" => {
                let locale = Some(string(1));
                json!(
                    [NameWidth::Long, NameWidth::Short, NameWidth::Narrow]
                        .map(|w| month_names(locale, w))
                ) == case[2]
                    && json!(
                        [
                            WeekdayWidth::Long,
                            WeekdayWidth::Short,
                            WeekdayWidth::Narrow,
                            WeekdayWidth::TwoLetter
                        ]
                        .map(|w| weekday_names(locale, w, 1))
                    ) == case[3]
            }
            "label" => {
                let field = |name: &str| case[2].get(name).and_then(Value::as_str);
                let options = DateTimeFormatOptions {
                    weekday: field("weekday").map(|width| match width {
                        "short" => NameWidth::Short,
                        "narrow" => NameWidth::Narrow,
                        _ => NameWidth::Long,
                    }),
                    year: field("year").map(|_| NumericFormat::Numeric),
                    month: field("month").map(|width| match width {
                        "long" => MonthFormat::Long,
                        "short" => MonthFormat::Short,
                        _ => MonthFormat::Numeric,
                    }),
                    day: field("day").map(|_| NumericFormat::Numeric),
                    ..Default::default()
                };
                let (locale, start) = (Some(string(1)), string(3));
                let label = format_date(start, locale, Some(options.clone()));
                let ranges: Vec<_> = case[5]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|pair| {
                        let end = pair[0].as_str().unwrap();
                        json!([
                            pair[0],
                            format_date_range(start, end, locale, Some(options.clone()))
                        ])
                    })
                    .collect();
                if label != string(4) || ranges != *case[5].as_array().unwrap() {
                    eprintln!("actual {} {label} {}", string(1), json!(ranges));
                    false
                } else {
                    true
                }
            }
            "date" => {
                let date = string(1);
                let delta = case[2].as_i64().unwrap();
                let values = [
                    add_days(date, delta),
                    add_months(date, delta),
                    add_years(date, delta),
                    start_of_week(date, 0),
                    end_of_week(date, 0),
                ];
                values
                    .iter()
                    .enumerate()
                    .all(|(i, value)| value == string(3 + i))
                    && json!(weekday(date)) == case[8]
            }
            "scale" => {
                use gpui_ui_sdk::number::{NumberScale, wrap};
                let scale = match string(1) {
                    "linear" => NumberScale::Linear,
                    "log" => NumberScale::Log,
                    "squared" => NumberScale::Custom {
                        to: f64::sqrt,
                        from: |x| x * x,
                    },
                    _ => panic!("Unknown scale"),
                };
                let domain = StepRange {
                    min: number(2),
                    max: number(3),
                    step: 0.,
                };
                close(
                    gpui_ui_sdk::number::fraction_of(number(4), domain, scale),
                    number(6),
                ) && close(
                    gpui_ui_sdk::number::value_at(number(5), domain, scale),
                    number(7),
                ) && close(wrap(number(4), number(2), number(3)), number(8))
            }
            "scrub" => {
                use gpui_ui_sdk::number::{
                    NumberMove::*, NumberRange, NumberSnap, NumberStepSize::*, ScrubEase, scrub_to,
                    step_by,
                };
                let range = StepRange {
                    min: 0.,
                    max: 60.,
                    step: 0.1,
                };
                let points = case[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_f64().unwrap())
                    .collect::<Vec<_>>();
                let snap = Some(NumberSnap {
                    points: &points,
                    threshold: number(2),
                });
                let value = number(3);
                let preview = [
                    None,
                    Some(std::convert::identity::<f64> as fn(f64) -> f64),
                    Some(|t| t * t),
                ]
                .into_iter()
                .enumerate()
                .all(|(i, ease)| {
                    let result = scrub_to(
                        value,
                        NumberRange {
                            snap,
                            ..range.into()
                        },
                        true,
                        ease.map_or(ScrubEase::Off, ScrubEase::Curve),
                    );
                    (result.value - case[4][i][0].as_f64().unwrap()).abs() < 1e-10
                        && result.point == case[4][i][1].as_f64()
                });
                let options = NumberRange {
                    snap,
                    large_step: Some(5.),
                    ..range.into()
                };
                let keys = [
                    Decrease(Step),
                    Decrease(Large),
                    Increase(Step),
                    Increase(Large),
                ];
                preview
                    && keys.into_iter().enumerate().all(|(i, key)| {
                        Some(step_by(value, key, options, true)) == case[5][i].as_f64()
                    })
            }
            "step" => {
                let range = StepRange {
                    min: number(1),
                    max: number(2),
                    step: number(3),
                };
                let value = number(4);
                [
                    gpui_ui_sdk::number::max_on_grid(range),
                    gpui_ui_sdk::number::scrub_to(value, range.into(), false, Default::default())
                        .value,
                    gpui_ui_sdk::number::step_value(value, -1., range),
                    gpui_ui_sdk::number::step_value(value, 1., range),
                ]
                .iter()
                .enumerate()
                .all(|(i, &value)| value == number(i + 5))
            }
            "parse" => {
                let options = ParseDateOptions {
                    reference_date: Some("2026-01-01".into()),
                };
                json!(parse_date(string(2), Some(string(1)), options)) == case[3]
            }
            "match" => {
                use gpui_ui_sdk::text::{MatchMode, fuzzy_score, match_ranges};
                let text = string(1);
                let query = string(2);
                let ranges =
                    [MatchMode::Contains, MatchMode::StartsWith, MatchMode::Fuzzy].map(|mode| {
                        match_ranges(text, query, mode)
                            .iter()
                            .map(|range| [range.start, range.end])
                            .collect::<Vec<_>>()
                    });
                json!(ranges) == case[4] && (fuzzy_score(text, query) - number(3)).abs() < 1e-10
            }
            "spans" => {
                use gpui_ui_sdk::direct_manipulation::{Span, is_span_free, stack_spans};
                let rows = case[1].as_array().unwrap();
                let spans: Vec<_> = rows
                    .iter()
                    .enumerate()
                    .map(|(index, row)| Span {
                        id: index.to_string().into(),
                        track: (index % 2).to_string().into(),
                        start: row[0].as_f64().unwrap(),
                        end: row[1].as_f64().unwrap(),
                        data: (),
                    })
                    .collect();
                let lanes = stack_spans(&spans);
                spans.iter().zip(rows).all(|(span, row)| {
                    let placement = lanes[&span.id];
                    row[2] == placement.lane
                        && row[3] == placement.lanes
                        && row[4] == is_span_free(&spans, span)
                })
            }
            "pages" => {
                use gpui_ui_sdk::pagination::{
                    PaginationRangeItem, PaginationRangeOptions, pagination_range,
                };
                let argument = |i: usize| case[i].as_u64().unwrap() as usize;
                let items = pagination_range(PaginationRangeOptions {
                    page: argument(2),
                    page_count: argument(1),
                    siblings: argument(3),
                    boundaries: argument(4),
                })
                .into_iter()
                .map(|item| match item {
                    PaginationRangeItem::Page(i) => json!(i),
                    PaginationRangeItem::EllipsisStart => json!("ellipsis-start"),
                    PaginationRangeItem::EllipsisEnd => json!("ellipsis-end"),
                })
                .collect::<Vec<_>>();
                Value::Array(items) == case[5]
            }
            "toggle" | "collapsible" => binary_trace(cx, string(0), &case[1], string(2), &case[3]),
            "accordion" => accordion_trace(cx, string(1), string(2), &case[3]),
            "checkbox" => checkbox_trace(cx, &case[1], string(2), &case[3]),
            "color" => {
                let a = parse_color(string(1)).unwrap();
                let b = parse_color(string(2)).unwrap();
                (contrast_ratio(a, b) - number(3)).abs() < 1e-6
                    && (color_distance(a, b) - number(4)).abs() < 1e-6
            }
            _ => panic!("Unknown reference input {line}"),
        };
        if !matches {
            differences.push(line);
        }
    }
    assert!(
        differences.is_empty(),
        "Mismatches\n{}",
        differences.join("\n")
    );
}
fn checkbox_trace(cx: &mut TestAppContext, initial: &Value, mode: &str, trace: &Value) -> bool {
    use std::{cell::RefCell, rc::Rc};
    let checked = |value: &Value| match value {
        Value::Bool(true) => CheckedState::Checked,
        Value::Bool(false) => CheckedState::Unchecked,
        value if value == "mixed" => CheckedState::Indeterminate,
        _ => panic!("Invalid checked state {value}"),
    };
    let initial = checked(initial);
    let events = Rc::new(RefCell::new(Vec::new()));
    let capture = events.clone();
    let veto = mode == "veto";
    let view = cx.new(|cx| {
        AgentCheckbox::new(
            "Reference",
            ToggleOptions {
                default_checked: Some(initial),
                checked: (mode == "controlled").then_some(initial),
                read_only: mode == "readOnly",
                disabled: mode == "disabled",
                ..Default::default()
            },
            cx,
        )
        .on_checked_change(move |change| {
            assert_eq!(change.reason, CheckboxCheckedChangeReason::Imperative);
            let value = match change.checked {
                CheckedState::Checked => json!(true),
                CheckedState::Unchecked => json!(false),
                CheckedState::Indeterminate => json!("mixed"),
            };
            capture.borrow_mut().push(json!([value, "imperative"]));
            !veto
        })
    });
    trace.as_array().unwrap().iter().all(|step| {
        view.update(cx, |control, cx| {
            let accepted = if step[0] == "toggle" {
                control.toggle(cx)
            } else {
                control.set_checked(checked(&step[0]), cx)
            };
            step[1] == accepted
                && control.checked() == checked(&step[2])
                && Value::Array(events.take()) == step[3]
        })
    })
}
fn binary_trace(
    cx: &mut TestAppContext,
    kind: &str,
    initial: &Value,
    mode: &str,
    trace: &Value,
) -> bool {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::{
        collapsible::{Collapsible, CollapsibleTrigger, create_collapsible_controller},
        toggle::{
            Toggle, ToggleOptions, TogglePressedState, ToggleState, create_toggle_controller,
        },
    };

    struct ToggleView(ToggleOptions, Rc<Cell<Option<ToggleState>>>);
    impl Render for ToggleView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let observed = self.1.clone();
            Toggle::with_options(self.0.clone()).render(move |props, state, _, _| {
                observed.set(Some(*state));
                props.apply(gpui::div().child("Reference"))
            })
        }
    }
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    let events = Rc::new(RefCell::new(Vec::new()));
    let capture = events.clone();
    let controlled = mode == "controlled";
    let disabled = mode == "disabled";
    let veto = mode == "veto";
    let steps = trace.as_array().unwrap();
    if kind == "toggle" {
        let initial = initial
            .as_bool()
            .map_or(TogglePressedState::Mixed, TogglePressedState::from);
        let controller = create_toggle_controller();
        let observed = Rc::new(Cell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| {
            ToggleView(
                ToggleOptions {
                    pressed: controlled.then_some(initial),
                    default_pressed: Some(initial),
                    disabled,
                    controller: Some(controller.clone()),
                    on_pressed_change: Some(Rc::new(move |next, request, _, _| {
                        capture.borrow_mut().push(next);
                        if veto {
                            request.cancel();
                        }
                    })),
                    ..Default::default()
                },
                observed.clone(),
            )
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            steps.iter().all(|step| {
                let accepted = if let Some(value) = step[0].as_bool() {
                    controller.set_pressed(value, Default::default(), window, cx)
                } else {
                    controller.toggle(Default::default(), window, cx)
                };
                window.draw(cx).clear(cx);
                let state = observed.get().expect("mounted Toggle");
                let value = if state.mixed {
                    json!("mixed")
                } else {
                    json!(state.pressed)
                };
                step[1] == accepted && step[2] == value && step[3] == json!(events.take())
            })
        })
    } else {
        let initial = initial.as_bool().unwrap();
        let controller = create_collapsible_controller();
        struct Disclosure {
            initial: bool,
            disabled: bool,
            veto: bool,
            controlled: bool,
            controller: gpui_ui_sdk::collapsible::CollapsibleController,
            events: Rc<RefCell<Vec<bool>>>,
        }
        impl Render for Disclosure {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let events = self.events.clone();
                let veto = self.veto;
                let root = Collapsible::new()
                    .default_open(self.initial)
                    .disabled(self.disabled)
                    .controller(self.controller.clone())
                    .on_open_change(move |open, request| {
                        events.borrow_mut().push(open);
                        if veto {
                            request.cancel();
                        }
                    });
                let root = if self.controlled {
                    root.open(self.initial)
                } else {
                    root
                };
                root.child(CollapsibleTrigger::new().child("Reference"))
            }
        }
        let (_, cx) = cx.add_window_view(|_, _| Disclosure {
            initial,
            disabled,
            veto,
            controlled,
            controller: controller.clone(),
            events: capture,
        });
        cx.update(|_, cx| {
            steps.iter().all(|step| {
                let accepted = if let Some(value) = step[0].as_bool() {
                    controller.set_open(value, Default::default(), cx)
                } else {
                    controller.toggle(Default::default(), cx)
                };
                step[1] == accepted
                    && step[2] == controller.is_open()
                    && step[3] == json!(events.take())
            })
        })
    }
}

fn accordion_trace(cx: &mut TestAppContext, layout: &str, mode: &str, trace: &Value) -> bool {
    use gpui::{Context, IntoElement, ParentElement as _, Render, Window};
    use gpui_ui_sdk::accordion::{
        Accordion, AccordionController, AccordionItem, AccordionTrigger,
        create_accordion_controller,
    };
    use std::{cell::RefCell, rc::Rc};

    struct Reference {
        controller: AccordionController,
        mode: String,
        multiple: bool,
        collapsible: bool,
        events: Rc<RefCell<Vec<Value>>>,
    }

    impl Render for Reference {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let events = self.events.clone();
            let veto = self.mode == "veto";
            let accordion = Accordion::new()
                .multiple(self.multiple)
                .collapsible(self.collapsible)
                .default_value(["a"])
                .controller(self.controller.clone())
                .on_value_change(move |value, details| {
                    events.borrow_mut().push(json!(["group", value]));
                    if veto {
                        details.cancel();
                    }
                });
            let accordion = if self.mode == "controlled" {
                accordion.value(["a"])
            } else {
                accordion
            };
            accordion.children(["a", "b", "c"].map(|key| {
                let capture = self.events.clone();
                let refuse_open = self.mode == "refuseOpen";
                let refuse_close = self.mode == "refuseClose";
                AccordionItem::new()
                    .value(key)
                    .disabled(key == "b" && self.mode == "disabledItem")
                    .on_open_change(move |open, details| {
                        capture.borrow_mut().push(json!([key, open]));
                        if open && refuse_open || !open && refuse_close {
                            details.cancel();
                        }
                    })
                    .child(AccordionTrigger::new().child(key))
            }))
        }
    }

    let events = Rc::new(RefCell::new(Vec::new()));
    let controller = create_accordion_controller();
    let (_, cx) = cx.add_window_view(|_, _| Reference {
        controller: controller.clone(),
        mode: mode.to_owned(),
        multiple: layout == "multiple",
        collapsible: layout != "locked",
        events: events.clone(),
    });
    cx.update(|_, cx| {
        trace.as_array().unwrap().iter().all(|step| {
            let action = step[0].as_str().unwrap();
            let accepted = match action {
                "openAll" => controller.open_all(Default::default(), cx),
                "closeAll" => controller.close_all(Default::default(), cx),
                "setValue" => controller.set_value(
                    step[1]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|k| k.as_str().unwrap().to_owned().into())
                        .collect(),
                    Default::default(),
                    cx,
                ),
                "open" => controller.open(step[1].as_str().unwrap(), Default::default(), cx),
                "close" => controller.close(step[1].as_str().unwrap(), Default::default(), cx),
                "toggle" => controller.toggle(step[1].as_str().unwrap(), Default::default(), cx),
                _ => panic!("Unknown accordion action"),
            };
            step[2] == accepted
                && step[3] == json!(controller.get_value())
                && step[4] == Value::Array(events.take())
        })
    })
}
