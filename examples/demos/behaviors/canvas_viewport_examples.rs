use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, PathBuilder, Render, SharedString, Subscription, Window,
    canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    canvas::{
        CanvasRect, CanvasViewport, Viewport, ViewportOptions, ViewportPadding, ViewportReason,
        create_viewport,
    },
    direct_manipulation::Point,
    direct_manipulation::ResizeBox,
    field::{Field, FieldLabel},
    input::{Input, InputController},
    platform::prepare_announcements,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Board,
    Org,
    Find,
    Fit,
    Pan,
    Photo,
    Points,
    Whiteboard,
}

impl Example {
    fn label(self) -> &'static str {
        match self {
            Self::Board => "Board",
            Self::Org => "Team chart",
            Self::Find => "Map",
            Self::Fit => "Sights",
            Self::Pan => "Signup flow",
            Self::Photo => "Photo",
            Self::Points => "Dots",
            Self::Whiteboard => "Whiteboard",
        }
    }

    fn elements(self) -> &'static [(&'static str, f64, f64)] {
        match self {
            Self::Board => &[
                ("Plan the launch", 24., 24.),
                ("Write the copy", 144., 80.),
                ("Ship it", 40., 136.),
                ("Found me", 520., 320.),
            ],
            Self::Org => &[
                ("Maya Chen", 340., 0.),
                ("Leo Park", 68., 84.),
                ("Ana Silva", 340., 84.),
                ("Sam Reed", 680., 84.),
                ("Ivy Tran", 0., 168.),
                ("Tom Ruiz", 136., 168.),
                ("Raj Patel", 272., 168.),
                ("Zoe Kim", 408., 168.),
                ("Kai Berg", 544., 168.),
                ("Uma Diaz", 680., 168.),
            ],
            Self::Find => &[
                ("Harbor", 112., 88.),
                ("East lighthouse", 760., 96.),
                ("South lighthouse", 120., 640.),
                ("West lighthouse", -560., 80.),
                ("North lighthouse", 104., -480.),
            ],
            Self::Fit => &[
                ("Museum", 24., 24.),
                ("Park", 260., 120.),
                ("Market", 80., 260.),
                ("Tower", 520., 60.),
                ("Harbor", 640., 380.),
            ],
            Self::Pan => &[
                ("Form sent", 24., 24.),
                ("Check email", 200., 96.),
                ("Send welcome", 376., 24.),
                ("Remind later", 376., 168.),
            ],
            Self::Photo => &[("Lake trail", 240., 145.)],
            Self::Points => &[],
            Self::Whiteboard => &[
                ("Ideas", 28., 40.),
                ("Next steps", 158., 114.),
                ("To discuss", 310., 52.),
            ],
        }
    }
}

struct Item {
    label: String,
    at: Point,
    focus: FocusHandle,
    _reveal: Option<Subscription>,
}

impl Item {
    fn rect(&self) -> CanvasRect {
        CanvasRect {
            left: self.at.x,
            top: self.at.y,
            right: self.at.x + 120.,
            bottom: self.at.y + 44.,
        }
    }
}

struct World {
    kind: Example,
    viewport: CanvasViewport,
    measure: Rc<Cell<ResizeBox>>,
    focus: FocusHandle,
    search: InputController,
    searching: bool,
    query: SharedString,
    match_at: Option<usize>,
    items: Vec<Item>,
    selected: Option<usize>,
    drag_item: Option<(usize, Point)>,
    blank_press: bool,
}

fn window_point(position: gpui::Point<gpui::Pixels>) -> Point {
    Point {
        x: f64::from(position.x),
        y: f64::from(position.y),
    }
}

impl World {
    fn install_item(
        &mut self,
        label: String,
        at: Point,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = self.items.len();
        let focus = cx.focus_handle().tab_stop(true);
        let reveal = matches!(self.kind, Example::Org | Example::Fit).then(|| {
            cx.on_focus(&focus, window, move |this, _, cx| {
                if let Some(item) = this.items.get(index) {
                    this.viewport
                        .reveal(item.rect(), None, ViewportReason::FocusIn);
                    cx.notify();
                }
            })
        });
        self.items.push(Item {
            label,
            at,
            focus,
            _reveal: reveal,
        });
    }

