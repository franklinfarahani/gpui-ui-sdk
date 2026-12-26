use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Modifiers, PathBuilder, Pixels, Render,
    SharedString, Window, canvas, div, point, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    field::{Field, FieldLabel},
    input::Input,
    number::{
        NumberArrows, NumberFormat, NumberFormatOptions, NumberKeyOptions, NumberPartKind,
        NumberRange, NumberScale, NumberSnap, NumberStyle, ScrubEase, StepRange, format_number,
        format_number_range, format_number_to_parts, fraction_of, is_partial_number, parse_number,
        scrub_to, step_by, step_from_key, value_at,
    },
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

const LOCALES: [&str; 7] = [
    "en-US", "de-DE", "fr-FR", "ja-JP", "zh-CN", "ar-EG", "hi-IN",
];
const POINTS: [f64; 5] = [0., 9.5, 24., 38.5, 52.];
const SECTIONS: [&str; 5] = ["Intro", "Verse", "Chorus", "Bridge", "Outro"];

struct NumberDemo {
    kind: Example,
    selected: f64,
    input: Option<SharedString>,
    locale: usize,
    style: usize,
    logarithmic: bool,
    focus: FocusHandle,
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
        let locale = Some(LOCALES[self.locale]);
        let current = self
            .input
            .as_ref()
            .and_then(|text| parse_number(text, locale, None))
            .unwrap_or(self.selected);
        if let Some(next) = step_from_key(key, options, false) {
            self.selected = step_by(
                current,
                next,
                range(self.kind),
                !(key.modifiers.control || key.modifiers.platform),
            );
        } else if key.key == "enter" && self.kind == Example::Steps {
            self.selected = scrub_to(current, range(self.kind), false, ScrubEase::default()).value;
        } else {
            return;
        }
        self.input = None;
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for NumberDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let colors = styles::colors();
        let mut shell = styles::stack()
            .id("number-example")
            .debug_selector(|| "number-example".to_owned());
        if matches!(kind, Example::Format | Example::Parse) {
            let locales: &[usize] = if kind == Example::Parse {
                &[0, 1, 2, 5]
            } else {
                &[0, 1, 3, 4, 5, 6]
            };
            shell = shell.child(
                styles::row()
                    .flex_wrap()
                    .children(locales.iter().copied().map(|index| {
                        styles::button(Button::new(), self.locale == index)
                            .aria_label(LOCALES[index])
                            .child(LOCALES[index])
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.locale = index;
                                cx.notify();
                            }))
                    })),
            );
        }
        if kind == Example::Format {
            let formats = ["Currency", "Percent", "Compact", "Unit"];
            shell = shell.child(styles::row().children(formats.into_iter().enumerate().map(
                |(index, name)| {
                    styles::button(Button::new(), self.style == index)
                        .aria_label(name)
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.style = index;
                            cx.notify();
                        }))
                },
            )));
            let (style, from, to, unit) = match self.style {
                0 => (NumberStyle::Currency("EUR".into()), 1234.5, 2500., ""),
                1 => (NumberStyle::Percent, 0.256, 0.5, ""),
                2 => (NumberStyle::Decimal, 1.234567, 9.8, "M"),
                _ => (
                    NumberStyle::Unit("kilometer-per-hour".into()),
                    88.,
                    120.,
                    "",
                ),
            };
            let options = NumberFormatOptions {
                style,
                maximum_fraction_digits: Some(1),
                ..Default::default()
            };
            let format = Some(NumberFormat::Options(&options));
            let locale = Some(LOCALES[self.locale]);
            shell = shell
                .child(
                    div()
                        .flex()
                        .text_xl()
                        .children(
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
                        )
                        .child(unit),
                )
                .child(format!(
                    "{}{unit}",
                    format_number_range(from, to, locale, format)
                ));
        } else if matches!(kind, Example::Parse | Example::Steps) {
            let draft = self.input.clone().unwrap_or_else(|| {
                format_number(Some(self.selected), Some(LOCALES[self.locale]), None).into()
            });
            let label = if kind == Example::Steps {
                "Quantity"
            } else {
                "Amount"
            };
            let owner = cx.weak_entity();
            shell =
                shell
                    .when(kind == Example::Steps, |shell| {
                        shell.capture_key_down(
                            cx.listener(|this, event, window, cx| this.key(event, window, cx)),
                        )
                    })
                    .child(Field::new().child(FieldLabel::new().child(label)).child(
                        Input::new().value(draft.clone()).on_value_change(
                            move |value, _, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.input = Some(value.clone());
                                    cx.notify();
                                });
                            },
                        ),
                    ));
            if kind == Example::Parse {
                let locale = Some(LOCALES[self.locale]);
                let description = if let Some(value) = parse_number(&draft, locale, None) {
                    format!("Parsed: {value}")
                } else if is_partial_number(&draft, locale, None, true) {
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
                    .map_or("", |at| SECTIONS[at]);
                format!(
                    "{}:{:04.1} {section}",
                    (self.selected / 60.).floor(),
                    self.selected % 60.
                )
            };
            let handle = self.focus.clone();
            shell = shell
                .child(
                    div()
                        .id("number-track")
                        .role(gpui::Role::Slider)
                        .aria_label(if kind == Example::Scale {
                            "Angle"
                        } else {
                            "Playhead"
                        })
                        .track_focus(&handle)
                        .tab_stop(true)
                        .relative()
                        .h(px(26.))
                        .rounded_md()
                        .bg(colors.surface_2)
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
                                .top_0()
                                .left_0()
                                .h_full()
                                .w(gpui::relative(position as f32))
                                .rounded_md()
                                .bg(colors.line),
                        )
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
        }
        shell
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| NumberDemo {
        kind,
        selected: match kind {
            Example::Steps => 2.5,
            Example::Scale => 45.,
            Example::Scrub => 17.,
            _ => 0.,
        },
        input: (kind == Example::Parse).then(|| "1.234,5".into()),
        locale: usize::from(kind == Example::Parse),
        style: 0,
        logarithmic: true,
        focus: cx.focus_handle().tab_stop(true),
        track: Rc::new(Cell::new(Bounds::default())),
        dragging: false,
    })
}
