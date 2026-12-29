use crate::shared::{log, styles};
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Modifiers, PathBuilder, Pixels, Render,
    SharedString, Subscription, Window, canvas, div, point, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldDescription, FieldLabel},
    input::Input,
    number::{
        NumberArrows, NumberFormat, NumberFormatOptions, NumberKeyOptions, NumberNotation,
        NumberPartKind, NumberRange, NumberScale, NumberSnap, NumberStyle, ScrubEase, StepRange,
        format_number, format_number_range, format_number_to_parts, fraction_of, is_partial_number,
        parse_number, scrub_to, step_by, step_from_key, value_at,
    },
    select::{Select, SelectContent, SelectItem, SelectTrigger},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Steps,
    Scale,
    Scrub,
    Format,
    Parse,
}

const POINTS: [f64; 5] = [0., 9.5, 24., 38.5, 52.];
const SECTIONS: [&str; 5] = ["Intro", "Verse", "Chorus", "Bridge", "Outro"];
const SCALE_POSITION: NumberRange<'static> = NumberRange {
    min: 0.,
    max: 1.,
    step: 0.001,
    large_step: Some(0.1),
    small_step: None,
    snap: None,
};

struct NumberDemo {
    kind: Example,
    selected: f64,
    input: Option<SharedString>,
    locale: &'static str,
    style: &'static str,
    logarithmic: bool,
    focus: FocusHandle,
    _blur: Option<Subscription>,
    track: Rc<Cell<Bounds<Pixels>>>,
    dragging: bool,
}

fn range(example: Example) -> NumberRange<'static> {
    match example {
        Example::Steps => NumberRange {
            min: 0.,
            max: 20.,
            step: 0.5,
            large_step: Some(5.),
            small_step: Some(0.1),
            snap: None,
        },
        Example::Scrub => NumberRange {
            min: 0.,
            max: 60.,
            step: 0.1,
            large_step: Some(5.),
            small_step: None,
            snap: Some(NumberSnap {
                points: &POINTS,
                threshold: 1.5,
            }),
        },
        _ => StepRange {
            min: 1.,
            max: 180.,
            step: 1.,
        }
        .into(),
    }
}

impl NumberDemo {
    fn current(&self) -> f64 {
        self.input
            .as_ref()
            .and_then(|text| parse_number(text, Some(self.locale), None))
            .map_or(self.selected, |value| {
                scrub_to(value, range(self.kind), true, ScrubEase::default()).value
            })
    }

    fn commit(&mut self) {
        self.selected = self.current();
        self.input = None;
    }

    fn log_parse(&self) {
        if let Some(text) = &self.input {
            let locale = self.locale;
            let verdict = parse_number(text, Some(locale), None).map_or_else(
                || {
                    if is_partial_number(text, Some(locale), None, true) {
                        "keep typing".into()
                    } else {
                        "not a number".into()
                    }
                },
                |value| value.to_string(),
            );
            log(format!("“{text}” in {locale}: {verdict}"));
        }
    }

    fn scale(&self) -> NumberScale {
        if self.kind == Example::Scale && self.logarithmic {
            NumberScale::Log
        } else {
            NumberScale::Linear
        }
    }

