use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    date::{days_in_month, weekday},
    lists::ScrollAxis,
    lists::{ScrollPicker, ScrollPickerOption, ScrollPickerOptions, bind_scroll_picker},
    text::{Typeahead, create_typeahead, is_typeahead_key},
    toggle::{Toggle, ToggleGroup, ToggleGroupOptions, ToggleOptions},
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Alarm,
    Birthday,
    Pages,
    Timer,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEK: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

struct Wheel {
    title: &'static str,
    values: Vec<String>,
    picker: Entity<ScrollPicker>,
    typeahead: Typeahead,
}

struct Wheels {
    mode: Example,
    wheels: Vec<Wheel>,
    picked: Vec<usize>,
    repeat: Vec<SharedString>,
    wanted_day: usize,
    elapsed: Box<dyn Fn() -> std::time::Duration>,
}

impl Wheels {
    fn make_wheel(
        (title, mut values, selected): (&'static str, Vec<String>, usize),
        available: Option<usize>,
        mode: Example,
        owner: gpui::WeakEntity<Self>,
        window: &Window,
        cx: &mut App,
    ) -> Wheel {
        let app = window.to_async(cx);
        let count = available.unwrap_or(values.len());
        let items = values
            .iter()
            .enumerate()
            .map(|(index, label)| ScrollPickerOption {
                label: SharedString::from(label.clone()),
                disabled: index >= count,
            })
            .collect();
        let picker = bind_scroll_picker(
            ScrollPickerOptions {
                orientation: match mode {
                    Example::Pages | Example::Timer => ScrollAxis::Horizontal,
                    _ => ScrollAxis::Vertical,
                },
                on_select: Some(Rc::new(move |selected, _| {
                    let owner = owner.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if let Some(index) = this.wheels.iter().position(|wheel| {
                                    // A deferred day change can outlive its month.
                                    wheel.title == title && selected < wheel.values.len()
                                }) {
                                    this.choose(index, selected, window, cx);
                                }
                            });
                        });
                    })
                    .detach();
                })),
            },
            items,
            Some(selected),
            match mode {
                Example::Timer => 12.,
                Example::Pages => 43.,
                Example::Birthday => 36.,
                Example::Alarm => 40.,
            },
            cx,
        );
        style_picker(&picker, title, cx);
        values.truncate(count);
        Wheel {
            title,
            values,
            picker,
            typeahead: create_typeahead(None),
        }
    }

    fn choose(&mut self, wheel: usize, item: usize, window: &Window, cx: &mut Context<Self>) {
        self.picked[wheel] = item;
        if self.mode == Example::Birthday {
            if wheel == 1 {
                self.wanted_day = item;
            } else {
                let total =
                    days_in_month(1930 + self.picked[2] as i32, self.picked[0] as i32 + 1) as usize;
                if self.wheels[1].values.len() != total {
                    self.picked[1] = self.wanted_day.min(total - 1);
                    self.wheels[1] = Self::make_wheel(
                        (
                            "Day",
                            (1..=31).map(|day| day.to_string()).collect(),
                            self.picked[1],
                        ),
                        Some(total),
                        self.mode,
                        cx.weak_entity(),
                        window,
                        cx,
                    );
                }
            }
        }
        if self.mode == Example::Pages {
            log(self.summary());
        }
        cx.notify();
    }

    fn hint(&self) -> String {
        match self.mode {
            Example::Alarm => {
                let days = WEEK
                    .into_iter()
                    .filter(|day| self.repeat.iter().any(|value| value == day))
                    .collect::<Vec<_>>();
                match days.as_slice() {
                    [] => "Once".into(),
                    ["Saturday", "Sunday"] => "Weekends".into(),
                    days if days == &WEEK[..5] => "Weekdays".into(),
                    days if days.len() == 7 => "Every day".into(),
                    _ => days
                        .iter()
                        .map(|day| &day[..3])
                        .collect::<Vec<_>>()
                        .join(", "),
                }
            }
            Example::Birthday => {
                let date = format!(
                    "{}-{:02}-{:02}",
                    1930 + self.picked[2],
                    self.picked[0] + 1,
                    self.picked[1] + 1
                );
                format!("Born on a {}", WEEK[(weekday(&date) as usize + 6) % 7])
            }
            Example::Timer => "Up to an hour".into(),
            Example::Pages => String::new(),
        }
    }

    fn summary(&self) -> String {
        let value = |index: usize| self.wheels[index].values[self.picked[index]].as_str();
        match self.mode {
            Example::Alarm => format!("{}:{} {}", value(0), value(1), value(2)),
            Example::Birthday => format!("{} {}, {}", value(0), value(1), value(2)),
            Example::Pages => format!("Page {}", value(0)),
            Example::Timer => format!("{} min", value(0)),
        }
    }
}