    fn fit(&mut self) {
        let mut rect = CanvasRect {
            left: f64::INFINITY,
            top: f64::INFINITY,
            right: f64::NEG_INFINITY,
            bottom: f64::NEG_INFINITY,
        };
        for item in &self.items {
            let bounds = item.rect();
            rect.left = rect.left.min(bounds.left);
            rect.top = rect.top.min(bounds.top);
            rect.right = rect.right.max(bounds.right);
            rect.bottom = rect.bottom.max(bounds.bottom);
        }
        self.viewport
            .fit(rect, Some(ViewportPadding::uniform(20.)), Some(1.));
    }

    fn find_next(&mut self) {
        let needle = self.query.trim().to_lowercase();
        if needle.is_empty() {
            return;
        }
        let start = self.match_at.map_or(0, |at| at + 1);
        self.match_at = (0..self.items.len())
            .map(|offset| (start + offset) % self.items.len())
            .find(|index| self.items[*index].label.to_lowercase().contains(&needle));
        if let Some(index) = self.match_at {
            self.viewport
                .reveal(self.items[index].rect(), None, ViewportReason::FindInPage);
        }
    }

    fn down(&mut self, point: Point, allowed: bool) {
        self.blank_press = self.viewport.pointer_down(0, point, allowed);
    }

    fn up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let moved = self.viewport.pointer_up(0);
        if self.blank_press && !moved {
            self.selected = None;
        }
        self.drag_item = None;
        self.blank_press = false;
        if moved {
            window.prevent_default();
        }
        cx.notify();
    }
}

