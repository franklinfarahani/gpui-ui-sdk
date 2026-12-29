use crate::shared::{log, styles};
use gpui::{
    AnyElement, App, Bounds, Context, Div, FocusHandle, Pixels, Render, Role, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    date::NameWidth,
    date_picker::{
        DatePicker, DatePickerClear, DatePickerContent, DatePickerContentProps, DatePickerDay,
        DatePickerGrid, DatePickerHeading, DatePickerHint, DatePickerInput, DatePickerInputProps,
        DatePickerMode, DatePickerMonthChangeReason, DatePickerNext, DatePickerOpenChangeReason,
        DatePickerOptions, DatePickerPreset, DatePickerPresetProps, DatePickerPrevious,
        DatePickerTrigger, DatePickerValue, DatePickerValueChangeReason, DatePickerWeek,
        DatePickerWeekday, DatePickerWeekdays, create_date_picker_controller,
    },
    field::{Field, FieldDescription, FieldError, FieldLabel, ValidityKey},
    form::Form,
    kernel::{ChangeDetails, InputEvent},
    platform::{Align, VirtualAnchor},
    popups::Presentation,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

demos!(
    basic,
    clear,
    controlled,
    controller,
    dismissible,
    form,
    invalid,
    locale,
    min_max,
    popup,
    presets,
    range
);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Example {
    Basic,
    Clear,
    Controlled,
    Controller,
    Dismissible,
    Form,
    Invalid,
    Locale,
    MinMax,
    Popup,
    Presets,
    Range,
}

impl Example {
    fn is_range(self) -> bool {
        matches!(self, Self::Dismissible | Self::Presets | Self::Range)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Locale => "Fälligkeitsdatum",
            Self::MinMax => "Delivery date",
            _ if self.is_range() => "Check in",
            _ => "Due date",
        }
    }
}

struct Demo {
    picker: Rc<DatePicker>,
    trigger: FocusHandle,
    content: FocusHandle,
    field_bounds: Rc<Cell<Bounds<Pixels>>>,
    options: DatePickerOptions,
    value: Rc<RefCell<DatePickerValue>>,
    asking: Rc<Cell<bool>>,
    example: Example,
}