impl Render for Wheels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode;
        let labels = self.summary();
        let colors = styles::colors();
        let mut shell =
            styles::stack()
                .gap_2()
                .px_3()
                .id("scroll-wheel-demo")
                .debug_selector(|| "scroll-wheel-demo".to_owned())
                .when(mode != Example::Pages, |shell| {
                    shell.child(
                        styles::row()
                            .justify_between()
                            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(
                                match mode {
                                    Example::Alarm => "Wake Up",
                                    Example::Birthday => "Date of Birth",
                                    Example::Timer => "Timer",
                                    Example::Pages => unreachable!(),
                                },
                            ))
                            .child(div().text_sm().text_color(colors.muted).child(self.hint())),
                    )
                })
                .child(
                    div()
                        .id("wheel-state")
                        .role(gpui::Role::Status)
                        .aria_label(labels.clone())
                        .map(|status| match mode {
                            Example::Timer => status
                                .flex()
                                .items_baseline()
                                .justify_center()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(40.))
                                        .line_height(px(46.))
                                        .child((self.picked[0] + 1).to_string()),
                                )
                                .child("min"),
                            _ => status.absolute().size_0(),
                        }),
                );
        let horizontal = matches!(mode, Example::Pages | Example::Timer);
        let mut row = styles::row()
            .id("wheel-group")
            .justify_center()
            .when(mode == Example::Alarm, |row| {
                row.role(gpui::Role::Group).aria_label("Time")
            });
        for (index, wheel) in self.wheels.iter().enumerate() {
            if mode == Example::Alarm && index == 1 {
                row = row.child(":");
            }
            row = row.child(
                div()
                    .id(wheel.title)
                    .relative()
                    .map(|box_| match mode {
                        Example::Timer => box_.h(px(64.)),
                        Example::Pages => box_.h(px(48.)),
                        Example::Birthday => {
                            box_.h(px(180.)).w(px(if index == 0 { 112. } else { 56. }))
                        }
                        Example::Alarm => box_.h(px(200.)).w(px(64.)),
                    })
                    .when(horizontal, |wheel| wheel.w_full().min_w_0())
                    .child(wheel.picker.clone())
                    .when(mode == Example::Timer, |ruler| {
                        ruler.child(
                            div()
                                .absolute()
                                .left(gpui::relative(0.5))
                                .top_0()
                                .h(px(40.))
                                .w(px(2.))
                                .bg(colors.ink),
                        )
                    })
                    .capture_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            if window.default_prevented() || !is_typeahead_key(event) {
                                return;
                            }
                            let stroke = &event.keystroke;
                            let key = stroke.key_char.as_deref().unwrap_or(&stroke.key);
                            let ch = if key == "space" {
                                ' '
                            } else {
                                key.chars().next().unwrap()
                            };
                            let wheel = &mut this.wheels[index];
                            if let Some(selected) = wheel.typeahead.search(
                                &wheel.values,
                                Some(this.picked[index]),
                                ch,
                                (this.elapsed)(),
                            ) {
                                wheel.picker.update(cx, |wheel, cx| {
                                    wheel.set_selected(selected, cx);
                                });
                                this.choose(index, selected, window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        },
                    )),
            );
        }
        shell = shell.child(row);
        if mode == Example::Timer {
            shell = shell.child(
                styles::row()
                    .id("presets")
                    .justify_center()
                    .role(gpui::Role::Group)
                    .aria_label("Presets")
                    .children([("Tea", 3), ("Eggs", 7), ("Pasta", 11), ("Rice", 18)].map(
                        |(name, minutes)| {
                            let pressed = self.picked[0] + 1 == minutes;
                            Button::new()
                                .id(name)
                                .aria_label(name)
                                .render(move |props, _, _, _| {
                                    props
                                        .apply(
                                            div()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(colors.line)
                                                .px_3()
                                                .py_1()
                                                .when(pressed, |button| {
                                                    button.bg(colors.ink).text_color(colors.paper)
                                                })
                                                .child(name),
                                        )
                                        .aria_toggled(pressed.into())
                                })
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.wheels[0].picker.update(cx, |wheel, cx| {
                                        let _ = wheel.set_selected(minutes - 1, cx);
                                    });
                                    this.choose(0, minutes - 1, window, cx);
                                }))
                        },
                    )),
            );
        }
        if mode == Example::Alarm {
            let owner = cx.weak_entity();
            shell = shell.child(
                ToggleGroup::with_options(ToggleGroupOptions {
                    multiple: true,
                    value: Some(self.repeat.clone()),
                    on_value_change: Some(Rc::new(move |days, _, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.repeat = days.to_vec();
                            cx.notify();
                        });
                    })),
                    ..Default::default()
                })
                .aria_label("Repeat")
                .flex()
                .justify_center()
                .gap_1()
                .children(WEEK.map(|day| {
                    Toggle::with_options(ToggleOptions {
                        value: Some(day.into()),
                        ..Default::default()
                    })
                    .id(day)
                    .aria_label(day)
                    .size_8()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .with_state(move |button, state| {
                        button.when(state.pressed, |button| {
                            button.bg(colors.ink).text_color(colors.paper)
                        })
                    })
                    .child(&day[..1])
                })),
            );
        }
        shell
    }
}

