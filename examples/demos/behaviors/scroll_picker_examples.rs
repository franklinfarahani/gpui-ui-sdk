use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    date::days_in_month,
    lists::ScrollAxis,
    lists::{ScrollPicker, ScrollPickerOption, ScrollPickerOptions, bind_scroll_picker},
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
    typed: String,
}

struct Wheels {
    mode: Example,
    wheels: Vec<Wheel>,
    picked: Vec<usize>,
    repeat: [bool; 7],
}

impl Wheels {
    fn make_wheel(
        title: &'static str,
        values: Vec<String>,
        selected: usize,
        axis: ScrollAxis,
        owner: gpui::WeakEntity<Self>,
        window: &Window,
        cx: &mut App,
    ) -> Wheel {
        let app = window.to_async(cx);
        let items = values
            .iter()
            .map(|label| ScrollPickerOption {
                label: SharedString::from(label.clone()),
                disabled: false,
            })
            .collect();
        let picker = bind_scroll_picker(
            ScrollPickerOptions {
                orientation: axis,
                on_select: Some(Rc::new(move |selected, _| {
                    let owner = owner.clone();
                    app.spawn(async move |cx| {
                        let _ = cx.update(|window, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if let Some(index) =
                                    this.wheels.iter().position(|wheel| wheel.title == title)
                                {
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
            if axis == ScrollAxis::Horizontal {
                43.
            } else {
                32.
            },
            cx,
        );
        Wheel {
            title,
            values,
            picker,
            typed: String::new(),
        }
    }

    fn choose(&mut self, wheel: usize, item: usize, window: &Window, cx: &mut Context<Self>) {
        self.picked[wheel] = item;
        if self.mode == Example::Birthday && wheel != 1 {
            let total =
                days_in_month(1930 + self.picked[2] as i32, self.picked[0] as i32 + 1) as usize;
            if self.wheels[1].values.len() != total {
                self.picked[1] = self.picked[1].min(total - 1);
                self.wheels[1] = Self::make_wheel(
                    "Day",
                    (1..=total).map(|day| day.to_string()).collect(),
                    self.picked[1],
                    ScrollAxis::Vertical,
                    cx.weak_entity(),
                    window,
                    cx,
                );
            }
        }
        log(self.summary());
        cx.notify();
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
        let mut shell = styles::stack()
            .id("scroll-wheel-demo")
            .debug_selector(|| "scroll-wheel-demo".to_owned())
            .child(match mode {
                Example::Alarm => "Alarm",
                Example::Birthday => "Date of Birth",
                Example::Pages => "Pages",
                Example::Timer => "Timer",
            })
            .child(
                div()
                    .id("wheel-state")
                    .role(gpui::Role::Status)
                    .aria_label(labels.clone())
                    .child(labels),
            );
        let horizontal = matches!(mode, Example::Pages | Example::Timer);
        let mut row = styles::row();
        for (index, wheel) in self.wheels.iter().enumerate() {
            row = row.child(
                styles::stack()
                    .id(wheel.title)
                    .role(gpui::Role::Group)
                    .aria_label(wheel.title)
                    .child(wheel.title)
                    .child(
                        div()
                            .w(px(if horizontal { 332. } else { 98. }))
                            .h(px(if horizontal { 46. } else { 143. }))
                            .child(wheel.picker.clone()),
                    )
                    .capture_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            let stroke = &event.keystroke;
                            let wheel = &mut this.wheels[index];
                            if stroke.key.chars().count() != 1 || stroke.modifiers.modified() {
                                wheel.typed.clear();
                                return;
                            }
                            let key = stroke.key.to_ascii_lowercase();
                            wheel.typed.push_str(&key);
                            let find = |prefix: &str| {
                                wheel.values.iter().position(|label| {
                                    label.to_ascii_lowercase().starts_with(prefix)
                                })
                            };
                            let selected = find(&wheel.typed).or_else(|| find(&key));
                            if let Some(selected) = selected {
                                if find(&wheel.typed).is_none() {
                                    wheel.typed = key;
                                }
                                wheel.picker.update(cx, |wheel, cx| {
                                    let _ = wheel.set_selected(selected, cx);
                                });
                                this.choose(index, selected, window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            } else {
                                wheel.typed.clear();
                            }
                        },
                    )),
            );
        }
        shell = shell.child(row);
        if mode == Example::Timer {
            shell = shell.child(styles::row().children(
                [("Tea", 3), ("Eggs", 7), ("Pasta", 11), ("Rice", 18)].map(|(name, minutes)| {
                    styles::button(Button::new(), self.picked[0] + 1 == minutes)
                        .aria_label(name)
                        .child(name)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.wheels[0].picker.update(cx, |wheel, cx| {
                                let _ = wheel.set_selected(minutes - 1, cx);
                            });
                            this.choose(0, minutes - 1, window, cx);
                        }))
                }),
            ));
        }
        if mode == Example::Alarm {
            shell = shell.child(styles::row().flex_wrap().children(
                WEEK.into_iter().enumerate().map(|(index, day)| {
                    styles::button(Button::new(), self.repeat[index])
                        .aria_label(day)
                        .child(&day[..3])
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.repeat[index] = !this.repeat[index];
                            cx.notify();
                        }))
                }),
            ));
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
                ("Period", vec!["AM".into(), "PM".into()], 0),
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
        let horizontal = matches!(mode, Example::Pages | Example::Timer);
        let picked = entries.iter().map(|(_, _, index)| *index).collect();
        let wheels = entries
            .into_iter()
            .map(|(name, values, selected)| {
                Wheels::make_wheel(
                    name,
                    values,
                    selected,
                    if horizontal {
                        ScrollAxis::Horizontal
                    } else {
                        ScrollAxis::Vertical
                    },
                    owner.clone(),
                    window,
                    cx,
                )
            })
            .collect();
        Wheels {
            mode,
            wheels,
            picked,
            repeat: [true, true, true, true, true, false, false],
        }
    })
}