    fn pointer(&mut self, x: Pixels, modifiers: Modifiers) {
        let bounds = self.track.get();
        if bounds.size.width > px(0.) {
            let fraction = f64::from((x - bounds.left()) / bounds.size.width);
            let range = range(self.kind);
            if self.kind == Example::Scale {
                let position = scrub_to(fraction, SCALE_POSITION, false, ScrubEase::Off).value;
                self.selected = value_at(position, range, self.scale());
                return;
            }
            let value = value_at(fraction, range, self.scale());
            self.selected = scrub_to(
                value,
                range,
                !(modifiers.control || modifiers.platform),
                ScrubEase::default(),
            )
            .value;
        }
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let options = NumberKeyOptions {
            arrows: if self.kind == Example::Steps {
                NumberArrows::Vertical
            } else {
                NumberArrows::All
            },
            ..Default::default()
        };
        let key = &event.keystroke;
        if let Some(next) = step_from_key(key, options, false) {
            let range = range(self.kind);
            self.selected = if self.kind == Example::Scale {
                let position = fraction_of(self.selected, range, self.scale());
                value_at(
                    step_by(position, next, SCALE_POSITION, false),
                    range,
                    self.scale(),
                )
            } else {
                step_by(
                    self.current(),
                    next,
                    range,
                    self.kind == Example::Steps
                        || !(key.modifiers.control || key.modifiers.platform),
                )
            };
        } else if key.key == "enter" && self.kind == Example::Steps {
            self.commit();
        } else {
            return;
        }
        self.input = None;
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

fn picker(
    label: &'static str,
    selected: &'static str,
    choices: &'static [&'static str],
    cx: &mut Context<NumberDemo>,
    change: fn(&mut NumberDemo, &'static str),
) -> impl IntoElement + use<> {
    let owner = cx.weak_entity();
    Select::new()
        .value(Some(selected))
        .on_value_change(move |value, _, _, cx| {
            if let Some(&choice) = choices.iter().find(|&&name| Some(name) == value.as_deref()) {
                let _ = owner.update(cx, |this, cx| {
                    change(this, choice);
                    cx.notify();
                });
            }
        })
        .child(styles::trigger(SelectTrigger::new().aria_label(label)).child(selected))
        .child(
            styles::content(SelectContent::new()).children(
                choices
                    .iter()
                    .map(|&name| styles::item(SelectItem::new(name)).child(name)),
            ),
        )
}

impl Render for NumberDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let colors = styles::colors();
        let mut shell = styles::stack()
            .id("number-example")
            .debug_selector(|| "number-example".to_owned());
        if matches!(kind, Example::Format | Example::Parse) {
            const STYLES: &[&str] = &["Currency", "Percent", "Compact", "Unit"];
            let locales: &[&str] = if kind == Example::Parse {
                &["en-US", "de-DE", "fr-FR", "ar-EG"]
            } else {
                &["en-US", "de-DE", "ja-JP", "zh-CN", "ar-EG", "hi-IN"]
            };
            let mut controls = styles::row().flex_wrap().child(picker(
                "Locale",
                self.locale,
                locales,
                cx,
                |this, choice| {
                    this.locale = choice;
                    if this.kind == Example::Parse {
                        this.log_parse();
                    }
                },
            ));
            if kind == Example::Format {
                controls =
                    controls.child(picker("Style", self.style, STYLES, cx, |this, choice| {
                        this.style = choice
                    }));
            }
            shell = shell.child(controls);
        }
        if kind == Example::Format {
            let (style, from, to) = match self.style {
                "Currency" => (NumberStyle::Currency("EUR".into()), 1234.5, 2500.),
                "Percent" => (NumberStyle::Percent, 0.256, 0.5),
                "Compact" => (NumberStyle::Decimal, 1_234_567., 9_800_000.),
                _ => (NumberStyle::Unit("kilometer-per-hour".into()), 88., 120.),
            };
            let options = NumberFormatOptions {
                style,
                maximum_fraction_digits: (self.style == "Percent").then_some(1),
                notation: if self.style == "Compact" {
                    NumberNotation::Compact
                } else {
                    NumberNotation::Standard
                },
                ..Default::default()
            };
            let format = Some(NumberFormat::Options(&options));
            let locale = Some(self.locale);
            shell = shell
                .child(
                    div().flex().text_xl().children(
                        format_number_to_parts(Some(from), locale, format)
                            .into_iter()
                            .map(|part| {
                                div()
                                    .when(
                                        matches!(
                                            part.kind,
                                            NumberPartKind::Fraction | NumberPartKind::Currency
                                        ),
                                        |value| value.text_color(colors.muted),
                                    )
                                    .child(part.value)
                            }),
                    ),
                )
                .child(format!(
                    "Plain  {}",
                    format_number(Some(from), locale, format)
                ))
                .child(format!(
                    "Range  {}",
                    format_number_range(from, to, locale, format)
                ));
        } else if matches!(kind, Example::Parse | Example::Steps) {
            let locale = Some(self.locale);
            let draft = self.input.clone().unwrap_or_else(|| {
                let options = NumberFormatOptions {
                    maximum_fraction_digits: Some(1),
                    ..Default::default()
                };
                format_number(
                    Some(self.selected),
                    locale,
                    Some(NumberFormat::Options(&options)),
                )
                .into()
            });
            let label = if kind == Example::Steps {
                "Quantity in kg"
            } else {
                "Amount"
            };
            let parsed = (kind == Example::Parse)
                .then(|| parse_number(&draft, locale, None))
                .flatten();
            let partial = kind == Example::Parse
                && parsed.is_none()
                && is_partial_number(&draft, locale, None, true);
            let description = if kind == Example::Steps {
                "Arrows step by 0.5, Shift by 5 and Alt by 0.1. Home and End go to 0 and 20.".into()
            } else {
                format!("Like {}", format_number(Some(9876.5), locale, None))
            };
            let owner = cx.weak_entity();
            shell = shell
                .when(kind == Example::Steps, |shell| {
                    shell.track_focus(&self.focus).capture_key_down(
                        cx.listener(|this, event, window, cx| this.key(event, window, cx)),
                    )
                })
                .child(
                    styles::field(Field::new())
                        .invalid(kind == Example::Parse && parsed.is_none() && !partial)
                        .child(styles::field_label(FieldLabel::new()).child(label))
                        .child(
                            Input::new()
                                .border_1()
                                .border_color(colors.line)
                                .rounded_md()
                                .p_1()
                                .value(draft.clone())
                                .on_value_change(move |value, _, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        this.input = Some(value.clone());
                                        if this.kind == Example::Parse {
                                            this.log_parse();
                                        }
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(FieldDescription::new().child(description)),
                );
            if kind == Example::Parse {
                let description = if let Some(value) = parsed {
                    format!("Parsed: {value}")
                } else if partial {
                    "Still typing".to_owned()
                } else {
                    "Invalid number".to_owned()
                };
                shell = shell.child(
                    div()
                        .id("number-parse-result")
                        .role(gpui::Role::Status)
                        .aria_label(description.clone())
                        .child(description),
                );
            }
        } else {
            if kind == Example::Scale {
                shell = shell.child(styles::row().children(
                    [("Linear", false), ("Log", true)].map(|(name, logarithmic)| {
                        styles::button(Button::new(), self.logarithmic == logarithmic)
                            .aria_label(name)
                            .child(name)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.logarithmic = logarithmic;
                                cx.notify();
                            }))
                    }),
                ));
                let angle = (self.selected as f32).to_radians();
                shell = shell.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let pivot = point(bounds.center().x, bounds.bottom() - px(12.));
                            for tick in [0_f32, 30., 60., 90., 120., 150., 180.] {
                                let radians = tick.to_radians();
                                let mut marker = PathBuilder::stroke(px(1.));
                                marker.move_to(
                                    pivot
                                        + point(px(radians.cos() * 68.), px(-radians.sin() * 68.)),
                                );
                                marker.line_to(
                                    pivot
                                        + point(px(radians.cos() * 73.), px(-radians.sin() * 73.)),
                                );
                                if let Ok(path) = marker.build() {
                                    window.paint_path(path, colors.muted);
                                }
                            }
                            let mut needle = PathBuilder::stroke(px(2.));
                            needle.move_to(pivot);
                            needle.line_to(
                                pivot + point(px(angle.cos() * 64.), px(-angle.sin() * 64.)),
                            );
                            if let Ok(path) = needle.build() {
                                window.paint_path(path, colors.ink);
                            }
                        },
                    )
                    .h(px(91.)),
                );
            }
            let geometry = self.track.clone();
            let position = fraction_of(self.selected, range(kind), self.scale());
            let value = if kind == Example::Scale {
                format!("{:.0}° · {:.0}% along", self.selected, position * 100.)
            } else {
                let section = POINTS
                    .iter()
                    .position(|at| (*at - self.selected).abs() < 0.0001)
                    .map_or("Between sections", |at| SECTIONS[at]);
                let seconds = NumberFormatOptions {
                    minimum_integer_digits: Some(2),
                    minimum_fraction_digits: Some(1),
                    maximum_fraction_digits: Some(1),
                    ..Default::default()
                }
                .format(Some(self.selected % 60.));
                format!("{}:{seconds} {section}", (self.selected / 60.).floor())
            };
            let handle = self.focus.clone();
            shell = shell
                .child(
                    div()
                        .id("number-track")
                        .role(gpui::Role::Slider)
                        .aria_label(if kind == Example::Scale {
                            "Rotation"
                        } else {
                            "Playhead"
                        })
                        .aria_value(value.clone())
                        .track_focus(&handle)
                        .tab_stop(true)
                        .relative()
                        .h(px(if kind == Example::Scrub { 46. } else { 24. }))
                        .child(
                            div()
                                .absolute()
                                .bottom(px(10.))
                                .w_full()
                                .h(px(4.))
                                .rounded_md()
                                .bg(colors.line),
                        )
                        .child(
                            canvas(move |bounds, _, _| geometry.set(bounds), |_, (), _, _| {})
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full(),
                        )
                        .child(
                            div()
                                .absolute()
                                .bottom(px(10.))
                                .left_0()
                                .h(px(4.))
                                .w(gpui::relative(position as f32))
                                .rounded_md()
                                .bg(colors.ink),
                        )
                        .child(
                            div()
                                .absolute()
                                .bottom(px(5.))
                                .left(gpui::relative(position as f32))
                                .ml(px(-7.))
                                .size(px(14.))
                                .rounded_full()
                                .bg(colors.ink),
                        )
                        .when(kind == Example::Scrub, |track| {
                            track.children(POINTS.into_iter().zip(SECTIONS).map(|(at, section)| {
                                div()
                                    .absolute()
                                    .top_0()
                                    .left(gpui::relative(
                                        fraction_of(at, range(kind), self.scale()) as f32,
                                    ))
                                    .text_size(px(11.))
                                    .text_color(if self.selected == at {
                                        colors.ink
                                    } else {
                                        colors.muted
                                    })
                                    .child(section)
                            }))
                        })
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                handle.focus(window, cx);
                                this.dragging = true;
                                this.pointer(event.position.x, event.modifiers);
                                cx.notify();
                            }),
                        )
                        .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                            if this.dragging
                                && event.pressed_button == Some(gpui::MouseButton::Left)
                            {
                                this.pointer(event.position.x, event.modifiers);
                                cx.notify();
                            }
                        }))
                        .on_mouse_up(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _, _, _| this.dragging = false),
                        )
                        .on_mouse_up_out(
                            gpui::MouseButton::Left,
                            cx.listener(|this, _, _, _| this.dragging = false),
                        )
                        .on_key_down(
                            cx.listener(|this, event, window, cx| this.key(event, window, cx)),
                        ),
                )
                .child(
                    div()
                        .id("number-value")
                        .role(gpui::Role::Status)
                        .aria_label(value.clone())
                        .child(value),
                );
            if kind == Example::Scrub {
                shell = shell.child(styles::hint().child("Hold ⌘ or Ctrl to scrub freely."));
            }
        }
        shell
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let focus = cx.focus_handle().tab_stop(kind != Example::Steps);
        let blur = (kind == Example::Steps).then(|| {
            cx.on_focus_out(&focus, window, |this: &mut NumberDemo, _, _, cx| {
                if this.input.is_some() {
                    this.commit();
                    cx.notify();
                }
            })
        });
        NumberDemo {
            kind,
            selected: match kind {
                Example::Steps => 2.5,
                Example::Scale => 45.,
                Example::Scrub => 17.,
                _ => 0.,
            },
            input: (kind == Example::Parse).then(|| "1.234,5".into()),
            locale: if kind == Example::Parse {
                "de-DE"
            } else {
                "en-US"
            },
            style: "Currency",
            logarithmic: true,
            focus,
            _blur: blur,
            track: Rc::new(Cell::new(Bounds::default())),
            dragging: false,
        }
    })
}
