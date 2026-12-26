use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, MouseButton, Pixels, Point, Render, ScrollHandle, Task,
    Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    motion::{
        SectorOptions, VelocityOptions, VelocityTracker, create_velocity_tracker, project_distance,
        rubber_band, sector_of, solve_spring,
    },
};
use std::time::Duration;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Fan,
    Sheet,
    Band,
    Sector,
    Refresh,
    Radial,
}

const SPEEDS: [&str; 4] = ["Off", "Low", "Medium", "High"];
const SIZES: [&str; 3] = ["Collapsed", "Half open", "Open"];
const PLACES: [&str; 4] = [
    "Little Fern Café · Coffee · 200 m",
    "Riverside Park · Park · 450 m",
    "Night Market · Food · 600 m",
    "Corner Books · Books · 800 m",
];
const MESSAGES: [&str; 4] = [
    "Lunch on Friday?",
    "Your invoice is ready",
    "Design review notes",
    "Welcome aboard",
];
const ACTIVITY: [&str; 8] = [
    "Maya commented on Launch plan · 2m",
    "Leo closed 3 tasks in Website · 15m",
    "Priya uploaded Brand colors.pdf · 1h",
    "Sam moved Onboarding to Review · 2h",
    "Ana joined the team · 3h",
    "Kai renamed Sprint 12 · 5h",
    "Noor replied to your comment · 1d",
    "Tom archived Old roadmap · 1d",
];
const UPDATES: [&str; 3] = [
    "Leo assigned you Pricing copy · Now",
    "Maya liked your update · Now",
    "Sam shared Q3 goals · Now",
];
const REACTIONS: [&str; 6] = ["Like", "Celebrate", "Laugh", "Fire", "Sad", "Love"];
const BOARD_ACTIONS: [&str; 6] = ["Note", "Text", "Shape", "Image", "Link", "Comment"];

struct Drag {
    start: Point<Pixels>,
    before: f64,
    velocity: VelocityTracker,
}

struct Gestures {
    example: Example,
    clock: Box<dyn Fn() -> f64>,
    drag: Option<Drag>,
    position: f64,
    index: usize,
    sector: Option<usize>,
    menu_open: bool,
    chosen: Vec<usize>,
    refreshes: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    animation: Option<Task<()>>,
}

