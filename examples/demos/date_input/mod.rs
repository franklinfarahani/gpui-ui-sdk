use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Div, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::{Button, ButtonType},
    calendar::DateMatcher,
    date_input::{
        DateInput, DateInputGranularity, DateInputSegment, HourCycle, TimeInput,
        TimeInputGranularity, TimeInputSegment, create_date_input_controller,
    },
    field::{Field, FieldDescription, FieldError, FieldLabel},
    form::Form,
};
use std::{cell::RefCell, rc::Rc};

const DATE: &str = "2026-11-02";
const EXAMPLES: &[(&str, Example)] = &[
    ("basic", |_, _| {
        date("Start date", DateInput::new()).into_any_element()
    }),
    ("controlled", controlled),
    ("controller", controller),
    ("date-time", |_, _| {
        date(
            "Departure",
            DateInput::new()
                .granularity(DateInputGranularity::Minute)
                .default_value("2026-11-02T14:30"),
        )
        .into_any_element()
    }),
    ("disabled", |_, _| {
        date(
            "Start date",
            DateInput::new().default_value(DATE).disabled(true),
        )
        .into_any_element()
    }),
    ("field", |_, _| {
        field(
            "Birthday",
            date_segments(DateInput::new().name("birthday"), false),
            Some("We send a card on the day."),
        )
        .into_any_element()
    }),
    ("form", booking),
    ("hour-cycle", hour_cycle),
    ("locale", locales),
    ("min-max", |_, _| {
        field(
            "Check-in",
            date_segments(
                DateInput::new()
                    .min("2026-01-01")
                    .max("2026-12-31")
                    .default_value("2026-06-15"),
                false,
            ),
            Some("Any day in 2026."),
        )
        .into_any_element()
    }),
    ("read-only", |_, _| {
        date(
            "Signed on",
            DateInput::new().default_value(DATE).read_only(true),
        )
        .into_any_element()
    }),
    ("segments", |_, _| {
        field(
            "Start date",
            date_segments(DateInput::new().default_value(DATE), true),
            None,
        )
        .into_any_element()
    }),
    ("time", |_, _| {
        clock("Meeting time", TimeInput::new().default_value("09:30")).into_any_element()
    }),
    ("unavailable", unavailable),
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

fn field(label: &'static str, input: impl IntoElement, help: Option<&'static str>) -> Div {
    div().child(
        Field::new()
            .map(styles::field)
            .child(FieldLabel::new().map(styles::field_label).child(label))
            .child(input)
            .children(help.map(|text| FieldDescription::new().child(text)))
            .child(styles::field_error(FieldError::new())),
    )
}

fn date_segments(input: DateInput, custom_separator: bool) -> DateInput {
    input
        .flex()
        .items_center()
        .min_h(px(32.))
        .with_state(move |root, state| {
            root.children(state.segments.iter().map(|segment| {
                let part = DateInputSegment::new(segment.key.clone()).px(px(2.));
                part.when(custom_separator && !segment.editable, |part| {
                    part.child("–")
                })
            }))
        })
}

fn clock_segments(input: TimeInput) -> TimeInput {
    input
        .flex()
        .items_center()
        .min_h(px(32.))
        .with_state(|root, state| {
            root.children(
                state
                    .segments
                    .iter()
                    .map(|segment| TimeInputSegment::new(segment.key.clone()).px(px(2.))),
            )
        })
}

fn date(label: &'static str, input: DateInput) -> Div {
    field(label, date_segments(input, false), None)
}

fn clock(label: &'static str, input: TimeInput) -> Div {
    field(label, clock_segments(input), None)
}

fn button(label: &'static str) -> Button {
    styles::button(Button::new().id(label), false).child(label)
}

fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window
        .use_keyed_state("segmented-due", cx, |_, _| {
            Rc::new(RefCell::new(Some(SharedString::from(DATE))))
        })
        .read(cx)
        .clone();
    let current = state.borrow().clone();
    let clear = state.clone();
    styles::stack()
        .child(button("Clear").on_click(move |_, window, _| {
            clear.replace(None);
            window.refresh();
        }))
        .child(date(
            "Due date",
            DateInput::new()
                .value(current)
                .on_value_change(move |next, _| {
                    log(format!("Due date {}", next.as_deref().unwrap_or("empty")));
                    state.replace(next);
                }),
        ))
        .into_any_element()
}