impl Demo {
    fn new(example: Example, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = match example {
            Example::Range => selected_range("2026-10-12", "2026-10-16"),
            Example::Dismissible | Example::Presets | Example::Form | Example::Popup => {
                DatePickerValue::None
            }
            _ => DatePickerValue::Single("2026-10-16".into()),
        };
        let value = Rc::new(RefCell::new(initial.clone()));
        let asking = Rc::new(Cell::new(false));
        let controlled = matches!(example, Example::Controlled | Example::Dismissible);
        let options = DatePickerOptions {
            mode: if example.is_range() {
                DatePickerMode::Range
            } else {
                DatePickerMode::Single
            },
            default_value: Some(initial.clone()),
            default_month: (example == Example::Dismissible).then(|| "2026-10".into()),
            today: (example == Example::Presets).then(|| "2026-10-16".into()),
            months: (example == Example::Range).then_some(2),
            month_format: (example == Example::Range).then_some(NameWidth::Short),
            locale: (example == Example::Locale).then(|| "de-DE".into()),
            min: (example == Example::MinMax).then(|| "2026-10-05".into()),
            max: (example == Example::MinMax).then(|| "2026-11-20".into()),
            unavailable: if example == Example::MinMax {
                Rc::new(vec![gpui_ui_sdk::calendar::DateMatcher::Predicate(
                    Box::new(|day| matches!(day.weekday().number_days_from_sunday(), 0 | 6)),
                )])
            } else {
                Rc::default()
            },
            name: (example == Example::Form).then(|| "due".into()),
            required: example == Example::Form,
            presentation: (example == Example::Popup).then_some(Presentation::Auto),
            value: controlled.then_some(initial),
            dismissible: (example == Example::Dismissible).then_some(false),
            controller: (example == Example::Controller).then(create_date_picker_controller),
            on_dismiss_attempt: (example == Example::Dismissible).then(|| {
                let asking = asking.clone();
                Rc::new(move |_| asking.set(true)) as Rc<dyn Fn(_)>
            }),
            on_value_change: controlled.then(|| {
                let value = value.clone();
                let asking = asking.clone();
                Rc::new(
                            move |selected,
                                  details: &mut ChangeDetails<
                                DatePickerValueChangeReason,
                                InputEvent,
                            >| {
                                if example == Example::Controlled {
                                    let label = match &selected {
                                        DatePickerValue::Single(date) => date.as_str(),
                                        _ => "No date",
                                    };
                                    log(format!("{label} ({:?})", details.reason));
                                }
                                value.replace(selected);
                                asking.set(false);
                            },
                        ) as Rc<dyn Fn(_, &mut _)>
            }),
            on_month_change: (example == Example::Popup).then(|| {
                Rc::new(
                            |month: String,
                             details: &mut ChangeDetails<
                                DatePickerMonthChangeReason,
                                InputEvent,
                            >| {
                                log(format!("Showing {month} ({:?})", details.reason));
                            },
                        ) as Rc<dyn Fn(_, &mut _)>
            }),
            on_open_change: matches!(example, Example::Dismissible | Example::Popup).then(|| {
                let asking = asking.clone();
                Rc::new(
                        move |open,
                              details: &mut ChangeDetails<
                            DatePickerOpenChangeReason,
                            InputEvent,
                        >| {
                            if example == Example::Popup {
                                let action = if open { "Opened" } else { "Closed" };
                                log(format!("{action} ({:?})", details.reason));
                            } else if open {
                                asking.set(false);
                            }
                        },
                    ) as Rc<dyn Fn(_, &mut _)>
            }),
            on_open_change_complete: (example == Example::Popup).then(|| {
                Rc::new(|open: bool| {
                    if !open {
                        log("Finished closing");
                    }
                }) as Rc<dyn Fn(bool)>
            }),
            ..Default::default()
        };
        Self {
            picker: Rc::new(DatePicker::new(options.clone(), window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            field_bounds: Rc::default(),
            options,
            asking,
            value,
            example,
        }
    }
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.options.value.is_some() {
            let value = self.value.borrow().clone();
            if self.example == Example::Dismissible {
                self.options.dismissible = Some(value != DatePickerValue::None);
            }
            self.options.value = Some(value);
        }
        self.picker.configure(self.options.clone(), window, cx);
        let example = self.example;
        let start = date_input(&self.picker, false, example.label(), window, cx);
        let end = example
            .is_range()
            .then(|| date_input(&self.picker, true, "Check out", window, cx));
        let trigger = DatePickerTrigger::bind(
            &self.picker,
            "calendar-trigger".into(),
            self.trigger.clone(),
            window,
            cx,
            |state| {
                button("calendar-trigger", "Choose date", "▣")
                    .when(state.open, |button| button.bg(styles::colors().surface_2))
            },
        );
        let clear = (example == Example::Clear).then(|| {
            DatePickerClear::bind(&self.picker, |state| {
                button("clear-date", "Clear date", "×").when(state.empty, |button| button.hidden())
            })
        });
        let hint = (!example.is_range() && example != Example::Form).then(|| {
            let invalid = self.picker.state().invalid;
            DatePickerHint::bind(&self.picker, |state| {
                styles::hint()
                    .when(invalid, |hint| hint.text_color(styles::colors().danger))
                    .child(if example == Example::Invalid {
                        format!("Like {}", state.example)
                    } else {
                        state.placeholder
                    })
                    .into_any_element()
            })
        });
        let picker = self.picker.clone();
        let asking = self.asking.clone();
        let field_bounds = self.field_bounds.clone();
        let anchor = matches!(example, Example::Range | Example::Popup).then(|| {
            let field_bounds = field_bounds.clone();
            VirtualAnchor::Rect(Rc::new(move || field_bounds.get())).into()
        });
        let months = if example == Example::Range { 2 } else { 1 };
        let stack_months = window.viewport_size().width < px(520.);
        let content = DatePickerContent::bind(
            &self.picker,
            self.content.clone(),
            DatePickerContentProps {
                align: (example == Example::Range).then_some(Align::Center),
                side_offset: (example == Example::Popup).then(|| px(6.)),
                collision_padding: (example == Example::Popup).then(|| px(16.)),
                anchor,
                keep_mounted: example == Example::Popup,
                ..Default::default()
            },
            window,
            cx,
            move |state, calendar| {
                let mut content = panel().child(calendar_view(calendar, months, stack_months));
                if example == Example::Presets {
                    let mut presets = styles::row().flex_wrap();
                    for (id, text, start, end) in [
                        ("week", "Last 7 Days", "2026-10-10", "2026-10-16"),
                        ("month", "Last 30 Days", "2026-09-17", "2026-10-16"),
                        ("october", "This Month", "2026-10-01", "2026-10-31"),
                    ] {
                        presets = presets.child(DatePickerPreset::bind(
                            &picker,
                            DatePickerPresetProps {
                                value: selected_range(start, end),
                            },
                            |state| {
                                button(id, text, text).when(state.selected, |button| {
                                    button.bg(styles::colors().surface_2)
                                })
                            },
                        ));
                    }
                    content = content.child(presets);
                }
                if asking.get() {
                    const MESSAGE: &str = "Pick a check-out date to finish your stay.";
                    content = content.child(
                        styles::hint()
                            .id("date-picker-dismissal-hint")
                            .role(Role::Alert)
                            .aria_label(MESSAGE)
                            .a11y_synthetic_children(|tree| {
                                tree.parent_node()
                                    .set_live(gpui::accesskit::Live::Assertive);
                            })
                            .child(MESSAGE),
                    );
                }
                if state.presentation == Presentation::Sheet {
                    panel().child(content)
                } else {
                    content
                }
            },
        );
        let mut root = styles::stack()
            .child(
                styles::row()
                    .on_children_prepainted(move |children, _, _| {
                        if let Some(bounds) = children.iter().copied().reduce(|a, b| a.union(&b)) {
                            field_bounds.set(bounds);
                        }
                    })
                    .child(start)
                    .when(example.is_range(), |row| {
                        row.child(styles::hint().child("–"))
                    })
                    .children(end)
                    .children(clear)
                    .child(trigger),
            )
            .children(hint)
            .children(content);
        if example == Example::Controller {
            let set = self.picker.clone();
            let open = self.picker.clone();
            root = styles::stack()
                .child(
                    styles::row()
                        .child(
                            button("set-date", "Choose Christmas", "Choose Christmas").on_click(
                                move |_, w, cx| {
                                    set.api().set_value(
                                        DatePickerValue::Single("2026-12-25".into()),
                                        Default::default(),
                                        w,
                                        cx,
                                    );
                                },
                            ),
                        )
                        .child(button("open-calendar", "Open", "Open").on_click(
                            move |_, w, cx| {
                                open.api().set_open(true, Default::default(), w, cx);
                            },
                        )),
                )
                .child(root);
        }
        let root = self.picker.bind("date-picker-root", root);
        if example == Example::Form {
            Form::new()
                .on_submit(|data, _, _| {
                    log(format!(
                        "Submitted due={}",
                        data.get("due")
                            .and_then(crate::shared::form_text)
                            .unwrap_or("")
                    ))
                })
                .child(
                    Field::new()
                        .name("due")
                        .child(FieldLabel::new().child("Due date"))
                        .child(root)
                        .child(FieldDescription::new().child("When the invoice is due."))
                        .child(styles::field_error(
                            FieldError::new()
                                .r#match(ValidityKey::ValueMissing)
                                .child("Choose a due date."),
                        )),
                )
                .child(
                    Button::new()
                        .r#type(gpui_ui_sdk::button::ButtonType::Submit)
                        .child("Submit"),
                )
                .into_any_element()
        } else {
            root
        }
    }
}

fn selected_range(start: &str, end: &str) -> DatePickerValue {
    DatePickerValue::Range([start.into(), end.into()])
}

fn button(id: &'static str, label: &'static str, text: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_stop(true)
        .debug_selector(move || id.into())
        .rounded_sm()
        .px(px(6.))
        .py(px(2.))
        .child(text)
}

fn date_input(
    picker: &DatePicker,
    end: bool,
    label: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    DatePickerInput::bind(
        picker,
        if end { "end-date" } else { "start-date" },
        DatePickerInputProps { end },
        window,
        cx,
        |input, state| {
            let colors = styles::colors();
            input
                .aria_label(label)
                .when(end || label == "Check in", |input| input.placeholder(label))
                .w(px(if end || label == "Check in" {
                    96.
                } else {
                    106.
                }))
                .h(px(28.))
                .rounded_sm()
                .px(px(6.))
                .border_1()
                .border_color(if state.invalid {
                    colors.danger
                } else {
                    colors.line
                })
        },
    )
}

fn panel() -> Div {
    let colors = styles::colors();
    div()
        .p(px(8.))
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
}

fn calendar_view(
    calendar: gpui_ui_sdk::calendar::Calendar,
    months: usize,
    stack_months: bool,
) -> impl IntoElement {
    calendar
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(DatePickerPrevious::new().px(px(6.)).child("‹"))
                .child(
                    DatePickerHeading::new()
                        .with_state(|heading, state| heading.child(state.label.clone())),
                )
                .child(DatePickerNext::new().px(px(6.)).child("›")),
        )
        .child(
            styles::row()
                .items_start()
                .when(stack_months, |row| row.flex_col().items_center())
                .children((0..months).map(picker_grid)),
        )
}