impl Gestures {
    fn marks(&self) -> &'static [f64] {
        match self.example {
            Example::Fan => &[0., 46., 92., 138.],
            Example::Sheet => &[0., 52., 104.],
            _ => &[0.],
        }
    }

    fn draw_position(example: Example, delta: Point<Pixels>) -> f64 {
        let pixels = |value| f64::from(f32::from(value));
        match example {
            Example::Fan => pixels(delta.x),
            Example::Sheet => -pixels(delta.y),
            _ => pixels(delta.y),
        }
    }

    fn at_point(&mut self, point: Point<Pixels>) {
        let Some(drag) = &mut self.drag else { return };
        let delta = point - drag.start;
        if matches!(self.example, Example::Radial | Example::Sector) {
            self.sector = sector_of(
                f64::from(f32::from(delta.x)),
                f64::from(f32::from(delta.y)),
                6,
                SectorOptions {
                    dead_zone: 24.,
                    start: if self.example == Example::Sector {
                        1. / 12.
                    } else {
                        0.
                    },
                },
            );
            return;
        }
        let displacement = Self::draw_position(self.example, delta);
        let raw = drag.before + displacement;
        drag.velocity.add((self.clock)(), raw);
        let upper = match self.example {
            Example::Fan => 138.,
            Example::Sheet => 104.,
            _ => 56.,
        };
        self.position = if raw > upper {
            upper + rubber_band(raw - upper, upper)
        } else if raw < 0. && matches!(self.example, Example::Fan | Example::Sheet) {
            -rubber_band(-raw, upper)
        } else {
            raw.max(0.)
        };
    }

    fn settle(&mut self, target: f64, velocity: f64, cx: &mut Context<Self>) {
        self.animation = None;
        if cx.reduce_motion() {
            self.position = target;
            cx.notify();
            return;
        }
        let spring = solve_spring(0.34, 0.82, self.position - target, velocity);
        let executor = cx.background_executor().clone();
        let start = executor.now();
        self.animation = Some(cx.spawn(async move |view, cx| {
            let stop = f64::from(spring.settle_time());
            loop {
                executor.timer(Duration::from_millis(16)).await;
                let elapsed = executor.now().duration_since(start).as_secs_f64() * 1000.;
                let complete = elapsed >= stop;
                if view
                    .update(cx, |this, cx| {
                        this.position = if complete {
                            target
                        } else {
                            target + spring.position(elapsed)
                        };
                        cx.notify();
                    })
                    .is_err()
                    || complete
                {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn release(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        self.at_point(point);
        let Some(drag) = self.drag.take() else { return };
        let delta = point - drag.start;
        if matches!(self.example, Example::Radial | Example::Sector) {
            if let Some(sector) = self.sector {
                self.chosen.push(sector);
            }
            self.menu_open = false;
            cx.notify();
        } else if matches!(self.example, Example::Band | Example::Refresh) {
            let speed = drag.velocity.velocity((self.clock)());
            if self.position >= 52. {
                self.refreshes += 1;
            }
            self.settle(0., speed, cx);
        } else {
            let velocity = drag.velocity.velocity((self.clock)());
            let tap = Self::draw_position(self.example, delta).abs() < 4.;
            let marks = self.marks();
            let projected = self.position + project_distance(velocity, 0.99);
            self.index = if tap && self.example == Example::Sheet {
                usize::from(self.index == 0)
            } else {
                marks
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        (*a - projected).abs().total_cmp(&(*b - projected).abs())
                    })
                    .unwrap()
                    .0
            };
            self.settle(marks[self.index], velocity, cx);
        }
    }

    fn key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if matches!(self.example, Example::Fan | Example::Sheet) {
            let marks = self.marks();
            self.index = match key {
                "up" | "right" => (self.index + 1).min(marks.len() - 1),
                "down" | "left" => self.index.saturating_sub(1),
                "home" => 0,
                "end" => marks.len() - 1,
                _ => return false,
            };
            self.settle(marks[self.index], 0., cx);
        } else if matches!(self.example, Example::Sector | Example::Radial) {
            match key {
                "escape" if self.menu_open => self.menu_open = false,
                "left" | "up" if self.menu_open => {
                    self.sector = Some((self.sector.unwrap_or(0) + 5) % 6)
                }
                "right" | "down" if self.menu_open => {
                    self.sector = Some((self.sector.unwrap_or(5) + 1) % 6)
                }
                "enter" if self.menu_open => {
                    self.chosen.push(self.sector.unwrap_or(0));
                    self.menu_open = false;
                }
                "enter" => {
                    self.menu_open = true;
                    self.sector = Some(0);
                }
                _ => return false,
            }
            cx.notify();
        } else {
            return false;
        }
        true
    }
}

impl Render for Gestures {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = styles::colors();
        let kind = self.example;
        let radial = matches!(kind, Example::Radial | Example::Sector);
        let value = match kind {
            Example::Fan => SPEEDS[self.index],
            Example::Sheet => SIZES[self.index],
            Example::Band | Example::Refresh => {
                if self.position >= 52. {
                    "Release to refresh"
                } else {
                    "Pull to refresh"
                }
            }
            Example::Radial => "Moodboard",
            Example::Sector => "Reactions",
        };
        let actions = if kind == Example::Sector {
            &REACTIONS
        } else {
            &BOARD_ACTIONS
        };
        let mut handle = div()
            .id("gesture-handle")
            .debug_selector(|| "gesture-handle".into())
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(if matches!(kind, Example::Fan | Example::Sheet) {
                gpui::Role::Slider
            } else {
                gpui::Role::Group
            })
            .aria_label(match kind {
                Example::Fan => "Fan speed",
                Example::Sheet => "Sheet size",
                _ => value,
            })
            .aria_value(value)
            .border_1()
            .border_color(palette.line)
            .rounded_md()
            .p_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    if this.example == Example::Refresh && this.scroll.offset().y < px(0.) {
                        return;
                    }
                    this.animation = None;
                    let mut velocity = create_velocity_tracker(VelocityOptions::default());
                    velocity.add((this.clock)(), this.position);
                    this.drag = Some(Drag {
                        start: event.position,
                        before: this.position,
                        velocity,
                    });
                    if radial {
                        this.menu_open = true;
                        this.sector = None;
                    }
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                this.at_point(event.position);
                if this.drag.is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.release(event.position, cx)
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
                    this.release(event.position, cx)
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if this.key(event.keystroke.key.as_str(), cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }));

        let mut shell = styles::stack();
        if radial {
            handle = handle.h(px(162.)).relative().child(value).children(
                (self.menu_open || kind == Example::Sector).then(|| {
                    div()
                        .absolute()
                        .inset_0()
                        .children(actions.iter().enumerate().map(|(index, label)| {
                            let angle = (index as f32 / 6.
                                + if kind == Example::Sector {
                                    1. / 12.
                                } else {
                                    0.
                                })
                                * std::f32::consts::TAU;
                            let view = cx.weak_entity();
                            div()
                                .id(("sector", index))
                                .absolute()
                                .left(px(79. + angle.sin() * 57.))
                                .top(px(69. - angle.cos() * 51.))
                                .role(gpui::Role::Button)
                                .aria_label(*label)
                                .border_1()
                                .border_color(palette.line)
                                .rounded_md()
                                .px_1()
                                .when(self.sector == Some(index), |d| d.bg(palette.surface_2))
                                .child(*label)
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.chosen.push(index);
                                        this.menu_open = false;
                                        cx.notify();
                                    });
                                })
                        }))
                }),
            );
            let latest = self.chosen.last().map(|choice| actions[*choice]);
            shell = shell.child(handle).children(latest.map(|latest| {
                div()
                    .id("gesture-result")
                    .role(gpui::Role::Status)
                    .aria_label(latest)
                    .child(latest)
            }));
        } else if kind == Example::Fan {
            shell = shell.child(
                handle.child(value).child(
                    div()
                        .relative()
                        .h_3()
                        .rounded_full()
                        .bg(palette.line)
                        .child(
                            div()
                                .absolute()
                                .left(px(self.position as f32))
                                .top_0()
                                .size_3()
                                .rounded_full()
                                .bg(palette.ink),
                        ),
                ),
            );
        } else if kind == Example::Sheet {
            shell = shell.child("Nearby").child(handle.child(value)).child(
                div()
                    .h(px(28. + self.position.max(0.) as f32))
                    .id("nearby-list")
                    .overflow_y_scroll()
                    .children(PLACES.map(|label| div().py_1().text_sm().child(label))),
            );
        } else {
            let view = cx.weak_entity();
            shell = shell
                .child(
                    styles::row()
                        .child(if kind == Example::Refresh {
                            "Activity"
                        } else {
                            "Inbox"
                        })
                        .child(
                            styles::button(Button::new(), false)
                                .child("Refresh")
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.refreshes += 1;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    handle
                        .track_scroll(&self.scroll)
                        .overflow_y_scroll()
                        .h(px(146.))
                        .child(
                            div()
                                .text_xs()
                                .h(px(20. + self.position as f32))
                                .child(value),
                        )
                        .children((kind == Example::Refresh).then(|| {
                            let count = if self.refreshes == 0 {
                                0
                            } else if self.refreshes == 1 {
                                2
                            } else {
                                3
                            };
                            styles::stack()
                                .children(UPDATES.into_iter().take(count).rev())
                                .children(ACTIVITY)
                        }))
                        .children((kind == Example::Band).then(|| {
                            styles::stack()
                                .children((self.refreshes > 0).then_some("Inbox refreshed"))
                                .children(MESSAGES)
                        })),
                );
        }
        shell
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Gestures {
            example,
            clock: Box::new(move || executor.now().duration_since(start).as_secs_f64() * 1000.),
            drag: None,
            position: 0.,
            index: 0,
            sector: None,
            menu_open: false,
            chosen: Vec::new(),
            refreshes: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            animation: None,
        }
    })
}
