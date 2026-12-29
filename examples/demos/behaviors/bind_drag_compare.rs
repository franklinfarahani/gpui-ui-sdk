// Adapted from UI SDK's bind-drag-compare example and its SVG artwork (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, FocusHandle, PathBuilder, Pixels, Point, Render, Subscription, Window,
    canvas, div, fill, point, prelude::*, px, relative, rgb, size,
};
use gpui_ui_sdk::drag_and_drop::{BindDragOptions, DragBinding};
use std::{cell::Cell, rc::Rc};

struct Look {
    label: &'static str,
    sky: u32,
    sun: u32,
    far: u32,
    near: u32,
    sea: u32,
    hull: u32,
}

const ORIGINAL: Look = Look {
    label: "Original photo: a sailboat below two hills on a gray morning",
    sky: 0xc3c8cf,
    sun: 0xdcdfe3,
    far: 0x9aa1ab,
    near: 0x7b838e,
    sea: 0xa7afb9,
    hull: 0x646b75,
};

const EDITED: Look = Look {
    label: "Edited photo: the same sailboat and hills in a warm sunrise",
    sky: 0xfbc98e,
    sun: 0xfff4d6,
    far: 0xe58f6c,
    near: 0x7a5a80,
    sea: 0x3f83a8,
    hull: 0x7a3b2e,
};

fn photo(look: &Look, bounds: Bounds<Pixels>, window: &mut Window) {
    let unit = bounds.size.width / 320.;
    let at = |x: f32, y: f32| bounds.origin + point(unit * x, unit * y);
    window.paint_quad(fill(bounds, rgb(look.sky)));
    let sun = Bounds::new(at(210., 44.), size(unit * 44., unit * 44.));
    window.paint_quad(fill(sun, rgb(look.sun)).corner_radii(unit * 22.));
    let mut shape = |color, points: &[(f32, f32)]| {
        let mut path = PathBuilder::fill();
        path.move_to(at(points[0].0, points[0].1));
        for &(x, y) in &points[1..] {
            path.line_to(at(x, y));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    };
    shape(
        look.far,
        &[
            (0., 122.),
            (86., 48.),
            (144., 110.),
            (188., 74.),
            (320., 136.),
            (320., 180.),
            (0., 180.),
        ],
    );
    shape(
        look.near,
        &[
            (0., 136.),
            (72., 108.),
            (138., 132.),
            (200., 112.),
            (320., 142.),
            (320., 180.),
            (0., 180.),
        ],
    );
    shape(
        look.sea,
        &[(0., 142.), (320., 142.), (320., 180.), (0., 180.)],
    );
    shape(
        look.hull,
        &[(84., 160.), (104., 160.), (100., 166.), (88., 166.)],
    );
    shape(0xffffff, &[(94., 158.), (94., 144.), (102., 156.)]);
}

struct Compare {
    position: f32,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    focus: FocusHandle,
    binding: DragBinding,
    _activation: Subscription,
}

impl Compare {
    fn move_to(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.bounds.get();
        if bounds.size.width > px(0.) {
            self.position = ((point.x - bounds.left()) / bounds.size.width * 100.).clamp(0., 100.);
            cx.notify();
        }
    }
}

impl Render for Compare {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let split = self.position / 100.;
        let measure = self.bounds.clone();
        let focus = self.focus.clone();
        let scene = |look: &'static Look, original: bool| {
            div()
                .id(if original { "original" } else { "edited" })
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .role(gpui::Role::Image)
                .aria_label(look.label)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let mut clip = bounds;
                            let width = bounds.size.width * split;
                            if original {
                                clip.size.width = width;
                            } else {
                                clip.origin.x += width;
                                clip.size.width -= width;
                            }
                            if clip.size.width > px(0.) {
                                window.with_content_mask(
                                    Some(gpui::ContentMask { bounds: clip }),
                                    |window| {
                                        photo(look, bounds, window);
                                    },
                                );
                            }
                        },
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .h_full()
                        .overflow_hidden()
                        .when(original, |badge| badge.left_0().w(relative(split)))
                        .when(!original, |badge| badge.right_0().w(relative(1. - split)))
                        .child(
                            div()
                                .absolute()
                                .top_3()
                                .whitespace_nowrap()
                                .when(original, |badge| badge.left_3())
                                .when(!original, |badge| badge.right_3())
                                .rounded_md()
                                .bg(colors.surface_1)
                                .text_color(colors.ink)
                                .text_xs()
                                .px_2()
                                .py_1()
                                .child(if original { "Original" } else { "Edited" }),
                        ),
                )
        };
        let value = self.position.round();
        let slider = div()
            .id("drag-handle")
            .debug_selector(|| "drag-handle".to_owned())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .role(gpui::Role::Slider)
            .aria_label("Original shown")
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .aria_numeric_value(value as f64)
            .aria_value(format!("{value}%"))
            .track_focus(&self.focus)
            .tab_stop(true)
            .cursor_ew_resize()
            .child(
                canvas(
                    move |bounds, _, _| measure.set(bounds),
                    move |bounds, (), window, _| {
                        let x = bounds.left() + bounds.size.width * split;
                        let rule = Bounds::new(
                            point(x - px(1.), bounds.top()),
                            size(px(2.), bounds.size.height),
                        );
                        window.paint_quad(fill(rule, colors.surface_1));
                        let half = px(16.).min(bounds.size.width / 2.);
                        let x = x.clamp(bounds.left() + half, bounds.right() - half);
                        let y = bounds.center().y;
                        let grip =
                            Bounds::new(point(x - half, y - half), size(half * 2., half * 2.));
                        if focus.is_focused(window) && window.last_input_was_keyboard() {
                            window.paint_quad(
                                fill(grip.dilate(px(4.)), colors.surface_1).corner_radii(px(10.)),
                            );
                            window.paint_quad(
                                fill(grip.dilate(px(1.)), colors.ink).corner_radii(px(7.)),
                            );
                        }
                        window.paint_quad(fill(grip, colors.surface_1).corner_radii(px(6.)));
                        for sign in [-1., 1.] {
                            let mut path = PathBuilder::stroke(px(1.7));
                            path.move_to(point(x + px(3. * sign), y - px(4.)));
                            path.line_to(point(x + px(7. * sign), y));
                            path.line_to(point(x + px(3. * sign), y + px(4.)));
                            if let Ok(path) = path.build() {
                                window.paint_path(path, colors.ink);
                            }
                        }
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    if !window.default_prevented() && this.binding.press(event) {
                        this.focus.focus(window, cx);
                        this.move_to(event.position, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "left" | "down" => -5.,
                    "right" | "up" => 5.,
                    "home" => -100.,
                    "end" => 100.,
                    _ => return,
                };
                this.position = (this.position.round() + step).clamp(0., 100.);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }));
        div()
            .relative()
            .w_full()
            .aspect_ratio(16. / 9.)
            .overflow_hidden()
            .rounded_lg()
            .child(scene(&EDITED, false))
            .child(scene(&ORIGINAL, true))
            .child(slider)
            .child(self.binding.listener())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions::default(),
            window,
            cx,
            |_: &mut Compare, _, _, _| true,
            |this, sample, _, cx| this.move_to(gpui::point(sample.x, sample.y), cx),
            |_, _, _, _| {},
        );
        Compare {
            position: 50.,
            bounds: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            binding,
            _activation: activation,
        }
    })
}