pub(crate) fn open(mode: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let owner = cx.weak_entity();
        let numbers = |start: usize, end: usize| {
            (start..=end)
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
        };
        let entries = match mode {
            Example::Alarm => vec![
                ("Hour", numbers(1, 12), 6),
                (
                    "Minute",
                    (0..60).map(|item| format!("{item:02}")).collect(),
                    30,
                ),
                ("AM or PM", vec!["AM".into(), "PM".into()], 0),
            ],
            Example::Birthday => vec![
                (
                    "Month",
                    MONTHS.iter().map(|name| (*name).to_owned()).collect(),
                    2,
                ),
                ("Day", numbers(1, 31), 30),
                ("Year", numbers(1930, 2025), 62),
            ],
            Example::Pages => vec![("Page", numbers(1, 40), 0)],
            Example::Timer => vec![("Minutes", numbers(1, 60), 17)],
        };
        let picked = entries.iter().map(|(_, _, index)| *index).collect();
        let wheels = entries
            .into_iter()
            .map(|entry| Wheels::make_wheel(entry, None, mode, owner.clone(), window, cx))
            .collect();
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Wheels {
            mode,
            wheels,
            picked,
            repeat: WEEK[..5].iter().copied().map(Into::into).collect(),
            wanted_day: 30,
            elapsed: Box::new(move || executor.now().duration_since(start)),
        }
    })
}

pub(super) fn style_picker(picker: &Entity<ScrollPicker>, title: &'static str, cx: &mut App) {
    picker.update(cx, |picker, cx| {
        picker.set_label(title, cx);
        picker.set_option_renderer(
            move |option, offset| {
                let colors = styles::colors();
                let distance = offset.abs() as f32;
                if title == "Minutes" {
                    let major = option
                        .label
                        .parse::<usize>()
                        .is_ok_and(|value| value % 5 == 0);
                    let height = if major { 26. } else { 16. };
                    let scale = 1. + (4. - distance).max(0.) * 0.15;
                    return div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_between()
                        .child(div().w(px(1.)).h(px(height * scale)).bg(if major {
                            colors.ink
                        } else {
                            colors.line
                        }))
                        .when(major, |tick| {
                            tick.child(
                                div()
                                    .text_xs()
                                    .whitespace_nowrap()
                                    .text_color(colors.muted)
                                    .child(option.label.clone()),
                            )
                        });
                }
                div()
                    .size_full()
                    .rounded_md()
                    .when(title != "Page", |row| row.text_size(px(18.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(distance < 0.5, |row| {
                        row.bg(colors.tint).font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .opacity(if option.disabled {
                        0.28
                    } else {
                        (1. - distance * 0.18).max(0.5)
                    })
                    .child(option.label.clone())
            },
            cx,
        );
    });
}