fn controller(window: &mut Window, cx: &mut App) -> AnyElement {
    let publish = window
        .use_keyed_state("date-input-publish", cx, |_, _| {
            create_date_input_controller()
        })
        .read(cx)
        .clone();
    let set = publish.clone();
    let edit = publish.clone();
    let clear = publish.clone();
    styles::stack()
        .child(
            styles::row()
                .child(button("Christmas").on_click(move |_, _, cx| {
                    set.set_value(Some("2026-12-25"), Default::default(), cx);
                }))
                .child(button("Edit Year").on_click(move |_, window, cx| {
                    edit.focus(Some("year"), window, cx);
                }))
                .child(button("Clear").on_click(move |_, _, cx| {
                    clear.clear(Default::default(), cx);
                })),
        )
        .child(date("Publish on", DateInput::new().controller(publish)))
        .into_any_element()
}

fn booking(_: &mut Window, _: &mut App) -> AnyElement {
    Form::new()
        .flex()
        .flex_col()
        .gap(px(8.))
        .on_submit(|data, _, _| {
            let text = |name| {
                data.get(name)
                    .and_then(gpui_ui_sdk::forms::FormValue::as_text)
                    .map_or("", |value| value.as_str())
            };
            log(format!("Booked {} at {}", text("date"), text("time")));
        })
        .child(date(
            "Date",
            DateInput::new()
                .name("date")
                .default_value(DATE)
                .required(true),
        ))
        .child(clock(
            "Time",
            TimeInput::new()
                .name("time")
                .default_value("09:30")
                .required(true),
        ))
        .child(
            styles::row()
                .child(
                    styles::button(Button::new().r#type(ButtonType::Submit), false).child("Book"),
                )
                .child(
                    styles::button(Button::new().r#type(ButtonType::Reset), false).child("Reset"),
                ),
        )
        .into_any_element()
}

fn hour_cycle(_: &mut Window, _: &mut App) -> AnyElement {
    styles::stack()
        .child(clock(
            "12-hour clock",
            TimeInput::new()
                .hour_cycle(HourCycle::H12)
                .default_value("18:45"),
        ))
        .child(clock(
            "24-hour clock",
            TimeInput::new()
                .hour_cycle(HourCycle::H24)
                .default_value("18:45"),
        ))
        .child(clock(
            "With seconds",
            TimeInput::new()
                .hour_cycle(HourCycle::H24)
                .granularity(TimeInputGranularity::Second)
                .default_value("18:45:30"),
        ))
        .into_any_element()
}

fn locales(_: &mut Window, _: &mut App) -> AnyElement {
    styles::stack()
        .children(
            [
                ("Date (en-GB)", "en-GB"),
                ("Datum (de-DE)", "de-DE"),
                ("日付 (ja-JP)", "ja-JP"),
            ]
            .map(|(label, locale)| {
                date(label, DateInput::new().locale(locale).default_value(DATE))
            }),
        )
        .into_any_element()
}

fn unavailable(_: &mut Window, _: &mut App) -> AnyElement {
    field(
        "Delivery date",
        date_segments(
            DateInput::new()
                .default_value(DATE)
                .unavailable(Rc::new(vec![DateMatcher::Predicate(Box::new(|date| {
                    matches!(date.weekday().number_days_from_sunday(), 0 | 6)
                }))])),
            false,
        ),
        Some("We deliver Monday to Friday."),
    )
    .into_any_element()
}