fn picker_grid(offset: usize) -> DatePickerGrid {
    DatePickerGrid::new(offset).with_state(move |grid, state| {
        let weekdays = DatePickerWeekdays::new()
            .flex()
            .children((0..state.weekdays.len()).map(|index| {
                DatePickerWeekday::new(index)
                    .w(px(34.))
                    .text_center()
                    .with_state(|day, state| day.child(state.label.clone()))
            }));
        let weeks = state.weeks.iter().map(|week| {
            DatePickerWeek::new()
                .flex()
                .children(week.iter().map(|cell| {
                    if cell.hidden {
                        div().w(px(34.)).h(px(26.)).into_any_element()
                    } else {
                        DatePickerDay::new(&cell.date, offset)
                            .w(px(34.))
                            .h(px(26.))
                            .text_center()
                            .rounded_sm()
                            .with_state(|day, state| {
                                super::calendar::style_day(day, state).child(state.label.clone())
                            })
                            .into_any_element()
                    }
                }))
        });
        grid.child(weekdays).children(weeks)
    })
}

fn render_example(example: Example, window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("date-picker-example", cx, |window, cx| {
            Demo::new(example, window, cx)
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn date_picker_basic_opens_the_native_calendar_and_dismisses(cx: &mut TestAppContext) {
        let cx = mount("date-picker/basic", cx);
        assert!(
            nodes("TextInput", cx)
                .iter()
                .any(|node| node["label"] == "Due date")
        );
        assert!(nodes("Grid", cx).is_empty());
        press("tab alt-down", cx);
        assert!(!nodes("Grid", cx).is_empty());
        press("escape", cx);
        assert!(nodes("Grid", cx).is_empty());
    }

    #[gpui::test]
    fn date_picker_demo_variations_mount_native_inputs(cx: &mut TestAppContext) {
        for name in super::names() {
            let cx = mount(&format!("date-picker/{name}"), cx);
            let count = nodes("TextInput", cx).len();
            let range = matches!(name.as_str(), "dismissible" | "presets" | "range");
            assert_eq!(count, if range { 2 } else { 1 }, "{name}");
        }
    }

    #[gpui::test]
    fn date_picker_clear_demo_resets_the_input(cx: &mut TestAppContext) {
        let cx = mount("date-picker/clear", cx);
        assert_eq!(nodes("TextInput", cx)[0]["value"], "10/16/2026");
        click("clear-date", cx);
        assert_eq!(
            nodes("TextInput", cx)[0]["value"]
                .as_str()
                .unwrap_or_default(),
            ""
        );
    }

    #[gpui::test]
    fn date_picker_dismissible_demo_announces_a_refused_close(cx: &mut TestAppContext) {
        let cx = mount("date-picker/dismissible", cx);
        assert!(nodes("Alert", cx).is_empty());
        press("tab alt-down", cx);
        assert!(!nodes("Grid", cx).is_empty());
        press("escape", cx);
        assert!(!nodes("Grid", cx).is_empty());
        assert!(
            nodes("Alert", cx)
                .iter()
                .any(|node| { node["label"] == "Pick a check-out date to finish your stay." })
        );
    }

    #[gpui::test]
    fn date_picker_range_demo_opens_two_calendar_grids(cx: &mut TestAppContext) {
        let cx = mount("date-picker/range", cx);
        assert!(nodes("Grid", cx).is_empty());
        press("tab alt-down", cx);
        assert_eq!(nodes("Grid", cx).len(), 2);
        press("right enter", cx);
        assert_eq!(nodes("Grid", cx).len(), 2);
        assert!(
            nodes("TextInput", cx)
                .iter()
                .any(|node| node["value"] == "10/13/2026")
        );
        press("right right right enter", cx);
        assert!(nodes("Grid", cx).is_empty());
        let inputs = nodes("TextInput", cx);
        for value in ["10/13/2026", "10/16/2026"] {
            assert!(inputs.iter().any(|node| node["value"] == value));
        }
    }
}
