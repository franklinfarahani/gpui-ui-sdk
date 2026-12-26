// Adapted from UI SDK's position chart example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, Pixels, Render, Window, canvas, div, point, prelude::*, px,
};
use gpui_ui_sdk::platform::{Align, PhysicalSide, PositionOptions, Side, VirtualAnchor, position};
use std::{cell::Cell, rc::Rc};

const DAYS: [(&str, &str, u32); 7] = [
    ("Mon", "Monday", 820),
    ("Tue", "Tuesday", 1240),
    ("Wed", "Wednesday", 980),
    ("Thu", "Thursday", 1460),
    ("Fri", "Friday", 1720),
    ("Sat", "Saturday", 1310),
    ("Sun", "Sunday", 1580),
];

fn number(value: u32) -> String {
    if value < 1000 {
        value.to_string()
    } else {
        format!("{},{:03}", value / 1000, value % 1000)
    }
}

fn x(day: usize) -> f32 {
    (day as f32 + 0.5) / DAYS.len() as f32
}

fn y(day: usize) -> f32 {
    1. - DAYS[day].2 as f32 / 2000.
}

struct Visitors {
    day: usize,
    hovered: bool,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for Visitors {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let day = self.day;
        let chart_bounds = self.bounds.clone();
        let anchor_bounds = self.bounds.clone();
        let (_, name, count) = DAYS[day];
        let tip = (self.hovered || self.focus.is_focused(window)).then(|| {
            position(
                VirtualAnchor::Rect(Rc::new(move || {
                    let bounds = anchor_bounds.get();
                    let center = point(
                        bounds.origin.x + bounds.size.width * x(day),
                        bounds.origin.y + bounds.size.height * y(day),
                    );
                    Bounds::new(center, gpui::size(px(0.), px(0.)))
                })),
                move |geometry, _, _| {
                    let delta = day.checked_sub(1).map(|previous| {
                        let ratio = count as f64 / f64::from(DAYS[previous].2) - 1.;
                        format!("{:+.0}% from {}", ratio * 100., DAYS[previous].0)
                    });
                    let arrow_offset = geometry.arrow_offset - px(3.);
                    let arrow = div().absolute().size(px(6.)).bg(colors.ink);
                    let arrow = if geometry.side == PhysicalSide::Top {
                        arrow.left(arrow_offset).bottom(px(-5.))
                    } else {
                        arrow.left(arrow_offset).top(px(-5.))
                    };
                    div()
                        .id("visitors-tooltip")
                        .debug_selector(|| "visitors-tooltip".to_string())
                        .role(gpui::Role::Tooltip)
                        .relative()
                        .flex()
                        .flex_col()
                        .bg(colors.ink)
                        .text_color(colors.paper)
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .child(name)
                        .child(format!("{} visitors", number(count)))
                        .children(delta)
                        .child(arrow)
                        .into_any_element()
                },
                PositionOptions {
                    side: Side::Top,
                    align: Align::Center,
                    side_offset: px(8.),
                    ..Default::default()
                },
                None,
            )
        });

        let chart = div()
            .id("visitors-chart")
            .track_focus(&self.focus)
            .role(gpui::Role::Slider)
            .aria_label("Visitors by day")
            .aria_min_numeric_value(1.)
            .aria_max_numeric_value(7.)
            .aria_numeric_value((day + 1) as f64)
            .aria_value(format!("{name}, {} visitors", number(count)))
            .relative()
            .w_full()
            .h(px(112.))
            .cursor(gpui::CursorStyle::Crosshair)
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .child(
                canvas(
                    move |bounds, _, _| chart_bounds.set(bounds),
                    move |bounds, (), window, _| {
                        let at = |i: usize| {
                            point(
                                bounds.origin.x + bounds.size.width * x(i),
                                bounds.origin.y + bounds.size.height * y(i),
                            )
                        };
                        let mut line = gpui::PathBuilder::stroke(px(2.));
                        let mut area = gpui::PathBuilder::fill();
                        line.move_to(at(0));
                        area.move_to(point(at(0).x, bounds.bottom()));
                        area.line_to(at(0));
                        for i in 1..DAYS.len() {
                            line.line_to(at(i));
                            area.line_to(at(i));
                        }
                        area.line_to(point(at(DAYS.len() - 1).x, bounds.bottom()));
                        area.close();
                        if let Ok(path) = area.build() {
                            window.paint_path(path, colors.ink.opacity(0.08));
                        }
                        if let Ok(path) = line.build() {
                            window.paint_path(path, colors.ink);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children((0..DAYS.len()).map(|i| {
                div()
                    .absolute()
                    .left(gpui::relative(x(i)))
                    .top(gpui::relative(y(i)))
                    .size(px(if i == day { 9. } else { 6. }))
                    .rounded_full()
                    .border_1()
                    .border_color(colors.ink)
                    .bg(if i == day { colors.ink } else { colors.paper })
            }))
            .on_hover(cx.listener(|this, hovering, _, cx| {
                this.hovered = *hovering;
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                let bounds = this.bounds.get();
                let portion =
                    f32::from(event.position.x - bounds.origin.x) / f32::from(bounds.size.width);
                this.day = ((portion * DAYS.len() as f32).floor() as usize).min(DAYS.len() - 1);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                this.day = match event.keystroke.key.as_str() {
                    "left" => this.day.saturating_sub(1),
                    "right" => (this.day + 1).min(DAYS.len() - 1),
                    "home" => 0,
                    "end" => DAYS.len() - 1,
                    _ => return,
                };
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }));
        styles::stack()
            .child("Visitors this week")
            .child(number(DAYS.iter().map(|(_, _, visits)| visits).sum()))
            .child(chart)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .children(DAYS.map(|(day, _, _)| day)),
            )
            .children(tip)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Visitors {
        day: 0,
        hovered: false,
        focus: cx.focus_handle().tab_stop(true),
        bounds: Rc::default(),
    })
}