impl Render for World {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let colors = styles::colors();
        let transform = self.viewport.get();
        let z = transform.zoom;
        let anchor = self.measure.clone();
        let edges = match kind {
            Example::Org => &[
                (0, 1),
                (0, 2),
                (0, 3),
                (1, 4),
                (1, 5),
                (2, 6),
                (2, 7),
                (2, 8),
                (3, 9),
            ][..],
            Example::Pan => &[(0, 1), (1, 2), (1, 3)][..],
            _ => &[],
        }
        .iter()
        .map(|&(from, to)| (self.items[from].at, self.items[to].at))
        .collect::<Vec<_>>();
        let mut frame = div()
            .id("viewport-frame")
            .debug_selector(|| "viewport-frame".to_owned())
            .role(gpui::Role::Group)
            .aria_label(kind.label())
            .track_focus(&self.focus)
            .tab_stop(true)
            .relative()
            .w_full()
            .h(px(250.))
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_2)
            .child(
                canvas(
                    move |bounds, _, _| {
                        anchor.set(ResizeBox {
                            x: f64::from(bounds.origin.x),
                            y: f64::from(bounds.origin.y),
                            width: f64::from(bounds.size.width),
                            height: f64::from(bounds.size.height),
                        });
                    },
                    move |bounds, (), window, _| {
                        let resolve = |x: f64, y: f64| {
                            gpui::point(
                                bounds.origin.x + px((transform.x + x * z) as f32),
                                bounds.origin.y + px((transform.y + y * z) as f32),
                            )
                        };
                        for (from, to) in edges {
                            let (a, b) = if kind == Example::Org {
                                (
                                    resolve(from.x + 60., from.y + 44.),
                                    resolve(to.x + 60., to.y),
                                )
                            } else {
                                (
                                    resolve(from.x + 120., from.y + 22.),
                                    resolve(to.x, to.y + 22.),
                                )
                            };
                            let mut line = PathBuilder::stroke(px(1.5));
                            line.move_to(a);
                            if kind == Example::Org {
                                let middle = (a.y + b.y) / 2.;
                                line.line_to(gpui::point(a.x, middle));
                                line.line_to(gpui::point(b.x, middle));
                            } else {
                                let middle = (a.x + b.x) / 2.;
                                line.line_to(gpui::point(middle, a.y));
                                line.line_to(gpui::point(middle, b.y));
                            }
                            line.line_to(b);
                            if let Ok(path) = line.build() {
                                window.paint_path(path, colors.muted);
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .on_scroll(cx.listener(|this, event, window, cx| {
                if this.viewport.wheel(event).is_some() {
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_pinch(cx.listener(|this, event, window, cx| {
                if this.viewport.pinch(event).is_some() {
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.down(window_point(event.position), true);
                    this.focus.focus(window, cx);
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Middle,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                    this.down(window_point(event.position), true);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                let point = window_point(event.position);
                if let Some((index, offset)) = this.drag_item {
                    let at = this.viewport.to_canvas(point);
                    this.items[index].at = Point {
                        x: at.x - offset.x,
                        y: at.y - offset.y,
                    };
                    cx.notify();
                } else if this.viewport.pointer_move(0, point).is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| this.up(window, cx)),
            )
            .on_mouse_up(
                gpui::MouseButton::Middle,
                cx.listener(|this, _, window, cx| this.up(window, cx)),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| this.up(window, cx)),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "space" && this.focus.is_focused(window) {
                    this.viewport.set_space_held(true);
                }
                if this.viewport.keydown(event, None, window, cx) {
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, _| {
                if event.keystroke.key == "space" {
                    this.viewport.set_space_held(false);
                }
            }))
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                if event.click_count() != 2 {
                    return;
                }
                if let gpui::ClickEvent::Mouse(event) = event {
                    let point = window_point(event.up.position);
                    if this.kind == Example::Points {
                        let at = this.viewport.to_canvas(point);
                        let label = format!("Point {:.0}, {:.0}", at.x, at.y);
                        this.install_item(label, at, window, cx);
                    } else if this.kind == Example::Photo {
                        this.viewport
                            .zoom_by(1.8, Some(point), ViewportReason::Imperative);
                    }
                    cx.notify();
                }
            }));
        if kind == Example::Photo {
            frame = frame.child(
                div()
                    .absolute()
                    .left(px(transform.x as f32))
                    .top(px(transform.y as f32))
                    .w(px((510. * z) as f32))
                    .h(px((250. * z) as f32))
                    .bg(gpui::rgb(0xa9cee0))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .w_full()
                            .h(px((110. * z) as f32))
                            .bg(gpui::rgb(0x538a87)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px((85. * z) as f32))
                            .top(px((30. * z) as f32))
                            .w(px((160. * z) as f32))
                            .h(px((130. * z) as f32))
                            .rounded_full()
                            .bg(gpui::rgb(0x627b87)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px((223. * z) as f32))
                            .top(px((27. * z) as f32))
                            .w(px((104. * z) as f32))
                            .h(px((126. * z) as f32))
                            .rounded_full()
                            .bg(gpui::rgb(0x758b92)),
                    ),
            );
        }
        for (index, item) in self.items.iter().enumerate() {
            let focused = self.selected == Some(index) || self.match_at == Some(index);
            let point = Point {
                x: transform.x + item.at.x * z,
                y: transform.y + item.at.y * z,
            };
            let handle = item.focus.clone();
            let dot = kind == Example::Points;
            frame = frame.child(
                div()
                    .id(("viewport-item", index))
                    .role(if dot {
                        gpui::Role::Label
                    } else {
                        gpui::Role::Button
                    })
                    .aria_label(item.label.clone())
                    .aria_selected(focused)
                    .when(!dot, |tag| tag.track_focus(&handle).tab_stop(true))
                    .absolute()
                    .left(px(point.x as f32))
                    .top(px(point.y as f32))
                    .min_w(px(if dot { 20. } else { (120. * z) as f32 }))
                    .min_h(px(if dot { 18. } else { (44. * z) as f32 }))
                    .text_size(px(if dot { 12. } else { (13. * z) as f32 }))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .p_1()
                    .bg(if focused { colors.line } else { colors.paper })
                    .child(item.label.clone())
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            let point = window_point(event.position);
                            if this.viewport.is_panning() {
                                this.down(point, false);
                            } else {
                                this.selected = Some(index);
                                if this.kind == Example::Whiteboard {
                                    let at = this.viewport.to_canvas(point);
                                    let item = &this.items[index];
                                    this.drag_item = Some((
                                        index,
                                        Point {
                                            x: at.x - item.at.x,
                                            y: at.y - item.at.y,
                                        },
                                    ));
                                }
                                if !dot {
                                    handle.focus(window, cx);
                                }
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let mut actions = styles::row().flex_wrap();
        for (action, label) in [
            ("out", "Zoom out"),
            ("in", "Zoom in"),
            (
                "fit",
                if kind == Example::Org {
                    "Show Everyone"
                } else {
                    "Fit"
                },
            ),
            ("left", "Pan left"),
            ("right", "Pan right"),
            (
                "reset",
                if kind == Example::Board {
                    "Reset View"
                } else {
                    "Reset"
                },
            ),
        ] {
            actions = actions.child(
                styles::button(Button::new(), false)
                    .aria_label(label)
                    .child(label)
                    .on_click(cx.listener(move |this: &mut Self, _, _, cx| {
                        match action {
                            "out" | "in" => {
                                this.viewport.zoom_by(
                                    if action == "in" { 1.2 } else { 1. / 1.2 },
                                    None,
                                    ViewportReason::Imperative,
                                );
                            }
                            "fit" => this.fit(),
                            "left" | "right" => {
                                this.viewport.pan_by(
                                    Point {
                                        x: if action == "left" { 60. } else { -60. },
                                        y: 0.,
                                    },
                                    ViewportReason::Imperative,
                                );
                            }
                            _ => {
                                this.viewport
                                    .set_viewport(Viewport::default(), ViewportReason::Imperative);
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        if kind == Example::Whiteboard {
            actions = actions.child(
                styles::button(Button::new(), false)
                    .aria_label("Add Note")
                    .child("Add Note")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let visible = this.viewport.visible();
                        let point = Point {
                            x: (visible.left + visible.right) / 2. - 60.,
                            y: (visible.top + visible.bottom) / 2. - 22.,
                        };
                        this.install_item("New note".to_owned(), point, window, cx);
                        cx.notify();
                    })),
            );
        }
        let input = cx.weak_entity();
        styles::stack()
            .id("viewport-demo")
            .capture_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    if kind != Example::Find {
                        return;
                    }
                    let key = &event.keystroke;
                    if key.key == "f" && (key.modifiers.control || key.modifiers.platform) {
                        this.searching = true;
                        let search = this.search.clone();
                        window.on_next_frame(move |window, cx| search.focus(window, cx));
                    } else if key.key == "enter" && this.searching {
                        this.find_next();
                    } else {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .when(self.searching, |view| {
                view.child(
                    Field::new()
                        .child(FieldLabel::new().child("Find in map"))
                        .child(
                            Input::new()
                                .controller(&self.search)
                                .value(self.query.clone())
                                .on_value_change(move |value, _, _, cx| {
                                    let _ = input.update(cx, |this, cx| {
                                        this.query = value.clone();
                                        this.match_at = None;
                                        this.find_next();
                                        cx.notify();
                                    });
                                }),
                        ),
                )
            })
            .child(frame)
            .child(actions)
            .child(prepare_announcements(window, cx))
            .child(
                div()
                    .id("viewport-status")
                    .role(gpui::Role::Status)
                    .aria_label(format!("Zoom {}%", (z * 100.).round()))
                    .child(format!("{}%", (z * 100.).round())),
            )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let measure = Rc::new(Cell::new(ResizeBox {
            x: 0.,
            y: 0.,
            width: 480.,
            height: 250.,
        }));
        let geometry = measure.clone();
        let viewport = create_viewport(ViewportOptions {
            surface: Some(Rc::new(move || Some(geometry.get()))),
            ..Default::default()
        });
        let mut world = World {
            kind,
            viewport,
            measure,
            focus: cx.focus_handle().tab_stop(true),
            search: InputController::new(),
            searching: false,
            query: SharedString::default(),
            match_at: None,
            items: Vec::new(),
            selected: None,
            drag_item: None,
            blank_press: false,
        };
        for &(label, x, y) in kind.elements() {
            world.install_item(label.to_owned(), Point { x, y }, window, cx);
        }
        if kind == Example::Org {
            world.fit();
        }
        world
    })
}
