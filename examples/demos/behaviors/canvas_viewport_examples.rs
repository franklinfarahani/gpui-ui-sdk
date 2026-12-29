use crate::shared::{log, styles};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, PathBuilder, Render, SharedString, Subscription,
    Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    canvas::{
        CanvasRect, CanvasViewport, Viewport, ViewportKey, ViewportOptions, ViewportPadding,
        ViewportReason, create_viewport,
    },
    direct_manipulation::{
        AnnouncementPriority, Move, MoveOptions, Point, Pointer, ResizeBox, create_move,
    },
    field::{Field, FieldLabel},
    input::{Input, InputController, create_input_controller},
    platform::{AnnounceOptions, AnnouncePriority, announce, prepare_announcements},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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

    fn subtitle(self, index: usize) -> Option<&'static str> {
        (self == Self::Org).then(|| {
            [
                "CEO",
                "Design",
                "Engineering",
                "Sales",
                "Brand",
                "Product",
                "Web",
                "Mobile",
                "Data",
                "Accounts",
            ][index]
        })
    }

    fn item_size(self) -> (f64, f64) {
        match self {
            Self::Fit => (96., 28.),
            Self::Pan => (104., 36.),
            Self::Whiteboard => (120., 72.),
            _ => (120., 44.),
        }
    }

    fn padding(self) -> ViewportPadding {
        let padding = ViewportPadding::uniform(16.);
        if self == Self::Pan {
            ViewportPadding {
                bottom: 64.,
                ..padding
            }
        } else {
            padding
        }
    }

    fn actions(self) -> &'static [(&'static str, &'static str)] {
        const ZOOM_OUT: (&str, &str) = ("out", "Zoom out");
        const ZOOM_IN: (&str, &str) = ("in", "Zoom in");
        const FIT: (&str, &str) = ("fit", "Fit");
        match self {
            Self::Board | Self::Find => &[("reset", "Reset View")],
            Self::Org => &[ZOOM_OUT, ZOOM_IN, ("fit", "Show Everyone")],
            Self::Fit => &[
                FIT,
                ZOOM_OUT,
                ZOOM_IN,
                ("reset", "100%"),
                ("left", "Pan left"),
                ("right", "Pan right"),
            ],
            Self::Pan => &[FIT, ZOOM_OUT, ZOOM_IN],
            Self::Photo => &[ZOOM_OUT, ZOOM_IN, ("reset", "Reset")],
            Self::Points | Self::Whiteboard => &[],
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
            Self::Photo | Self::Points => &[],
            Self::Whiteboard => &[
                ("User interviews", -128., -96.),
                ("Pricing page", 8., -56.),
                ("Launch plan", -72., 24.),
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
    fn rect(&self, kind: Example) -> CanvasRect {
        item_rect(kind, self.at)
    }
}

fn item_rect(kind: Example, at: Point) -> CanvasRect {
    let (width, height) = kind.item_size();
    CanvasRect {
        left: at.x,
        top: at.y,
        right: at.x + width,
        bottom: at.y + height,
    }
}

struct NoteMovement {
    model: Move,
    scale: Rc<Cell<f64>>,
    announcement: Rc<RefCell<Option<(String, AnnouncementPriority)>>>,
    pressed: bool,
}

impl NoteMovement {
    fn new() -> Self {
        let scale = Rc::new(Cell::new(1.));
        let zoom = scale.clone();
        let announcement = Rc::new(RefCell::new(None));
        let pending = announcement.clone();
        let model = create_move(
            Default::default(),
            MoveOptions {
                scale: Some(Box::new(move || zoom.get())),
                step: Some(Box::new(|| 8.)),
                label: Some(Box::new(|key| {
                    let notes = Example::Whiteboard.elements();
                    key.parse::<usize>()
                        .ok()
                        .and_then(|index| notes.get(index))
                        .map_or("New note", |(label, _, _)| *label)
                        .to_owned()
                })),
                announce: Some(Box::new(move |message, priority| {
                    *pending.borrow_mut() = Some((message, priority));
                })),
                ..Default::default()
            },
        );
        Self {
            model,
            scale,
            announcement,
            pressed: false,
        }
    }

    fn announce(&self, window: &Window, cx: &mut App) {
        if let Some((message, priority)) = self.announcement.borrow_mut().take() {
            let priority = match priority {
                AnnouncementPriority::Assertive => AnnouncePriority::Assertive,
                AnnouncementPriority::Polite => AnnouncePriority::Polite,
            };
            announce(
                message,
                AnnounceOptions {
                    priority,
                    window: Some(window.window_handle()),
                },
                cx,
            );
        }
    }

    fn cancel(&mut self) {
        self.model.cancel();
        self.pressed = false;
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
    movement: Option<NoteMovement>,
    _activation: Subscription,
    _focus_out: Subscription,
    blank_press: bool,
    initialized: bool,
}

fn snap_note(value: f64) -> f64 {
    (value / 8. + 0.5).floor() * 8.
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
        if let Some(movement) = &mut self.movement {
            let mut positions = movement.model.positions().into_owned();
            positions.insert(index.to_string(), at);
            movement.model.sync_positions(positions);
        }
        let focus = cx.focus_handle().tab_stop(true);
        let reveal = matches!(
            self.kind,
            Example::Org | Example::Fit | Example::Pan | Example::Whiteboard
        )
        .then(|| {
            cx.on_focus(&focus, window, move |this, _, cx| {
                if let Some(item) = this.items.get(index) {
                    let rect = item_rect(this.kind, this.item_position(index, item.at));
                    this.viewport.reveal(
                        rect,
                        (this.kind != Example::Whiteboard).then(|| this.kind.padding()),
                        ViewportReason::FocusIn,
                    );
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
            let bounds = item.rect(self.kind);
            rect.left = rect.left.min(bounds.left);
            rect.top = rect.top.min(bounds.top);
            rect.right = rect.right.max(bounds.right);
            rect.bottom = rect.bottom.max(bounds.bottom);
        }
        self.viewport.fit(
            rect,
            Some(self.kind.padding()),
            (self.kind == Example::Fit).then_some(1.),
            ViewportReason::Imperative,
        );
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
            self.viewport.reveal(
                self.items[index].rect(self.kind),
                None,
                ViewportReason::FindInPage,
            );
        }
    }

    fn item_position(&self, index: usize, initial: Point) -> Point {
        self.movement
            .as_ref()
            .and_then(|movement| {
                let key = index.to_string();
                let at = *movement.model.positions().get(&key)?;
                let offset = movement.model.style(&key).unwrap_or_default();
                Some(Point {
                    x: at.x + offset.x,
                    y: at.y + offset.y,
                })
            })
            .unwrap_or(initial)
    }

    fn cancel_drag(&mut self) {
        self.viewport.cancel();
        if let Some(movement) = &mut self.movement {
            movement.cancel();
        }
        self.blank_press = false;
    }

    fn select_step(&mut self, selected: Option<usize>) {
        if self.kind == Example::Pan && self.selected != selected {
            self.selected = selected;
            if let Some(index) = selected {
                let value = ["form", "check", "welcome", "remind"][index];
                log(format!("Selected {value}"));
            } else {
                log("Nothing selected");
            }
        }
    }

    fn up(&mut self, event: &gpui::MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(movement) = &mut self.movement
            && movement.pressed
        {
            movement.pressed = false;
            let had_draft = movement.model.draft().is_some();
            movement.model.pointer_up(Pointer::from(event));
            movement.announce(window, cx);
            if had_draft {
                window.prevent_default();
            }
            cx.notify();
            return;
        }
        let moved = self.viewport.pointer_up(0);
        if self.blank_press && !moved {
            self.select_step(None);
        }
        self.blank_press = false;
        if moved {
            window.prevent_default();
        }
        cx.notify();
    }

    fn move_pointer(
        &mut self,
        event: &gpui::MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(movement) = &mut self.movement
            && movement.pressed
        {
            match event.pressed_button {
                Some(gpui::MouseButton::Left) => {
                    movement.scale.set(self.viewport.get().zoom);
                    movement.model.pointer_move(event.into());
                }
                None => {
                    movement.pressed = false;
                    movement.model.pointer_up(event.into());
                    movement.announce(window, cx);
                }
                _ => return,
            }
            cx.notify();
        } else if self.blank_press {
            if event.pressed_button.is_none() {
                self.cancel_drag();
                cx.notify();
            } else if self
                .viewport
                .pointer_move(gpui::PlatformInput::MouseMove(event.clone()))
                .is_some()
            {
                cx.notify();
            }
        }
    }
}

// The viewBox and paths come from the upstream viewport-photo example.
fn paint_lake(bounds: gpui::Bounds<gpui::Pixels>, window: &mut Window) {
    use gpui::{Bounds, fill, point, rgb, size};
    let dx = bounds.size.width / 272.;
    let dy = bounds.size.height / 184.;
    let at = |x: f32, y: f32| bounds.origin + point(dx * x, dy * y);
    let rect = |x, y, w: f32, h: f32| Bounds::new(at(x, y), size(dx * w, dy * h));
    window.paint_quad(fill(rect(176., 42., 40., 40.), rgb(0xf9f1dc)).corner_radii(dx * 20.));
    let mut shape = |color, vertices: &[(f32, f32)]| {
        let mut path = PathBuilder::fill();
        path.move_to(at(vertices[0].0, vertices[0].1));
        for &(x, y) in &vertices[1..] {
            path.line_to(at(x, y));
        }
        path.close();
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    };
    shape(
        0x8a9bb0,
        &[
            (0., 120.),
            (70., 44.),
            (122., 104.),
            (158., 70.),
            (272., 136.),
            (272., 184.),
            (0., 184.),
        ],
    );
    shape(
        0xf4f6f8,
        &[(70., 44.), (84., 60.), (74., 64.), (66., 58.), (58., 66.)],
    );
    shape(
        0x5d7388,
        &[
            (0., 132.),
            (58., 106.),
            (118., 128.),
            (174., 110.),
            (272., 136.),
            (272., 184.),
            (0., 184.),
        ],
    );
    shape(
        0x9cc3d6,
        &[(0., 140.), (272., 140.), (272., 184.), (0., 184.)],
    );
    shape(
        0x86b2c8,
        &[(0., 140.), (272., 140.), (272., 144.), (0., 144.)],
    );
    shape(
        0x7a3b2e,
        &[(120., 158.), (134., 158.), (131., 162.), (123., 162.)],
    );
    shape(0xffffff, &[(127., 158.), (127., 149.), (132., 156.)]);
    window.paint_quad(fill(rect(229.5, 126., 1., 8.), rgb(0x3d3d3d)));
    window.paint_quad(fill(rect(220., 122., 20., 6.), rgb(0xffffff)));
}

fn coordinates(x: f64, y: f64) -> String {
    // Match Math.round for negative half steps as well as positive ones.
    format!("{}, {}", (x + 0.5).floor(), (y + 0.5).floor())
}

impl Render for World {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let colors = styles::colors();
        let transform = self.viewport.get();
        let z = transform.zoom;
        let anchor = self.measure.clone();
        let initial_view = (!self.initialized).then(|| cx.weak_entity());
        let points_view = (kind == Example::Points).then(|| cx.weak_entity());
        let moving = cx.weak_entity();
        let (item_width, item_height) = kind.item_size();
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
            .when(kind == Example::Photo, |frame| {
                frame.aspect_ratio(272. / 184.)
            })
            .when(kind != Example::Photo, |frame| {
                frame.h(px(match kind {
                    Example::Whiteboard | Example::Org => 320.,
                    _ => 288.,
                }))
            })
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_2)
            .child(
                canvas(
                    move |bounds, window, _| {
                        let previous = anchor.replace(ResizeBox {
                            x: f64::from(bounds.origin.x),
                            y: f64::from(bounds.origin.y),
                            width: f64::from(bounds.size.width),
                            height: f64::from(bounds.size.height),
                        });
                        let size = anchor.get();
                        if let Some(owner) = points_view
                            && (previous.width != size.width || previous.height != size.height)
                        {
                            window.on_next_frame(move |_, cx| {
                                let _ = owner.update(cx, |_, cx| cx.notify());
                            });
                        }
                        // WASM can lay out the demo before the iframe has a width.
                        if let Some(owner) = initial_view
                            && bounds.size.width > px(0.)
                        {
                            window.on_next_frame(move |_, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    let size = this.measure.get();
                                    if this.initialized || size.width <= 0. {
                                        return;
                                    }
                                    this.initialized = true;
                                    // Focus can reveal an item before the first measured frame.
                                    if this.viewport.get() != Viewport::default() {
                                        return;
                                    }
                                    let center = Viewport {
                                        x: size.width / 2.,
                                        y: size.height / 2.,
                                        zoom: 1.,
                                    };
                                    let start = if kind == Example::Org {
                                        Viewport {
                                            x: center.x - 400.,
                                            y: 48.,
                                            ..center
                                        }
                                    } else {
                                        center
                                    };
                                    this.viewport
                                        .set_viewport(start, ViewportReason::Imperative);
                                    cx.notify();
                                });
                            });
                        }
                    },
                    move |bounds, (), window, _| {
                        let moving = moving.clone();
                        window.on_mouse_event(
                            move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                                if phase.capture() {
                                    let _ = moving.update(cx, |this, cx| {
                                        this.move_pointer(event, window, cx)
                                    });
                                }
                            },
                        );
                        let resolve = |x: f64, y: f64| {
                            gpui::point(
                                bounds.origin.x + px((transform.x + x * z) as f32),
                                bounds.origin.y + px((transform.y + y * z) as f32),
                            )
                        };
                        for (from, to) in edges {
                            let (a, b) = if kind == Example::Org {
                                (
                                    resolve(from.x + item_width / 2., from.y + item_height),
                                    resolve(to.x + item_width / 2., to.y),
                                )
                            } else {
                                (
                                    resolve(from.x + item_width, from.y + item_height / 2.),
                                    resolve(to.x, to.y + item_height / 2.),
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
                let change = this.viewport.wheel(event, window);
                if window.default_prevented() {
                    cx.stop_propagation();
                }
                if change.is_some() {
                    cx.notify();
                }
            }))
            .on_pinch(cx.listener(|this, event, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                if this.viewport.pinch(event).is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.cancel_drag();
                    this.blank_press =
                        this.viewport
                            .pointer_down(0, window_point(event.position), true);
                    if this.blank_press {
                        window.prevent_default();
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                    this.up(event, window, cx)
                }),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseUpEvent, window, cx| {
                    this.up(event, window, cx)
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if (this.kind != Example::Whiteboard || this.focus.is_focused(window))
                    && this.viewport.keydown(event, None, window, cx)
                {
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                if window.default_prevented() || event.click_count() != 2 {
                    return;
                }
                if let gpui::ClickEvent::Mouse(event) = event {
                    let point = window_point(event.up.position);
                    if this.kind == Example::Points {
                        let at = this.viewport.to_canvas(point);
                        let label = coordinates(at.x, at.y);
                        this.install_item(label, at, window, cx);
                    } else if this.kind == Example::Photo {
                        if this.viewport.get().zoom >= 6. {
                            this.viewport
                                .set_viewport(Viewport::default(), ViewportReason::Imperative);
                        } else {
                            this.viewport
                                .zoom_by(2., Some(point), ViewportReason::Imperative);
                        }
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
                    .w(gpui::relative(z as f32))
                    .h(gpui::relative(z as f32))
                    .id("viewport-photo-image")
                    .role(gpui::Role::Image)
                    .aria_label("A lake below two mountains at sunrise")
                    .bg(gpui::rgb(0xf6d9b8))
                    .child(
                        canvas(
                            |_, _, _| (),
                            |bounds, (), window, _| paint_lake(bounds, window),
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(gpui::relative(221.5 / 272.))
                            .top(gpui::relative(122. / 184.))
                            .text_size(px((self.measure.get().width * z * 3.2 / 272.) as f32))
                            .line_height(px((self.measure.get().height * z * 6. / 184.) as f32))
                            .text_color(gpui::rgb(0x3d3d3d))
                            .child("Lake Aster"),
                    ),
            );
        }
        for (index, item) in self.items.iter().enumerate() {
            let focused = self.selected == Some(index) || self.match_at == Some(index);
            let at = self.item_position(index, item.at);
            let point = Point {
                x: transform.x + at.x * z,
                y: transform.y + at.y * z,
            };
            let handle = item.focus.clone();
            let dot = kind == Example::Points;
            let latest_dot = dot && index + 1 == self.items.len();
            let interactive = matches!(
                kind,
                Example::Org | Example::Fit | Example::Pan | Example::Whiteboard
            );
            frame = frame.child(
                div()
                    .id(("viewport-item", index))
                    .debug_selector(move || format!("viewport-item-{index}"))
                    .when(interactive, |tag| {
                        tag.role(if kind == Example::Whiteboard {
                            gpui::Role::Group
                        } else {
                            gpui::Role::Button
                        })
                        .aria_label(kind.subtitle(index).map_or_else(
                            || item.label.clone(),
                            |subtitle| format!("{}, {subtitle}", item.label),
                        ))
                        .track_focus(&handle)
                        .tab_stop(true)
                    })
                    .when(kind == Example::Pan, |tag| tag.aria_toggled(focused.into()))
                    .absolute()
                    .left(px((point.x - if dot { 4. * z } else { 0. }) as f32))
                    .top(px((point.y - if dot { 4. * z } else { 0. }) as f32))
                    .w(px(if dot {
                        (8. * z) as f32
                    } else {
                        (item_width * z) as f32
                    }))
                    .h(px(if dot {
                        (8. * z) as f32
                    } else {
                        (item_height * z) as f32
                    }))
                    .text_size(px((13. * z) as f32))
                    .line_height(px((16. * z) as f32))
                    .rounded_md()
                    .when(dot, |tag| tag.rounded_full())
                    .border_1()
                    .border_color(colors.line)
                    .when(!dot, |tag| {
                        tag.p(px((4. * z) as f32)).child(item.label.clone())
                    })
                    .when_some(kind.subtitle(index), |tag, subtitle| {
                        tag.child(
                            div()
                                .text_size(px((10. * z) as f32))
                                .text_color(colors.muted)
                                .child(subtitle),
                        )
                    })
                    .bg(if dot {
                        colors.ink
                    } else if focused {
                        colors.line
                    } else {
                        colors.paper
                    })
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if !interactive {
                                return;
                            }
                            handle.focus(window, cx);
                            if let Some(movement) = &mut this.movement {
                                let mut pointer = Pointer::from(event);
                                pointer.prevented = window.default_prevented();
                                movement.pressed =
                                    movement.model.pointer_down(pointer, &index.to_string());
                                if movement.pressed {
                                    window.prevent_default();
                                }
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .when(kind == Example::Pan, |tag| {
                        tag.on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                            if !this.viewport.is_panning() {
                                this.select_step(Some(index));
                                cx.notify();
                            }
                            cx.stop_propagation();
                        }))
                    })
                    .when(kind == Example::Whiteboard, |tag| {
                        tag.on_key_down(cx.listener(
                            move |this, event: &gpui::KeyDownEvent, window, cx| {
                                let Some(movement) = &mut this.movement else {
                                    return;
                                };
                                let handled = if event.keystroke.key == "escape" && movement.pressed
                                {
                                    movement.cancel();
                                    true
                                } else {
                                    movement
                                        .model
                                        .key_down(&event.keystroke, &index.to_string())
                                };
                                if handled {
                                    movement.announce(window, cx);
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            },
                        ))
                    }),
            );
            if latest_dot {
                frame = frame.child(
                    div()
                        .absolute()
                        .left(px(point.x as f32 + 10.))
                        .top(px(point.y as f32 - 9.))
                        .line_height(px(18.))
                        .text_size(px(12.))
                        .rounded_md()
                        .px_1()
                        .bg(colors.paper)
                        .child(item.label.clone()),
                );
            }
        }
        if kind == Example::Points {
            let view = self.viewport.visible();
            frame = frame.child(
                div()
                    .absolute()
                    .bottom_2()
                    .left_2()
                    .text_size(px(12.))
                    .rounded_md()
                    .px_1()
                    .bg(colors.paper)
                    .child(format!(
                        "In view: {} to {}",
                        coordinates(view.left, view.top),
                        coordinates(view.right, view.bottom)
                    )),
            );
        }
        if kind == Example::Pan {
            frame = CanvasViewport::bind_pan(
                frame,
                "viewport-pan-binding",
                &self.focus,
                |this: &mut World| &mut this.viewport,
                |this, window| !this.focus.is_focused(window),
                |_, change, cx| {
                    if change.is_some() {
                        cx.notify();
                    }
                },
                window,
                cx,
            );
        }
        let mut actions = styles::row().flex_wrap();
        for &(action, label) in kind.actions() {
            actions = actions.child(
                styles::button(Button::new(), false)
                    .aria_label(label)
                    .child(match action {
                        "in" => "+",
                        "out" => "−",
                        "left" => "←",
                        "right" => "→",
                        _ => label,
                    })
                    .on_click(cx.listener(move |this: &mut Self, _, _, cx| {
                        match action {
                            "out" | "in" => {
                                let step = if kind == Example::Photo { 1.5 } else { 1.25 };
                                this.viewport.zoom_by(
                                    if action == "in" { step } else { 1. / step },
                                    None,
                                    ViewportReason::Imperative,
                                );
                            }
                            "fit" => this.fit(),
                            "left" | "right" => {
                                this.viewport.pan_by(
                                    Point {
                                        x: if action == "left" { 80. } else { -80. },
                                        y: 0.,
                                    },
                                    ViewportReason::Imperative,
                                );
                            }
                            "reset" if kind == Example::Fit => {
                                this.viewport.zoom_to(1., None, ViewportReason::Imperative);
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
                            x: snap_note((visible.left + visible.right - 120.) / 2.),
                            y: snap_note((visible.top + visible.bottom - 72.) / 2.),
                        };
                        this.install_item("New note".to_owned(), point, window, cx);
                        cx.notify();
                    })),
            );
        }
        if matches!(kind, Example::Pan | Example::Board | Example::Find) {
            let toolbar = div()
                .absolute()
                .bottom_2()
                .when(kind == Example::Pan, |bar| bar.left_2())
                .when(kind != Example::Pan, |bar| bar.right_2());
            frame = frame.child(toolbar.child(actions));
            actions = styles::row();
        }
        let input = cx.weak_entity();
        if self.searching && self.search.editor().is_none() {
            let search = self.search.clone();
            window.defer(cx, move |window, cx| search.focus(window, cx));
        }
        styles::stack()
            .id("viewport-demo")
            .capture_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    if kind != Example::Find {
                        return;
                    }
                    let key = &event.keystroke;
                    if key.key == "f" && (key.modifiers.control || key.modifiers.platform) {
                        if this.searching {
                            this.search.focus(window, cx);
                        }
                        this.searching = true;
                    } else if key.key == "enter"
                        && this.searching
                        && this
                            .search
                            .editor()
                            .is_some_and(|editor| editor.focus_handle(cx).is_focused(window))
                    {
                        this.find_next();
                    } else if key.key == "escape" && this.searching {
                        this.searching = false;
                        this.match_at = None;
                        this.focus.focus(window, cx);
                    } else {
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .when(kind == Example::Find, |view| {
                view.child(div().child("Search lighthouse with ⌘F or Ctrl+F"))
            })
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
            .children(if kind == Example::Whiteboard {
                [actions.into_any_element(), frame.into_any_element()]
            } else {
                [frame.into_any_element(), actions.into_any_element()]
            })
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
        let focus = cx.focus_handle().tab_stop(true);
        let activation = cx.observe_window_activation(window, |this: &mut World, window, cx| {
            if !window.is_window_active() {
                this.cancel_drag();
                cx.notify();
            }
        });
        let focus_out = cx.on_focus_out(&focus, window, |this: &mut World, _, _, cx| {
            this.cancel_drag();
            cx.notify();
        });
        let mut options = ViewportOptions {
            surface: Some(Rc::new(move || Some(geometry.get()))),
            ..Default::default()
        };
        let bounds = match kind {
            Example::Org | Example::Fit | Example::Pan => Some((0.25, 2.)),
            Example::Photo => Some((1., 6.)),
            Example::Whiteboard => Some((0.5, 2.)),
            _ => None,
        };
        if let Some((min, max)) = bounds {
            options.min_zoom = Some(Rc::new(move || min));
            options.max_zoom = Some(Rc::new(move || max));
        }
        let announced = match kind {
            Example::Org => Some("Chart"),
            Example::Fit => Some("Map"),
            Example::Photo => Some("Photo"),
            _ => None,
        };
        if let Some(subject) = announced {
            options.message = Some(Rc::new(move |zoom| {
                format!("{subject} at {} percent", (zoom * 100.).round())
            }));
        }
        if kind == Example::Photo {
            let held = Rc::new(Cell::new(Viewport::default()));
            let read = held.clone();
            let write = held.clone();
            options.key = Some(ViewportKey::new(
                move || read.get(),
                move |next| write.set(next),
            ));
            let measure = measure.clone();
            options.set = Some(Rc::new(move |next, _| {
                let size = measure.get();
                held.set(Viewport {
                    x: next.x.clamp(size.width * (1. - next.zoom), 0.),
                    y: next.y.clamp(size.height * (1. - next.zoom), 0.),
                    zoom: next.zoom,
                });
                true
            }));
        }
        if kind == Example::Points {
            let held = Rc::new(Cell::new(Viewport::default()));
            let read = held.clone();
            let write = held.clone();
            options.key = Some(ViewportKey::new(
                move || read.get(),
                move |next| write.set(next),
            ));
            let last = std::cell::RefCell::new(String::new());
            options.set = Some(Rc::new(move |next, details| {
                held.set(next);
                let reason = match details.reason {
                    ViewportReason::Wheel => "wheel",
                    ViewportReason::Drag => "drag",
                    ViewportReason::Pinch => "pinch",
                    ViewportReason::ZoomKey => "zoom-key",
                    ViewportReason::FocusIn => "focus-in",
                    ViewportReason::FindInPage => "find-in-page",
                    ViewportReason::Imperative => "imperative",
                };
                let message = format!("Moved by {reason}, zoom {}%", (next.zoom * 100.).round());
                if *last.borrow() != message {
                    log(&message);
                    *last.borrow_mut() = message;
                }
                true
            }));
        }
        let viewport = create_viewport(options);
        let mut world = World {
            kind,
            viewport,
            measure,
            focus,
            search: create_input_controller(),
            searching: false,
            query: SharedString::default(),
            match_at: None,
            items: Vec::new(),
            selected: None,
            movement: (kind == Example::Whiteboard).then(NoteMovement::new),
            _activation: activation,
            _focus_out: focus_out,
            blank_press: false,
            initialized: !matches!(kind, Example::Org | Example::Whiteboard),
        };
        for &(label, x, y) in kind.elements() {
            world.install_item(label.to_owned(), Point { x, y }, window, cx);
        }
        world
    })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use crate::tests::{complete_key, focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn canvas_pan_demo_selects_a_step_by_keyboard_and_clears_on_background_click(
        cx: &mut TestAppContext,
    ) {
        let view = mount("behaviors/viewport-pan", cx);
        press("tab tab", view);
        assert_eq!(focused(view)["label"], "Form sent");
        complete_key("space", view);
        assert_eq!(focused(view)["toggled"], "True");
        let bounds = view.debug_bounds("viewport-frame").unwrap();
        let start = bounds.origin + gpui::point(gpui::px(8.), gpui::px(8.));
        let end = start + gpui::point(gpui::px(35.), gpui::px(0.));
        let before = view.debug_bounds("viewport-item-0").unwrap();
        let mods = gpui::Modifiers::none();
        view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
        view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
        view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
        view.run_until_parked();
        assert_eq!(
            view.debug_bounds("viewport-item-0").unwrap().left(),
            before.left() + gpui::px(35.)
        );
        assert!(
            nodes("Button", view)
                .iter()
                .any(|node| node["label"] == "Form sent" && node["toggled"] == "True")
        );
        view.simulate_click(
            bounds.origin + gpui::point(gpui::px(8.), gpui::px(8.)),
            gpui::Modifiers::none(),
        );
        view.run_until_parked();
        let step = nodes("Button", view)
            .into_iter()
            .find(|node| node["label"] == "Form sent")
            .unwrap();
        assert_eq!(step["toggled"], "False");
    }

    #[gpui::test]
    fn canvas_viewport_continues_dragging_outside_the_measured_frame(cx: &mut TestAppContext) {
        let view = mount("behaviors/viewport", cx);
        let frame = view.debug_bounds("viewport-frame").unwrap();
        let start = gpui::point(frame.right() - gpui::px(12.), frame.top() + gpui::px(12.));
        let outside = gpui::point(frame.right() + gpui::px(20.), start.y);
        let item = view.debug_bounds("viewport-item-0").unwrap();
        let button = gpui::MouseButton::Left;
        let mods = gpui::Modifiers::none();
        view.simulate_mouse_move(start, None, mods);
        view.simulate_mouse_down(start, button, mods);
        view.simulate_mouse_move(outside, button, mods);
        view.simulate_mouse_up(outside, button, mods);
        view.run_until_parked();
        assert_eq!(
            view.debug_bounds("viewport-item-0").unwrap().left(),
            item.left() + outside.x - start.x,
        );
    }

    #[gpui::test]
    fn canvas_map_focus_and_search_reveal_successive_lighthouses(cx: &mut TestAppContext) {
        let view = mount("behaviors/viewport-find", cx);
        press("tab ctrl-f", view);
        gpui_ui_sdk::testing::settle(view);
        view.simulate_input("lighthouse");
        gpui_ui_sdk::testing::settle(view);
        let frame = view.debug_bounds("viewport-frame").unwrap();
        assert!(frame.contains(&view.debug_bounds("viewport-item-1").unwrap().center()));
        press("enter", view);
        gpui_ui_sdk::testing::settle(view);
        assert!(frame.contains(&view.debug_bounds("viewport-item-2").unwrap().center()));
        press("escape", view);
        assert_eq!(focused(view)["label"], "Map");
    }

    #[gpui::test]
    fn canvas_whiteboard_demo_moves_the_focused_note_by_one_grid_step(cx: &mut TestAppContext) {
        let view = mount("behaviors/viewport-whiteboard", cx);
        gpui_ui_sdk::testing::settle(view);
        press("tab tab tab", view);
        gpui_ui_sdk::testing::settle(view);
        assert_eq!(focused(view)["label"], "User interviews");
        let before = view.debug_bounds("viewport-item-0").unwrap();
        press("alt-right", view);
        let after = view.debug_bounds("viewport-item-0").unwrap();
        assert_eq!(after.origin.x - before.origin.x, gpui::px(8.));
    }

    #[gpui::test]
    fn canvas_whiteboard_cancels_on_escape_and_commits_a_missed_release(cx: &mut TestAppContext) {
        let view = mount("behaviors/viewport-whiteboard", cx);
        gpui_ui_sdk::testing::settle(view);
        press("tab tab tab", view);
        gpui_ui_sdk::testing::settle(view);
        let before = view.debug_bounds("viewport-item-0").unwrap();
        let start = before.center();
        let end = start + gpui::point(gpui::px(40.), gpui::px(16.));
        let mods = gpui::Modifiers::none();
        for escape in [true, false] {
            view.simulate_mouse_move(start, None, mods);
            view.simulate_mouse_down(start, gpui::MouseButton::Left, mods);
            view.simulate_mouse_move(end, gpui::MouseButton::Left, mods);
            view.run_until_parked();
            let moved = view.debug_bounds("viewport-item-0").unwrap();
            assert_ne!(moved, before);
            if escape {
                press("escape", view);
                view.simulate_mouse_up(end, gpui::MouseButton::Left, mods);
            } else {
                view.simulate_mouse_move(end, None, mods);
            }
            view.run_until_parked();
            assert_eq!(
                view.debug_bounds("viewport-item-0").unwrap(),
                if escape { before } else { moved }
            );
        }
    }
}
