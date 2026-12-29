// Adapted from UI SDK’s Area, Move and Resize examples (Apache-2.0).
use crate::shared::{log, styles};
use gpui::accesskit::Role;
use gpui::{App, Context, FocusHandle, MouseButton, Render, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::direct_manipulation::{
    Area, AreaAxis, AreaOptions, AreaReason, Move, MoveBounds, MoveOptions, MoveReason, MoveSnap,
    Pointer, Positions, Rect, Resize, ResizeBox, ResizeHandle, ResizeOptions, ResizeReason,
    SnapGuide, create_area, create_move, create_resize,
};
use gpui_ui_sdk::{
    button::{Button, ButtonActionDetails},
    direct_manipulation::{PartBounds, Point, move_message, resize_message},
    focus::{SpatialRect, nearest_in_direction},
    platform::{AnnounceOptions, AnnouncePriority, announce},
    selection::{Lasso, LassoOptions, create_lasso},
    slider::{Slider, SliderControl, SliderThumb, SliderTrack},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type Item = (&'static str, f64, f64, f64, f64);
const ITEM: &str = "item";

fn items(title: &str) -> &'static [Item] {
    match title {
        "move" | "move-live" => &[
            ("Cactus", 24., 28., 56., 56.),
            ("Lemon", 108., 96., 56., 56.),
            ("Rocket", 192., 20., 56., 56.),
        ],
        "move-board" => &[
            ("Book the venue", -120., 32., 112., 88.),
            ("Send invites", 8., 48., 112., 88.),
            ("Order the cake", -104., 168., 112., 88.),
            ("Make a playlist", 16., 184., 112., 88.),
        ],
        "move-snap" => &[
            ("Revenue", 16., 16., 104., 56.),
            ("Orders", 168., 28., 80., 56.),
            ("Visitors", 60., 112., 104., 40.),
        ],
        "move-group" => &[
            ("Plan", 20., 20., 74., 52.),
            ("Draft", 100., 60., 74., 52.),
            ("Ship", 180., 120., 74., 52.),
        ],
        "move-zoom" => &[
            ("Circle", 40., 40., 48., 48.),
            ("Square", 168., 88., 48., 48.),
        ],
        "move-seating" => &[
            ("Stage", -64., 0., 128., 32.),
            ("Table 1", -112., 80., 64., 64.),
            ("Table 2", -32., 80., 64., 64.),
            ("Table 3", 48., 80., 64., 64.),
            ("Table 4", -80., 176., 64., 64.),
            ("Table 5", 16., 176., 64., 64.),
        ],
        "move-desktop" => &[
            ("Projects", 16., 16., 72., 72.),
            ("Invoices", 16., 96., 72., 72.),
            ("Notes.txt", 96., 16., 72., 72.),
            ("Cover.png", 96., 96., 72., 72.),
            ("Demo.mp3", 16., 176., 72., 72.),
        ],
        "resize-dashboard" => &[
            ("Revenue", -128., 48., 144., 96.),
            ("Visitors", 32., 48., 96., 96.),
            ("Open orders", -128., 160., 256., 96.),
        ],
        "resize-windows" => &[
            ("Mail", 20., 20., 160., 100.),
            ("Notes", 200., 100., 140., 100.),
        ],
        "resize-slide" => &[
            ("Title", 32., 32., 240., 64.),
            ("Photo", 272., 112., 176., 132.),
        ],
        "resize-region" => &[("Capture area", 56., 72., 160., 96.)],
        "resize-ratio" => &[("Video", 56., 43., 160., 90.)],
        "resize-draw" => &[("Mark 1", 24., 24., 72., 56.)],
        _ => &[("Frame", 68., 40., 136., 96.)],
    }
}

fn stage_size(title: &str) -> (f64, f64) {
    match title {
        "area-color" | "area-picker" => (272., 272.),
        "area-focal" => (300., 200.),
        "move-board" | "move-seating" | "move-desktop" | "resize-dashboard" => (272., 320.),
        "resize-region" => (272., 240.),
        "resize-windows" => (360., 220.),
        "resize-slide" => (480., 270.),
        _ => (272., 176.),
    }
}

fn display_scale(title: &str, zoom: f64, bounds: Rect) -> f64 {
    let width = stage_size(title).0;
    let max_zoom = match title {
        "move-zoom" => 1.5,
        "resize-windows" => 0.75,
        _ => 1.,
    };
    zoom * (bounds.width() / (width * max_zoom)).clamp(0.01, 1.)
}

fn move_position(movement: &Move, key: &str) -> Option<Point> {
    let position = movement.positions().get(key).copied()?;
    let offset = movement.style(key).unwrap_or_default();
    Some(Point {
        x: position.x + offset.x,
        y: position.y + offset.y,
    })
}

fn alignment(positions: &Positions, offset: Point, keys: &[String], event: Pointer) -> MoveSnap {
    let mut result = MoveSnap {
        offset,
        guides: None,
    };
    if event.modifiers.alt {
        return result;
    }
    let Some(key) = keys.first() else {
        return result;
    };
    let Some(origin) = positions.get(key) else {
        return result;
    };
    let widgets = items("move-snap");
    let Some(&(_, _, _, width, height)) = widgets.iter().find(|item| item.0 == key) else {
        return result;
    };
    let mut nearest = [None::<(f64, f64, f64, f64)>; 2];
    for &(other, _, _, other_width, other_height) in widgets {
        if other == key {
            continue;
        }
        let Some(position) = positions.get(other) else {
            continue;
        };
        for (axis, from, to, span, other_span) in [
            (0, origin.x + offset.x, position.x, width, other_width),
            (1, origin.y + offset.y, position.y, height, other_height),
        ] {
            for a in [0., span / 2., span] {
                for b in [0., other_span / 2., other_span] {
                    let guide = to + b;
                    let shift = guide - (from + a);
                    if shift.abs() <= 6.
                        && nearest[axis].is_none_or(|(nearest, ..)| shift.abs() < nearest.abs())
                    {
                        let (start, end) = if axis == 0 {
                            let top = origin.y + offset.y;
                            (
                                top.min(position.y),
                                (top + height).max(position.y + other_height),
                            )
                        } else {
                            let left = origin.x + offset.x;
                            (
                                left.min(position.x),
                                (left + width).max(position.x + other_width),
                            )
                        };
                        nearest[axis] = Some((shift, guide, start, end));
                    }
                }
            }
        }
    }
    let mut guides = Vec::new();
    if let Some((shift, x, y1, y2)) = nearest[0] {
        result.offset.x += shift;
        guides.push(SnapGuide {
            x1: x,
            x2: x,
            y1,
            y2,
        });
    }
    if let Some((shift, y, x1, x2)) = nearest[1] {
        result.offset.y += shift;
        guides.push(SnapGuide {
            x1,
            x2,
            y1: y,
            y2: y,
        });
    }
    result.guides = Some(guides);
    result
}

fn locked(key: &str) -> bool {
    matches!(key, "Ship" | "Stage" | "Notes")
}

// The preview fonts do not contain color emoji. Use the same scalable shapes
// for the full-size stickers and their live mirror.
fn artwork(key: &str, size: f32) -> Option<styles::Icon> {
    let path = match key {
        "Cactus" => {
            "M10 21V5a2 2 0 1 1 4 0v16M10 15H7a4 4 0 0 1-4-4V8h3v3a1 1 0 0 0 1 1h3M14 13h3a4 4 0 0 0 4-4V6h-3v3a1 1 0 0 1-1 1h-3M7 21h10"
        }
        "Lemon" => {
            "M5 7Q9 2 16 4Q21 2 20 8Q22 15 15 19Q12 21 7 20Q2 22 4 16Q2 11 5 7ZM7 12Q8 8 12 7"
        }
        "Rocket" => {
            "M6 13Q10 3 21 3Q21 14 11 18ZM7 11H3L7 7H10M13 17V21L17 17V14M7 17L3 21M14 8a1.5 1.5 0 1 0 2 2a1.5 1.5 0 1 0-2-2"
        }
        "Projects" | "Invoices" => {
            "M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"
        }
        "Notes.txt" => "M5 2H14L19 7V22H5ZM14 2V7H19M9 12h6M9 16h5",
        "Demo.mp3" => {
            "M9 18V5L20 3V16M9 18a3 3 0 1 1-6 0a3 3 0 1 1 6 0M20 16a3 3 0 1 1-6 0a3 3 0 1 1 6 0"
        }
        "Cover.png" | "Photo" => "M3 3h18v18H3ZM3 17l5-5 3 3 5-6 5 6M8 7h1",
        "Ship" => "M10 3h9l-2 4v4l3 3H7l3-3V7ZM13 14v7",
        _ => return None,
    };
    Some(styles::Icon(path, size))
}

fn report_move(title: &str, previous: &Positions, next: &Positions, reason: MoveReason) {
    if title == "move-zoom" {
        let circle = next["Circle"];
        let square = next["Square"];
        log(format!(
            "Circle at {}, {} · Square at {}, {}",
            circle.x, circle.y, square.x, square.y
        ));
    } else if matches!(title, "move" | "move-group" | "move-snap") {
        let reason = match reason {
            MoveReason::Imperative => "imperative",
            MoveReason::MoveKey => "move-key",
            MoveReason::Drag => "drag",
        };
        for &(key, ..) in items(title) {
            let at = next[key];
            if previous[key] != at {
                let mut message = format!("{key} moved to {}, {}", at.x, at.y);
                if title != "move-group" {
                    message.push_str(&format!(" ({reason})"));
                }
                log(message);
            }
        }
    }
}

enum Behavior {
    Area(Area),
    Move(Move),
    Resize(Resize),
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Area,
    Move { step: f64, scale: f64 },
    Resize { step: f64, aspect: bool },
}

const REST: Point = Point { x: 70., y: 20. };

fn preset(name: &str) -> Option<(f64, Point)> {
    let (hue, x, y) = match name {
        "Coral" => (8., 64., 96.),
        "Marigold" => (40., 86., 98.),
        "Fern" => (132., 52., 62.),
        "Lagoon" => (188., 78., 72.),
        "Iris" => (252., 56., 88.),
        _ => return None,
    };
    Some((hue, Point { x, y }))
}

fn shade(hue: f64, tone: Point) -> gpui::Rgba {
    let channel = |n: f64| {
        let k = (n + hue / 60.) % 6.;
        let value = tone.y / 100. * (1. - tone.x / 100. * k.min(4. - k).clamp(0., 1.));
        (value * 255.).round() as u8
    };
    gpui::rgba(u32::from_be_bytes([
        channel(5.),
        channel(3.),
        channel(1.),
        255,
    ]))
}

fn hex(hue: f64, tone: Point) -> String {
    let color = shade(hue, tone);
    format!(
        "#{:02X}{:02X}{:02X}",
        (color.r * 255.).round() as u8,
        (color.g * 255.).round() as u8,
        (color.b * 255.).round() as u8
    )
}

fn frequency(position: f64) -> String {
    let hz = 20. * 1000_f64.powf(position / 100.);
    if hz < 1000. {
        format!("{} Hz", hz.round())
    } else if hz < 10000. {
        format!("{:.1} kHz", hz / 1000.)
    } else {
        format!("{:.0} kHz", hz / 1000.)
    }
}

fn area_model(title: &'static str, toggle: Rc<Cell<bool>>, bypass: Rc<Cell<bool>>) -> Area {
    let (initial, x, y) = match title {
        "area" => (Point { x: 30., y: 70. }, "Warmth", "Energy"),
        "area-color" => (Point { x: 60., y: 80. }, "Saturation", "Brightness"),
        "area-picker" => (Point { x: 64., y: 96. }, "Saturation", "Brightness"),
        "area-effect" => (REST, "Cutoff", "Resonance"),
        _ => (Point { x: 72., y: 66. }, "X", "Y"),
    };
    let value = Rc::new(Cell::new(initial));
    let read = value.clone();
    let write = value.clone();
    let lock = toggle.clone();
    let axis = |label: &str| AreaAxis {
        min: 0.,
        max: 100.,
        step: 1.,
        label: Some(label.into()),
    };
    create_area(AreaOptions {
        value: Box::new(move || read.get()),
        set: Box::new(move |point, details| {
            write.set(point);
            if title == "area" {
                let reason = match details.reason {
                    AreaReason::TrackPress => "track-press",
                    AreaReason::Drag => "drag",
                    AreaReason::StepKey => "step-key",
                    AreaReason::Imperative => "imperative",
                };
                log(format!("Warmth {}, energy {} ({reason})", point.x, point.y));
            }
            true
        }),
        x: Some(Box::new(move || axis(x))),
        y: Some(Box::new(move || axis(y))),
        disabled: Some(Box::new(move || match title {
            "area-color" => lock.get(),
            "area-effect" => bypass.get(),
            _ => false,
        })),
        value_text: Some(Box::new(move |Point { x, y }| match title {
            "area-color" => format!("{x}% saturation, {y}% brightness"),
            "area-picker" => format!("Saturation {x}%, brightness {y}%"),
            "area-effect" => format!("Cutoff {}, resonance {y}%", frequency(x)),
            "area-focal" => format!("{x}% from the left, {}% from the top", 100. - y),
            _ => format!("Warmth {x}%, Energy {y}%"),
        })),
        on_commit: Some(Box::new(move |point, details| match title {
            "area-color" => log(format!(
                "Saved {}% saturation, {}% brightness",
                point.x, point.y
            )),
            "area-effect" if details.reason != AreaReason::StepKey && !toggle.get() => {
                value.set(REST)
            }
            _ => {}
        })),
    })
}

// Project the same 300 × 200 drawing into every crop, keeping the focus in frame.
fn photo(aspect: f32, focus: Point) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            use gpui::{Bounds, PathBuilder, fill, point, rgb, size};
            let width = 300_f32.min(200. * aspect);
            let height = width / aspect;
            let left = (focus.x as f32 * 3. - width / 2.).clamp(0., 300. - width);
            let top = ((100. - focus.y as f32) * 2. - height / 2.).clamp(0., 200. - height);
            let sx = bounds.size.width / width;
            let sy = bounds.size.height / height;
            let at = |x: f32, y: f32| {
                point(
                    bounds.left() + sx * (x - left),
                    bounds.top() + sy * (y - top),
                )
            };
            window.paint_quad(fill(bounds, rgb(0xbfe0f2)));
            window.paint_quad(
                fill(
                    Bounds::new(at(42., 30.), size(sx * 32., sy * 32.)),
                    rgb(0xfff6d8),
                )
                .corner_radii(sx * 16.),
            );
            for (start, crest, end, color) in [
                (128., 82., 96., 0xa7cfa9),
                (152., 170., 134., 0x6fa77c),
                (176., 160., 174., 0x4f8a5f),
            ] {
                let mut hill = PathBuilder::fill();
                hill.move_to(at(0., start));
                hill.cubic_bezier_to(at(300., end), at(100., start - 35.), at(195., crest + 25.));
                hill.line_to(at(300., 200.));
                hill.line_to(at(0., 200.));
                hill.close();
                if let Ok(path) = hill.build() {
                    window.paint_path(path, rgb(color));
                }
            }
            for (x, y, width, height) in [(48., 150., 10., 26.), (62., 154., 8., 20.)] {
                let mut tree = PathBuilder::fill();
                tree.move_to(at(x - width, y));
                tree.line_to(at(x, y - height));
                tree.line_to(at(x + width, y));
                tree.close();
                if let Ok(path) = tree.build() {
                    window.paint_path(path, rgb(0x3e7350));
                }
            }
            let mut ropes = PathBuilder::stroke(px(1.));
            ropes.move_to(at(197., 78.));
            ropes.line_to(at(203., 100.));
            ropes.line_to(at(227., 100.));
            ropes.line_to(at(233., 78.));
            if let Ok(path) = ropes.build() {
                window.paint_path(path, rgb(0x6b4a35));
            }
            for (w, b, color) in [(28., 12., 0xe8634a), (11., 5., 0xf4c04e)] {
                let mut balloon = PathBuilder::fill();
                balloon.move_to(at(215., 30.));
                balloon.cubic_bezier_to(
                    at(215. - w, 58.),
                    at(215. - w * 0.6, 30.),
                    at(215. - w, 43.),
                );
                balloon.curve_to(at(215. - b, 88.), at(215. - w, 72.));
                balloon.line_to(at(215. + b, 88.));
                balloon.curve_to(at(215. + w, 58.), at(215. + w, 72.));
                balloon.cubic_bezier_to(at(215., 30.), at(215. + w, 43.), at(215. + w * 0.6, 30.));
                balloon.close();
                if let Ok(path) = balloon.build() {
                    window.paint_path(path, rgb(color));
                }
            }
            window.paint_quad(fill(
                Bounds::new(at(209., 98.), size(sx * 12., sy * 9.)),
                rgb(0x8a5a3c),
            ));
        },
    )
    .absolute()
    .inset_0()
}

struct Pad {
    title: &'static str,
    behavior: Behavior,
    focus: FocusHandle,
    item_focus: RefCell<std::collections::HashMap<(String, usize), FocusHandle>>,
    bounds: Rc<Cell<Rect>>,
    slide_focus: RefCell<Vec<gpui::Subscription>>,
    activation: Option<gpui::Subscription>,
    active: &'static str,
    raised_notes: Vec<&'static str>,
    handle: ResizeHandle,
    selection: Rc<RefCell<Vec<String>>>,
    scale: Rc<Cell<f64>>,
    toggle: Rc<Cell<bool>>,
    lasso: Option<Lasso>,
    announcement: Rc<RefCell<Option<String>>>,
    drawing: u32,
    draw_key: String,
    hue: f64,
    bypass: Rc<Cell<bool>>,
}

impl Pad {
    fn start(&mut self, event: Pointer) -> bool {
        match &mut self.behavior {
            Behavior::Area(area) => area.pointerdown(event, self.bounds.get(), false),
            Behavior::Move(movement) if self.title == "move-desktop" => {
                let surface = self.bounds.get();
                let scale = display_scale(self.title, self.scale.get(), surface);
                let parts = items(self.title)
                    .iter()
                    .filter_map(|&(key, _, _, w, h)| {
                        let at = move_position(movement, key)?;
                        let left = surface.left + at.x * scale;
                        let top = surface.top + at.y * scale;
                        Some(PartBounds {
                            key: key.into(),
                            rect: Rect {
                                left,
                                top,
                                right: left + w * scale,
                                bottom: top + h * scale,
                            },
                        })
                    })
                    .collect::<Vec<_>>();
                if !event.modifiers.shift {
                    self.selection.borrow_mut().clear();
                }
                self.lasso.as_mut().is_some_and(|lasso| {
                    lasso.sync_selection(self.selection.borrow().clone());
                    lasso.pointer_down(event, surface, &parts)
                })
            }
            Behavior::Move(_) if self.title == "move-group" => {
                self.selection.borrow_mut().clear();
                true
            }
            Behavior::Resize(resize) if self.title == "resize-draw" => {
                self.drawing += 1;
                self.draw_key = format!("Mark {}", self.drawing);
                let bounds = self.bounds.get();
                let scale = display_scale(self.title, self.scale.get(), bounds);
                resize.surface_pointerdown(
                    &self.draw_key,
                    Point {
                        x: (event.position.x - bounds.left) / scale,
                        y: (event.position.y - bounds.top) / scale,
                    },
                    event,
                )
            }
            Behavior::Resize(_) if self.title == "resize-slide" => {
                self.selection.borrow_mut().clear();
                true
            }
            _ => false,
        }
    }

    fn item_start(&mut self, key: &'static str, handle: ResizeHandle, event: Pointer) -> bool {
        self.active = key;
        self.handle = handle;
        if self.title == "resize-slide" {
            *self.selection.borrow_mut() = vec![key.into()];
        }
        match &mut self.behavior {
            Behavior::Move(movement) => {
                if self.title == "move-board" {
                    self.raised_notes.retain(|note| *note != key);
                    self.raised_notes.push(key);
                }
                let mut selected = self.selection.borrow_mut();
                if event.modifiers.shift {
                    if let Some(index) = selected.iter().position(|item| item == key) {
                        selected.remove(index);
                    } else {
                        selected.push(key.into());
                    }
                } else if !selected.iter().any(|item| item == key) {
                    *selected = vec![key.into()];
                }
                drop(selected);
                movement.pointer_down(event, key)
            }
            Behavior::Resize(resize) => resize.pointerdown(key, handle, event),
            Behavior::Area(_) => false,
        }
    }

    fn movement(&mut self, event: Pointer) {
        if let Some(lasso) = &mut self.lasso {
            lasso.pointer_move(event);
        }
        match &mut self.behavior {
            Behavior::Area(area) => area.pointer_move(event, self.bounds.get(), false),
            Behavior::Move(movement) => movement.pointer_move(event),
            Behavior::Resize(resize) => {
                resize.drag(event);
            }
        }
    }

    fn cancel_manipulation(&mut self) {
        if let Some(lasso) = &mut self.lasso {
            lasso.cancel();
        }
        match &mut self.behavior {
            Behavior::Move(movement) => movement.cancel(),
            Behavior::Resize(resize) => {
                resize.cancel();
            }
            Behavior::Area(area) => area.cancel(),
        }
    }

    fn end(&mut self, event: Pointer) {
        if let Some(lasso) = &mut self.lasso
            && lasso.pointer_up(event)
        {
            self.selection.replace(lasso.selection().to_vec());
        }
        match &mut self.behavior {
            Behavior::Area(area) => {
                area.pointer_up(event);
            }
            Behavior::Move(movement) => {
                movement.pointer_up(event);
            }
            Behavior::Resize(resize) => {
                resize.finish_drag(event);
            }
        }
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, prevented: bool) -> bool {
        if prevented {
            return false;
        }
        if self
            .lasso
            .as_mut()
            .is_some_and(|lasso| lasso.key_down(&event.keystroke))
        {
            return true;
        }
        match &mut self.behavior {
            Behavior::Area(area) => area.keydown(&event.keystroke, false, prevented),
            Behavior::Move(movement) => {
                if matches!(self.title, "move-desktop" | "move-group")
                    && event.keystroke.key == "space"
                {
                    let mut selected = self.selection.borrow_mut();
                    if let Some(index) = selected.iter().position(|key| key == self.active) {
                        selected.remove(index);
                    } else {
                        selected.push(self.active.into());
                    }
                    true
                } else {
                    movement.key_down(&event.keystroke, self.active)
                }
            }
            Behavior::Resize(resize) => {
                resize.keydown(&event.keystroke, self.active, self.handle).0
            }
        }
    }

    fn geometry(&self) -> (ResizeBox, String) {
        match &self.behavior {
            Behavior::Area(area) => {
                let style = area.thumb_style();
                let extent = self.bounds.get();
                let value = area.value();
                (
                    ResizeBox {
                        x: style.inline_start * extent.width() - 6.,
                        y: style.top * extent.height() - 6.,
                        width: 12.,
                        height: 12.,
                    },
                    match self.title {
                        "area-picker" => hex(self.hue, value),
                        "area-effect" => format!("{} · {}%", frequency(value.x), value.y),
                        _ => area.thumb_attrs().text,
                    },
                )
            }
            Behavior::Move(movement) => {
                let point = move_position(movement, self.active).unwrap_or_default();
                (
                    ResizeBox {
                        x: point.x,
                        y: point.y,
                        width: 52.,
                        height: 30.,
                    },
                    format!("{:.0}, {:.0}", point.x, point.y),
                )
            }
            Behavior::Resize(resize) => {
                let size = resize.r#box(self.active).unwrap_or_default();
                (size, format!("{:.0} × {:.0}", size.width, size.height))
            }
        }
    }
}

impl Pad {
    fn label(&self) -> &'static str {
        match self.title {
            "area" => "Mix",
            "area-picker" => "Saturation and brightness",
            "area-color" => "Color",
            "area-effect" => "Filter",
            "area-focal" => "Focal point",
            "move-board" => "Party board",
            "move-group" => "Notes",
            "move-zoom" => "Zoomed canvas",
            "move-seating" => "Seating chart",
            "move-desktop" | "resize-windows" => "Desktop",
            "move-snap" | "resize-dashboard" => "Dashboard",
            "resize-ratio" => "Video frame",
            "resize-draw" => "Photo marks",
            "resize-slide" => "Slide editor",
            "resize-region" => "Screenshot area",
            "resize" => "Frame",
            _ => "Stickers",
        }
    }

    fn position(rect: ResizeBox, scale: f64) -> gpui::Div {
        div()
            .absolute()
            .left(px((rect.x * scale) as f32))
            .top(px((rect.y * scale) as f32))
            .w(px((rect.width * scale) as f32))
            .h(px((rect.height * scale) as f32))
    }

    fn decoration(&self) -> Option<gpui::AnyElement> {
        let title = self.title;
        let colors = styles::colors();
        let grid = matches!(
            title,
            "move"
                | "move-live"
                | "move-snap"
                | "move-group"
                | "move-seating"
                | "move-zoom"
                | "resize"
                | "resize-ratio"
                | "resize-dashboard"
        );
        if !grid && title != "resize-region" && title != "resize-draw" {
            return None;
        }
        Some(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let mut fill = |x: f32, y: f32, w: f32, h: f32, color: gpui::Rgba| {
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(
                                bounds.origin + gpui::point(px(x), px(y)),
                                gpui::size(px(w.max(0.)), px(h.max(0.))),
                            ),
                            color,
                        ));
                    };
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if grid {
                        for x in (8..w as u32).step_by(16) {
                            for y in (8..h as u32).step_by(16) {
                                fill(x as f32, y as f32, 1., 1., colors.line);
                            }
                        }
                    } else if title == "resize-region" {
                        fill(16., 16., w * 0.35, 12., colors.line);
                        fill(16., 40., w - 32., 80., colors.line);
                        fill(16., 136., w / 2. - 24., 88., colors.line);
                        fill(w / 2. + 8., 136., w / 2. - 24., 88., colors.line);
                    } else {
                        window.paint_quad(gpui::fill(
                            bounds,
                            gpui::linear_gradient(
                                160.,
                                gpui::linear_color_stop(colors.line, 0.),
                                gpui::linear_color_stop(colors.surface_2, 1.),
                            ),
                        ));
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        )
    }

    fn parts(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        thumb: ResizeBox,
    ) -> Vec<gpui::AnyElement> {
        let colors = styles::colors();
        let mut parts = Vec::new();
        if let Behavior::Area(area) = &self.behavior {
            if matches!(self.title, "area-picker" | "area-color") {
                let hue = gpui::hsla((self.hue / 360.) as f32, 1., 0.5, 1.);
                for (angle, from, to) in [
                    (90., gpui::white(), hue),
                    (180., gpui::transparent_black(), gpui::black()),
                ] {
                    parts.push(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(gpui::linear_gradient(
                                angle,
                                gpui::linear_color_stop(from, 0.),
                                gpui::linear_color_stop(to, 1.),
                            ))
                            .into_any_element(),
                    );
                }
            } else if self.title == "area-effect" {
                let filter = area.fractions();
                let cutoff = 20. * 1_000_f64.powf(filter.x);
                let q = 0.7 + filter.y * 7.;
                parts.push(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            for hz in [100_f32, 1000., 10000.] {
                                let x =
                                    bounds.origin.x + bounds.size.width * ((hz / 20.).log10() / 3.);
                                window.paint_quad(gpui::fill(
                                    gpui::Bounds::new(
                                        gpui::point(x, bounds.origin.y),
                                        gpui::size(px(1.), bounds.size.height),
                                    ),
                                    colors.line,
                                ));
                            }
                            let mut path = gpui::PathBuilder::stroke(px(2.));
                            for step in 0..=80 {
                                let x = step as f32 / 80.;
                                let ratio = 20. * 1_000_f64.powf(f64::from(x)) / cutoff;
                                let gain = 1. / (1. - ratio * ratio).hypot(ratio / q);
                                let db = (20. * gain.log10()).clamp(-40., 20.);
                                let y = (0.05 + (20. - db) / 50. * 0.95) as f32;
                                let point = gpui::point(
                                    bounds.origin.x + bounds.size.width * x,
                                    bounds.origin.y + bounds.size.height * y,
                                );
                                if step == 0 {
                                    path.move_to(point);
                                } else {
                                    path.line_to(point);
                                }
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, colors.ink);
                            }
                        },
                    )
                    .absolute()
                    .inset_0()
                    .into_any_element(),
                );
            } else if self.title == "area-focal" {
                parts.push(photo(1.5, area.value()).into_any_element());
            }
            if matches!(self.title, "area" | "area-effect") {
                let (x, y) = if self.title == "area" {
                    ("Warmth", "Energy")
                } else {
                    ("Cutoff", "Resonance")
                };
                parts.push(
                    div()
                        .absolute()
                        .bottom_1()
                        .right_2()
                        .text_xs()
                        .child(x)
                        .into_any_element(),
                );
                parts.push(
                    div()
                        .absolute()
                        .left_2()
                        .top_1()
                        .text_xs()
                        .child(y)
                        .into_any_element(),
                );
            }
            parts.push(
                Self::position(thumb, 1.)
                    .rounded_full()
                    .border_2()
                    .border_color(gpui::white())
                    .bg(shade(self.hue, area.value()))
                    .into_any_element(),
            );
            return parts;
        }
        let scale = display_scale(self.title, self.scale.get(), self.bounds.get());
        let mut items: Vec<_> = if self.title == "resize-draw" {
            Vec::new()
        } else {
            items(self.title).iter().enumerate().collect()
        };
        if self.title == "move-board" {
            items.sort_by_key(|(_, item)| self.raised_notes.iter().position(|key| *key == item.0));
        }
        for (index, &(key, _, _, width, height)) in items {
            let (mut rect, resize) = match &self.behavior {
                Behavior::Move(movement) => {
                    let point = move_position(movement, key).unwrap_or_default();
                    (
                        ResizeBox {
                            x: point.x,
                            y: point.y,
                            width,
                            height,
                        },
                        false,
                    )
                }
                Behavior::Resize(resize) => (resize.r#box(key).unwrap_or_default(), true),
                Behavior::Area(_) => unreachable!(),
            };
            if matches!(
                self.title,
                "move-board" | "move-seating" | "resize-dashboard"
            ) {
                rect.x += stage_size(self.title).0 / 2.;
            }
            let selected = self.selection.borrow().iter().any(|item| item == key)
                || self.lasso.as_ref().is_some_and(|lasso| lasso.touches(key));
            let fill = gpui::rgb([0xf5c542, 0x7cc4f8, 0xf59bb5, 0x8fd694][index % 4]);
            let handle = if resize {
                ResizeHandle::r#move
            } else {
                ResizeHandle::Se
            };
            let tab_stop = resize || self.title == "move-zoom" || self.active == key;
            let focus = self
                .item_focus
                .borrow_mut()
                .entry((key.into(), ResizeHandle::r#move as usize))
                .or_insert_with(|| {
                    let focus = cx.focus_handle();
                    if self.title == "resize-slide" {
                        self.slide_focus.borrow_mut().push(cx.on_focus(
                            &focus,
                            window,
                            move |pad, _, cx| {
                                pad.active = key;
                                *pad.selection.borrow_mut() = vec![key.into()];
                                cx.notify();
                            },
                        ));
                    }
                    focus
                })
                .clone()
                .tab_stop(tab_stop);
            let press_focus = focus.clone();
            let part = Self::position(rect, scale)
                .id(key)
                .debug_selector(move || format!("pad-item-{key}"))
                .track_focus(&focus)
                .tab_stop(tab_stop)
                .aria_label(key)
                .when(locked(key), |e| {
                    e.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                })
                .when(matches!(self.title, "move-group" | "move-desktop"), |e| {
                    e.role(Role::ListBoxOption).aria_selected(selected)
                })
                .rounded_md()
                .when(key == "Circle" || key.starts_with("Table "), |element| {
                    element.rounded_full()
                })
                .bg(if key == "Circle" { colors.ink } else { fill })
                .border_1()
                .border_color(if selected { colors.ink } else { colors.line })
                .focus_visible(move |style| style.border_color(gpui::black()))
                .text_color(gpui::black())
                .text_xs()
                .px_1()
                .flex()
                .flex_col()
                .justify_center()
                .items_center()
                .overflow_hidden()
                .children(artwork(key, if key == "Ship" { 14. } else { 24. }))
                .children(match key {
                    "Title" => Some("Quarterly review"),
                    "Cactus" | "Lemon" | "Rocket" | "Circle" | "Square" | "Photo" => None,
                    _ => Some(key.strip_prefix("Table ").unwrap_or(key)),
                })
                .when_some(
                    match key {
                        "Table 1" | "Table 2" => Some("6 seats"),
                        "Table 3" => Some("8 seats"),
                        "Table 4" | "Table 5" => Some("4 seats"),
                        _ => None,
                    },
                    |element, seats| element.child(div().child(seats)),
                )
                .children(if self.title == "resize-dashboard" {
                    match key {
                        "Revenue" => Some(div().text_sm().child("$48,200")),
                        "Visitors" => Some(div().text_sm().child("12,840")),
                        "Open orders" => Some(div().text_sm().child("37")),
                        _ => None,
                    }
                } else {
                    None
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |pad, event: &gpui::MouseDownEvent, window, cx| {
                        pad.item_start(key, handle, event.into());
                        press_focus.focus(window, cx);
                        window.prevent_default();
                        cx.notify();
                    }),
                )
                .on_key_down(
                    cx.listener(move |pad, event: &gpui::KeyDownEvent, window, cx| {
                        pad.active = key;
                        pad.handle = handle;
                        if pad.title == "resize-slide" {
                            *pad.selection.borrow_mut() = vec![key.into()];
                        }
                        if pad.key(event, window.default_prevented())
                            || pad.move_focus(event, window, cx)
                        {
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }),
                );
            parts.push(part.into_any_element());
            if resize && !locked(key) && (self.title != "resize-slide" || selected) {
                let handles: &[(ResizeHandle, f64, f64)] =
                    if self.title == "resize" || self.title == "resize-slide" && key == "Title" {
                        &[
                            (ResizeHandle::Nw, 0., 0.),
                            (ResizeHandle::Ne, 1., 0.),
                            (ResizeHandle::Sw, 0., 1.),
                            (ResizeHandle::Se, 1., 1.),
                            (ResizeHandle::N, 0.5, 0.),
                            (ResizeHandle::E, 1., 0.5),
                            (ResizeHandle::S, 0.5, 1.),
                            (ResizeHandle::W, 0., 0.5),
                        ]
                    } else if self.title == "resize-ratio" {
                        &[
                            (ResizeHandle::Nw, 0., 0.),
                            (ResizeHandle::Ne, 1., 0.),
                            (ResizeHandle::E, 1., 0.5),
                            (ResizeHandle::Se, 1., 1.),
                            (ResizeHandle::Sw, 0., 1.),
                            (ResizeHandle::W, 0., 0.5),
                        ]
                    } else if matches!(self.title, "resize-slide" | "resize-region") {
                        &[
                            (ResizeHandle::Nw, 0., 0.),
                            (ResizeHandle::Ne, 1., 0.),
                            (ResizeHandle::Sw, 0., 1.),
                            (ResizeHandle::Se, 1., 1.),
                        ]
                    } else {
                        &[(ResizeHandle::Se, 1., 1.)]
                    };
                for &(handle, x, y) in handles {
                    let rect = ResizeBox {
                        x: rect.x + rect.width * x - 5. / scale,
                        y: rect.y + rect.height * y - 5. / scale,
                        width: 10. / scale,
                        height: 10. / scale,
                    };
                    let focus = self
                        .item_focus
                        .borrow_mut()
                        .entry((key.into(), handle as usize))
                        .or_insert_with(|| cx.focus_handle().tab_stop(true))
                        .clone();
                    let press_focus = focus.clone();
                    parts.push(
                        Self::position(rect, scale)
                            .id((key, handle as usize))
                            .debug_selector(move || format!("pad-handle-{key}-{handle:?}"))
                            .when(key == "Frame" && handle == ResizeHandle::Nw, |element| {
                                element.debug_selector(|| "frame-northwest-handle".into())
                            })
                            .role(Role::Button)
                            .when_some(
                                match &self.behavior {
                                    Behavior::Resize(resize) => Some(resize.handle_attrs(handle)),
                                    _ => None,
                                },
                                |element, cursor| element.cursor(cursor),
                            )
                            .rounded_sm()
                            .bg(colors.ink)
                            .border_1()
                            .border_color(gpui::white())
                            .track_focus(&focus)
                            .aria_label(format!("{key} resize handle"))
                            .focus_visible(move |style| style.border_color(colors.ink))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(
                                    move |pad, event: &gpui::MouseDownEvent, window, cx| {
                                        if pad.item_start(key, handle, event.into()) {
                                            press_focus.focus(window, cx);
                                        }
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        cx.notify();
                                    },
                                ),
                            )
                            .on_key_down(cx.listener(
                                move |pad, event: &gpui::KeyDownEvent, window, cx| {
                                    pad.active = key;
                                    pad.handle = handle;
                                    if pad.key(event, window.default_prevented()) {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                },
                            ))
                            .into_any_element(),
                    );
                }
            }
        }
        if let Behavior::Move(movement) = &self.behavior
            && let Some(draft) = movement.draft()
            && let Some(guides) = draft.guides.as_deref()
        {
            parts.extend(guides.iter().map(|guide| {
                Self::position(
                    ResizeBox {
                        x: guide.x1,
                        y: guide.y1,
                        width: (guide.x2 - guide.x1).max(1.),
                        height: (guide.y2 - guide.y1).max(1.),
                    },
                    scale,
                )
                .bg(colors.ink)
                .into_any_element()
            }));
        }
        if let Behavior::Resize(resize) = &self.behavior
            && self.title == "resize-draw"
        {
            let boxes = resize.boxes();
            for key in boxes.keys() {
                let Some(rect) = resize.r#box(key) else {
                    continue;
                };
                let focus = self
                    .item_focus
                    .borrow_mut()
                    .entry((key.clone(), ResizeHandle::r#move as usize))
                    .or_insert_with(|| cx.focus_handle().tab_stop(true))
                    .clone();
                let press_focus = focus.clone();
                let pointer_key = key.clone();
                let keyboard_key = key.clone();
                let id: gpui::SharedString = key.clone().into();
                parts.push(
                    Self::position(rect, scale)
                        .id(id.clone())
                        .aria_label(id)
                        .track_focus(&focus)
                        .border_2()
                        .border_color(gpui::rgb(0xf5c542))
                        .focus_visible(move |style| style.border_color(colors.ink))
                        .text_xs()
                        .child(key.trim_start_matches("Mark ").to_owned())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |pad, event: &gpui::MouseDownEvent, window, cx| {
                                if let Behavior::Resize(resize) = &mut pad.behavior {
                                    resize.pointerdown(
                                        &pointer_key,
                                        ResizeHandle::r#move,
                                        event.into(),
                                    );
                                }
                                press_focus.focus(window, cx);
                                window.prevent_default();
                                cx.notify();
                            }),
                        )
                        .on_key_down(cx.listener(
                            move |pad, event: &gpui::KeyDownEvent, window, cx| {
                                if let Behavior::Resize(resize) = &mut pad.behavior
                                    && !window.default_prevented()
                                    && resize
                                        .keydown(
                                            &event.keystroke,
                                            &keyboard_key,
                                            ResizeHandle::r#move,
                                        )
                                        .0
                                {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            },
                        ))
                        .into_any_element(),
                );
            }
            if !boxes.contains_key(&self.draw_key)
                && let Some(rect) = resize.r#box(&self.draw_key)
            {
                parts.push(
                    Self::position(rect, scale)
                        .border_2()
                        .border_color(gpui::rgb(0xf5c542))
                        .into_any_element(),
                );
            }
        }
        parts
    }

    fn move_focus(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Behavior::Move(movement) = &self.behavior else {
            return false;
        };
        if self.title == "move-zoom" || event.keystroke.modifiers.alt {
            return false;
        }
        let direction = match event.keystroke.key.as_str() {
            "left" => [-1., 0.],
            "right" => [1., 0.],
            "up" => [0., -1.],
            "down" => [0., 1.],
            _ => return false,
        };
        let candidates = || {
            items(self.title).iter().filter_map(|&(key, _, _, w, h)| {
                let point = move_position(movement, key)?;
                Some((
                    key,
                    SpatialRect {
                        left: point.x,
                        top: point.y,
                        right: point.x + w,
                        bottom: point.y + h,
                    },
                ))
            })
        };
        let Some((_, origin)) = candidates().find(|(key, _)| *key == self.active) else {
            return false;
        };
        if let Some(next) = nearest_in_direction(
            origin,
            candidates().filter(|(key, _)| *key != self.active),
            direction,
        ) {
            self.active = next;
            if let Some(focus) = self
                .item_focus
                .borrow()
                .get(&(next.into(), ResizeHandle::r#move as usize))
            {
                focus.focus(window, cx);
            }
        }
        true
    }

    fn controls(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let colors = styles::colors();
        let actions: &[&str] = match self.title {
            "area-picker" => &["Coral", "Marigold", "Fern", "Lagoon", "Iris"],
            "area-color" => &["Lock", "Reset"],
            "area-effect" => &["Hold", "Bypass"],
            "move-zoom" => &["50%", "100%", "150%", "Center", "Nudge"],
            "move-seating" => &["Reset Layout"],
            "resize-ratio" => &["Keep 16:9"],
            "resize-windows" => &["Maximize", "Grow"],
            "resize-draw" => &["Add Mark"],
            _ => &[],
        };
        let mut result = vec![
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .children(actions.iter().map(|&action| {
                    let checked = if action == "Bypass" {
                        self.bypass.get()
                    } else if let (Behavior::Area(area), Some((hue, point))) =
                        (&self.behavior, preset(action))
                    {
                        hex(hue, point) == hex(self.hue, area.value())
                    } else if let Some(percent) = action.strip_suffix('%') {
                        percent.parse::<f64>().ok() == Some(self.scale.get() * 100.)
                    } else {
                        matches!(action, "Hold" | "Lock" | "Keep 16:9") && self.toggle.get()
                    };
                    let button = if let Some((hue, point)) = preset(action) {
                        Button::new()
                            .aria_label(action)
                            .size_8()
                            .rounded_full()
                            .border_2()
                            .border_color(if checked { colors.ink } else { colors.paper })
                            .bg(shade(hue, point))
                            .focus_visible(move |style| style.border_color(colors.ink))
                    } else {
                        styles::button(Button::new(), false).child(if checked {
                            format!("✓ {action}")
                        } else {
                            action.into()
                        })
                    };
                    button.on_click(cx.listener(move |pad, _: &ButtonActionDetails, _, cx| {
                        pad.command(action);
                        cx.notify();
                    }))
                }))
                .into_any_element(),
        ];
        if let Behavior::Area(area) = &self.behavior {
            if self.title == "area-picker" {
                let view = cx.weak_entity();
                let app = cx.to_async();
                let hue = Slider::new()
                    .min(0.)
                    .max(359.)
                    .value(self.hue)
                    .on_value_change(move |value, _| {
                        let hue = value.as_ref()[0];
                        let view = view.clone();
                        app.spawn(async move |cx| {
                            cx.update(|cx| {
                                let _ = view.update(cx, |pad, cx| {
                                    pad.hue = hue;
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                    })
                    .w_full()
                    .max_w(px(272.))
                    .child(
                        SliderControl::new()
                            .w_full()
                            .h_6()
                            .flex()
                            .items_center()
                            .child(
                                SliderTrack::new()
                                    .relative()
                                    .w_full()
                                    .h_3()
                                    .rounded_full()
                                    .children((0..6).map(|i| {
                                        let stop = |n| gpui::hsla(n as f32 / 6., 1., 0.5, 1.);
                                        div()
                                            .absolute()
                                            .h_full()
                                            .w(gpui::relative(1. / 6.))
                                            .left(gpui::relative(i as f32 / 6.))
                                            .bg(gpui::linear_gradient(
                                                90.,
                                                gpui::linear_color_stop(stop(i), 0.),
                                                gpui::linear_color_stop(stop(i + 1), 1.),
                                            ))
                                    }))
                                    .child(
                                        SliderThumb::new()
                                            .aria_label("Hue")
                                            .size_4()
                                            .rounded_full()
                                            .border_2()
                                            .border_color(gpui::white())
                                            .bg(gpui::hsla((self.hue / 360.) as f32, 1., 0.5, 1.))
                                            .focus_visible(move |thumb| {
                                                thumb.border_color(colors.ink)
                                            }),
                                    ),
                            ),
                    );
                result.insert(0, hue.into_any_element());
            }
            if matches!(self.title, "area-color" | "area-picker") {
                result.insert(
                    0,
                    div()
                        .w_full()
                        .max_w(px(272.))
                        .h_6()
                        .rounded_md()
                        .bg(shade(self.hue, area.value()))
                        .into_any_element(),
                );
            }
            if self.title == "area-focal" {
                let point = area.value();
                result.push(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(
                            [
                                ("Banner", 3., 120.),
                                ("Square", 1., 64.),
                                ("Story", 9. / 16., 45.),
                            ]
                            .map(|(name, aspect, width)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .text_xs()
                                    .child(
                                        div()
                                            .relative()
                                            .overflow_hidden()
                                            .rounded_md()
                                            .w(px(width))
                                            .h(px(width / aspect))
                                            .child(photo(aspect, point)),
                                    )
                                    .child(name)
                            }),
                        )
                        .into_any_element(),
                );
            }
        }
        if let Behavior::Move(movement) = &self.behavior
            && self.title == "move-live"
        {
            result.push(
                div()
                    .relative()
                    .w(px(136.))
                    .h(px(88.))
                    .border_1()
                    .border_color(colors.line)
                    .children(
                        items(self.title)
                            .iter()
                            .filter_map(|&(key, _, _, width, height)| {
                                let point = move_position(movement, key)?;
                                Some(
                                    Self::position(
                                        ResizeBox {
                                            x: point.x,
                                            y: point.y,
                                            width,
                                            height,
                                        },
                                        0.5,
                                    )
                                    .debug_selector(move || format!("pad-live-{key}"))
                                    .rounded_md()
                                    .bg(colors.surface_2)
                                    .text_color(colors.ink)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .children(artwork(key, 16.)),
                                )
                            }),
                    )
                    .into_any_element(),
            );
        }
        result
    }

    fn command(&mut self, action: &str) {
        match &mut self.behavior {
            Behavior::Area(area) => match action {
                "Lock" => {
                    self.toggle.set(!self.toggle.get());
                    area.refresh();
                }
                "Hold" => self.toggle.set(!self.toggle.get()),
                "Bypass" => {
                    self.bypass.set(!self.bypass.get());
                    area.refresh();
                }
                "Reset" => {
                    area.set(Point { x: 60., y: 80. });
                }
                color => {
                    let Some((hue, point)) = preset(color) else {
                        return;
                    };
                    self.hue = hue;
                    area.set(point);
                }
            },
            Behavior::Move(movement) => match action {
                "50%" => self.scale.set(0.5),
                "100%" => self.scale.set(1.),
                "150%" => self.scale.set(1.5),
                "Center" => {
                    movement.move_to("Circle", Point { x: 112., y: 64. });
                }
                "Nudge" => {
                    movement.move_by(&["Circle".into()], Point { x: 10., y: 0. });
                }
                "Reset Layout" => {
                    movement.cancel();
                    movement.sync_positions(
                        items(self.title)
                            .iter()
                            .map(|&(key, x, y, _, _)| (key.into(), Point { x, y }))
                            .collect(),
                    );
                }
                _ => {}
            },
            Behavior::Resize(resize) => match action {
                "Keep 16:9" => self.toggle.set(!self.toggle.get()),
                "Maximize" => {
                    resize.resize_to(
                        "Mail",
                        ResizeBox {
                            x: 0.,
                            y: 0.,
                            width: 360.,
                            height: 220.,
                        },
                    );
                }
                "Grow" => {
                    resize.resize_by("Mail", ResizeHandle::Se, Point { x: 40., y: 40. });
                }
                "Add Mark" => {
                    self.drawing += 1;
                    resize.resize_to(
                        &format!("Mark {}", self.drawing),
                        ResizeBox {
                            x: 104.,
                            y: 64.,
                            width: 64.,
                            height: 48.,
                        },
                    );
                }
                _ => {}
            },
        }
    }
}

impl Render for Pad {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |pad, window, cx| {
                if !window.is_window_active() {
                    pad.cancel_manipulation();
                    cx.notify();
                }
            }));
        }
        if let Some(message) = self.announcement.take() {
            announce(
                message,
                AnnounceOptions {
                    priority: AnnouncePriority::Assertive,
                    window: Some(window.window_handle()),
                },
                cx,
            );
        }
        let (rect, value) = self.geometry();
        let bounds = self.bounds.clone();
        let (width, height) = stage_size(self.title);
        let max_zoom = match self.title {
            "move-zoom" => 1.5,
            "resize-windows" => 0.75,
            _ => 1.,
        };
        let fit = if matches!(self.behavior, Behavior::Area(_)) {
            1.
        } else {
            display_scale(self.title, max_zoom, bounds.get()) / max_zoom
        };
        let entity = cx.entity().downgrade();
        let measure = canvas(
            move |measured, _, cx| {
                let measured: Rect = measured.into();
                if bounds.replace(measured).width() != measured.width() {
                    entity.update(cx, |_, cx| cx.notify()).ok();
                }
            },
            |_, (), _, _| {},
        );
        let controls_first = matches!(
            self.title,
            "move-zoom" | "move-seating" | "resize-windows" | "resize-ratio" | "resize-draw"
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.label())
            .when(controls_first, |element| {
                element.children(self.controls(cx))
            })
            .child(
                div()
                    .id("manipulation-pad")
                    .debug_selector(|| "manipulation-pad".into())
                    .track_focus(&self.focus)
                    .aria_label(self.label())
                    .when(matches!(self.title, "move-group" | "move-desktop"), |e| {
                        e.role(Role::ListBox).a11y_synthetic_children(|tree| {
                            tree.parent_node().set_multiselectable()
                        })
                    })
                    .when_some(
                        match &self.behavior {
                            Behavior::Area(area) => Some(area.thumb_attrs()),
                            _ => None,
                        },
                        |element, attrs| {
                            element
                                .track_focus(&self.focus.clone().tab_stop(attrs.focusable))
                                .role(attrs.role)
                                .aria_value(attrs.text)
                                .a11y_synthetic_children(move |tree| {
                                    let node = tree.parent_node();
                                    node.set_role_description(attrs.role_description);
                                    node.set_min_numeric_value(attrs.min);
                                    node.set_max_numeric_value(attrs.max);
                                    node.set_numeric_value(attrs.now);
                                    if attrs.disabled {
                                        node.set_disabled();
                                    }
                                })
                        },
                    )
                    .relative()
                    .overflow_hidden()
                    .w_full()
                    .max_w(px((width * max_zoom) as f32 + 2.))
                    .h(px((height * max_zoom * fit) as f32 + 2.))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_2)
                    .focus_visible(move |style| style.border_color(colors.ink))
                    .child(measure.absolute().inset_0())
                    .children(self.decoration())
                    .children(self.parts(window, cx, rect))
                    .children(self.lasso.as_ref().and_then(Lasso::style).map(|rect| {
                        div()
                            .absolute()
                            .border_1()
                            .border_color(colors.ink)
                            .left(px(rect.left as f32))
                            .top(px(rect.top as f32))
                            .w(px(rect.width() as f32))
                            .h(px(rect.height() as f32))
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|pad, event: &gpui::MouseDownEvent, window, cx| {
                            if !window.default_prevented() && pad.start(event.into()) {
                                pad.focus.focus(window, cx);
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|pad, event: &gpui::MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            pad.movement(event.into());
                        } else if event.pressed_button.is_none() {
                            // The host missed mouse-up. Commit the last held sample.
                            pad.end(event.into());
                        }
                        cx.notify();
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|pad, event: &gpui::MouseUpEvent, _, cx| {
                            pad.end(event.into());
                            cx.notify();
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|pad, event: &gpui::MouseUpEvent, _, cx| {
                            pad.end(event.into());
                            cx.notify();
                        }),
                    )
                    .on_key_down(cx.listener(|pad, event: &gpui::KeyDownEvent, window, cx| {
                        if pad.key(event, window.default_prevented()) {
                            window.prevent_default();
                            cx.notify();
                        }
                    })),
            )
            .child(div().text_sm().child(match self.title {
                "area" | "area-picker" | "area-color" | "area-effect" | "area-focal" => value,
                _ => format!("{}: {value}", self.active),
            }))
            .when(!controls_first, |element| {
                element.children(self.controls(cx))
            })
    }
}

pub(super) fn pad(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    mode: Mode,
) -> impl IntoElement {
    window.use_keyed_state("behavior-pad", cx, |_, cx| {
        let selection = Rc::new(RefCell::new(if title == "resize-slide" {
            vec!["Photo".into()]
        } else {
            Vec::new()
        }));
        let bounds = Rc::new(Cell::new(Rect {
            left: 0.,
            top: 0.,
            right: stage_size(title).0,
            bottom: stage_size(title).1,
        }));
        let zoom = Rc::new(Cell::new(match mode {
            Mode::Move { scale, .. } => scale,
            _ if title == "resize-windows" => 0.75,
            _ => 1.,
        }));
        let toggle = Rc::new(Cell::new(title == "resize-ratio"));
        let announcement = Rc::new(RefCell::new(None));
        let speak = {
            let announcement = announcement.clone();
            move |message, _| {
                announcement.replace(Some(message));
            }
        };
        let bypass = Rc::new(Cell::new(false));
        let behavior = match mode {
            Mode::Area => Behavior::Area(area_model(title, toggle.clone(), bypass.clone())),
            Mode::Move { step, .. } => {
                let positions: Positions = items(title)
                    .iter()
                    .map(|&(key, x, y, _, _)| (key.into(), Point { x, y }))
                    .collect();
                let stored = Rc::new(RefCell::new(positions.clone()));
                Behavior::Move(create_move(
                    positions,
                    MoveOptions {
                        step: Some(Box::new(move || step)),
                        scale: Some(Box::new({
                            let scale = zoom.clone();
                            let bounds = bounds.clone();
                            move || display_scale(title, scale.get(), bounds.get())
                        })),
                        set: Some(Box::new({
                            let stored = stored.clone();
                            move |positions, details| {
                                report_move(title, &stored.borrow(), &positions, details.reason);
                                *stored.borrow_mut() = positions;
                                true
                            }
                        })),
                        bounds: Some(Box::new(move |key| {
                            let &(_, _, _, width, height) =
                                items(title).iter().find(|item| item.0 == key)?;
                            let (stage_width, stage_height) = stage_size(title);
                            if matches!(title, "move-board" | "move-seating") {
                                let seating = title == "move-seating";
                                let half = if seating {
                                    (stage_width / 32.).floor() * 16.
                                } else {
                                    stage_width / 2.
                                };
                                return Some(MoveBounds {
                                    min: Point {
                                        x: -half,
                                        y: if seating { 48. } else { 0. },
                                    },
                                    max: Point {
                                        x: half - width,
                                        y: stage_height - height,
                                    },
                                });
                            }
                            let max = match title {
                                "move" | "move-live" => Point { x: 216., y: 120. },
                                "move-group" => Point { x: 180., y: 140. },
                                "move-zoom" => Point { x: 224., y: 128. },
                                _ => Point {
                                    x: stage_width - width,
                                    y: stage_height - height,
                                },
                            };
                            Some(MoveBounds {
                                min: Point::default(),
                                max,
                            })
                        })),
                        snap: (title == "move-snap").then(|| {
                            Box::new(move |offset, keys: &[String], event| {
                                alignment(&stored.borrow(), offset, keys, event)
                            }) as _
                        }),
                        group: matches!(title, "move-group" | "move-desktop").then(|| {
                            Box::new({
                                let selection = selection.clone();
                                move |key: &str| {
                                    let selected = selection.borrow();
                                    if selected.iter().any(|item| item == key) {
                                        selected.clone()
                                    } else {
                                        vec![key.into()]
                                    }
                                }
                            }) as _
                        }),
                        on_draft_change: (title == "move-live").then(|| {
                            let mut count = 0;
                            Box::new(
                                move |draft: Option<
                                    &gpui_ui_sdk::direct_manipulation::MoveDraft,
                                >,
                                      _: Pointer| {
                                    if draft.is_some() {
                                        count += 1;
                                    } else {
                                        log(format!("Sent {count} updates before the drop"));
                                        count = 0;
                                    }
                                },
                            ) as _
                        }),
                        announce: Some(Box::new(speak)),
                        message: Some(Box::new(move |msg| {
                            let label = msg.label;
                            let count = msg.keys.len();
                            let at = msg.at;
                            match title {
                                "move-board" => format!("{label} moved."),
                                "move-desktop" if count > 1 => format!("Moved {count} files."),
                                "move-desktop" => format!("Moved {label}."),
                                "move-group" if count > 1 => format!("Moved {count} notes."),
                                "move-group" => format!("{label} is at {}, {}.", at.x, at.y),
                                "move-seating" => format!(
                                    "{label} is {} squares {} of center and {} back.",
                                    at.x.abs() / 16.,
                                    if at.x < 0. { "left" } else { "right" },
                                    at.y / 16.
                                ),
                                _ => move_message(msg),
                            }
                        })),
                        disabled: Some(Box::new(locked)),
                        ..Default::default()
                    },
                ))
            }
            Mode::Resize { step, aspect } => Behavior::Resize(create_resize(ResizeOptions {
                boxes: items(title)
                    .iter()
                    .map(|&(key, x, y, width, height)| {
                        (
                            key.into(),
                            ResizeBox {
                                x,
                                y,
                                width,
                                height,
                            },
                        )
                    })
                    .collect(),
                set: Some(Rc::new({
                    let count = Cell::new(1);
                    move |boxes, details| {
                        match title {
                            "resize" => {
                                let frame = boxes["Frame"];
                                let reason = match details.reason {
                                    ResizeReason::Drag => "drag",
                                    ResizeReason::ResizeKey => "resize-key",
                                    ResizeReason::Imperative => "imperative",
                                };
                                log(format!(
                                    "{} × {} at {}, {} ({reason})",
                                    frame.width, frame.height, frame.x, frame.y
                                ));
                            }
                            "resize-ratio" => {
                                let video = boxes["Video"];
                                log(format!(
                                    "{} × {}",
                                    video.width.round(),
                                    video.height.round()
                                ));
                            }
                            "resize-draw" if boxes.len() > count.get() => {
                                count.set(boxes.len());
                                if let Some((key, rect)) = boxes.iter().max_by_key(|(key, _)| {
                                    key.strip_prefix("Mark ")
                                        .and_then(|id| id.parse::<u32>().ok())
                                }) {
                                    log(format!("{key} drawn, {} × {}", rect.width, rect.height));
                                }
                            }
                            _ => {}
                        }
                        true
                    }
                })),
                step: Some(Rc::new(move || step)),
                large_step: (title == "resize-ratio").then(|| Rc::new(|| 16.) as _),
                min: Some(Rc::new(move |key| {
                    let (x, y) = match title {
                        "resize" => (60., 40.),
                        "resize-dashboard" => (96., 64.),
                        "resize-ratio" => (96., 54.),
                        "resize-windows" => (100., 60.),
                        "resize-region" => (48., 32.),
                        "resize-slide" if key == "Photo" => (64., 48.),
                        "resize-slide" => (96., 32.),
                        _ => (16., 16.),
                    };
                    Some(Point { x, y })
                })),
                max: (title == "resize-ratio")
                    .then(|| Rc::new(|_: &str| Some(Point { x: 256., y: 144. })) as _),
                bounds: Some(Rc::new(move |_| {
                    let (width, height) = stage_size(title);
                    if title == "resize-dashboard" {
                        let half = (width / 32.).floor() * 16.;
                        return Some(ResizeBox {
                            x: -half,
                            y: 0.,
                            width: half * 2.,
                            height,
                        });
                    }
                    Some(ResizeBox {
                        x: 0.,
                        y: 0.,
                        width,
                        height,
                    })
                })),
                announce: Some(Rc::new(speak)),
                message: Some(Rc::new(move |msg| {
                    let label = msg.label;
                    let rect = msg.r#box;
                    match title {
                        "resize-windows" | "resize-dashboard"
                            if msg.handle == ResizeHandle::r#move =>
                        {
                            format!("{label} moved.")
                        }
                        "resize-windows" => {
                            format!("{label} is {} by {}.", rect.width, rect.height)
                        }
                        "resize-dashboard" => format!(
                            "{label} is {} by {} squares.",
                            rect.width / 16.,
                            rect.height / 16.
                        ),
                        "resize-region" => {
                            format!("Capture area is {} by {} pixels.", rect.width, rect.height)
                        }
                        _ => resize_message(msg),
                    }
                })),
                disabled: Some(Rc::new(locked)),
                scale: Some(Rc::new({
                    let zoom = zoom.clone();
                    let bounds = bounds.clone();
                    move || display_scale(title, zoom.get(), bounds.get())
                })),
                aspect: Some(Rc::new({
                    let toggle = toggle.clone();
                    move |key| {
                        if title == "resize-slide" && key == "Photo" {
                            Some(4. / 3.)
                        } else if aspect && toggle.get() {
                            Some(16. / 9.)
                        } else {
                            None
                        }
                    }
                })),
                ..Default::default()
            })),
        };
        Pad {
            behavior,
            title,
            active: if matches!(mode, Mode::Area) {
                ITEM
            } else if title == "resize-slide" {
                "Photo"
            } else {
                items(title)[0].0
            },
            handle: ResizeHandle::Se,
            raised_notes: Vec::new(),
            selection,
            scale: zoom,
            toggle,
            lasso: (title == "move-desktop")
                .then(|| create_lasso(Vec::new(), LassoOptions::default())),
            announcement,
            drawing: 1,
            draw_key: String::new(),
            hue: if title == "area-picker" { 8. } else { 210. },
            bypass,
            focus: cx.focus_handle().tab_stop(matches!(mode, Mode::Area)),
            slide_focus: RefCell::new(Vec::new()),
            activation: None,
            item_focus: RefCell::new(Default::default()),
            bounds,
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext, point, px};

    #[gpui::test]
    fn live_move_cancels_on_escape_and_commits_the_last_held_sample_on_a_missed_release(
        cx: &mut TestAppContext,
    ) {
        let view = crate::tests::mount("behaviors/move-live", cx);
        let main = "pad-item-Cactus";
        let preview = "pad-live-Cactus";
        let before = view.debug_bounds(main).unwrap();
        let small_before = view.debug_bounds(preview).unwrap();
        let from = before.center();
        let to = from + point(px(32.), px(20.));
        for escape in [true, false] {
            view.simulate_mouse_down(from, MouseButton::Left, Default::default());
            view.simulate_mouse_move(to, MouseButton::Left, Default::default());
            view.run_until_parked();
            assert_ne!(view.debug_bounds(main).unwrap(), before);
            assert_ne!(view.debug_bounds(preview).unwrap(), small_before);
            if escape {
                crate::tests::press("escape", view);
            } else {
                view.simulate_mouse_move(to + point(px(10.), px(12.)), None, Default::default());
                view.run_until_parked();
            }
            let shift = if escape {
                point(px(0.), px(0.))
            } else {
                to - from
            };
            assert_eq!(
                view.debug_bounds(main).unwrap().origin,
                before.origin + shift
            );
            assert_eq!(
                view.debug_bounds(preview).unwrap().origin,
                small_before.origin + shift * 0.5
            );
            view.simulate_mouse_up(to, MouseButton::Left, Default::default());
            assert_eq!(
                crate::shared::LOGGED.take(),
                ["Sent 2 updates before the drop"]
            );
        }
    }

    #[gpui::test]
    fn desktop_lasso_moves_both_selected_files_by_one_step(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/move-desktop", cx);
        gpui_ui_sdk::testing::settle(view);
        let board = view.debug_bounds("manipulation-pad").unwrap();
        let projects = view.debug_bounds("pad-item-Projects").unwrap();
        let notes = view.debug_bounds("pad-item-Notes.txt").unwrap();
        let invoices = view.debug_bounds("pad-item-Invoices").unwrap();
        let start = board.origin + point(px(6.), px(6.));
        let end = notes.center();
        view.simulate_mouse_down(start, MouseButton::Left, Default::default());
        view.simulate_mouse_move(end, MouseButton::Left, Default::default());
        view.simulate_mouse_up(end, MouseButton::Left, Default::default());
        view.simulate_mouse_down(projects.center(), MouseButton::Left, Default::default());
        view.simulate_mouse_up(projects.center(), MouseButton::Left, Default::default());
        crate::tests::press("alt-right", view);
        gpui_ui_sdk::testing::settle(view);
        assert_eq!(
            view.debug_bounds("pad-item-Projects").unwrap().left(),
            projects.left() + px(4.)
        );
        assert_eq!(
            view.debug_bounds("pad-item-Notes.txt").unwrap().left(),
            notes.left() + px(4.)
        );
        assert_eq!(view.debug_bounds("pad-item-Invoices"), Some(invoices));
    }

    #[gpui::test]
    fn frame_corner_stops_at_the_pinned_minimum(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/resize", cx);
        let before = view.debug_bounds("pad-item-Frame").unwrap();
        let from = view.debug_bounds("pad-handle-Frame-Se").unwrap().center();
        let to = from - point(px(120.), px(84.));
        view.simulate_mouse_down(from, MouseButton::Left, Default::default());
        view.simulate_mouse_move(to, MouseButton::Left, Default::default());
        view.simulate_mouse_up(to, MouseButton::Left, Default::default());
        view.run_until_parked();
        let after = view.debug_bounds("pad-item-Frame").unwrap();
        assert_eq!(after.origin, before.origin);
        assert_eq!((after.size.width, after.size.height), (px(60.), px(40.)));
    }

    #[gpui::test]
    fn slide_shows_handles_for_the_selected_layer(cx: &mut TestAppContext) {
        let view = crate::tests::mount("behaviors/resize-slide", cx);
        assert!(view.debug_bounds("pad-handle-Photo-Se").is_some());
        assert!(view.debug_bounds("pad-handle-Title-E").is_none());
        let title = view.debug_bounds("pad-item-Title").unwrap().center();
        view.simulate_mouse_down(title, MouseButton::Left, Default::default());
        view.simulate_mouse_up(title, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(view.debug_bounds("pad-handle-Photo-Se").is_none());
        assert!(view.debug_bounds("pad-handle-Title-E").is_some());
    }

    #[gpui::test]
    fn area_focus_keys_and_disabled_presses_use_the_owner_value(cx: &mut TestAppContext) {
        use crate::tests::{focused, mount, press};
        let view = mount("behaviors/area-color", cx);
        let center = view.debug_bounds("manipulation-pad").unwrap().center();
        view.simulate_mouse_down(center, MouseButton::Left, Default::default());
        view.simulate_mouse_up(center, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert_eq!(focused(view)["label"], "Color");
        assert_eq!(
            crate::shared::LOGGED.take(),
            ["Saved 50% saturation, 50% brightness"]
        );
        press("shift-right", view);
        assert_eq!(
            crate::shared::LOGGED.take(),
            ["Saved 60% saturation, 50% brightness"]
        );
        press("tab", view);
        crate::tests::complete_key("space", view);
        view.simulate_mouse_down(center, MouseButton::Left, Default::default());
        view.simulate_mouse_up(center, MouseButton::Left, Default::default());
        view.run_until_parked();
        assert!(crate::shared::LOGGED.take().is_empty());
    }

    #[gpui::test]
    fn pads_publish_native_pointer_changes_at_release(cx: &mut TestAppContext) {
        for (id, prefix) in [
            ("area-color", "Saved"),
            ("move", "Cactus moved to"),
            ("resize", "108 × 76 at 96, 60 (drag)"),
        ] {
            let demo = format!("behaviors/{id}");
            let view = crate::tests::mount(&demo, cx);
            let bounds = view.debug_bounds("manipulation-pad").unwrap();
            let from = match id {
                "move" => bounds.origin + point(px(34.), px(42.)),
                "resize" => view
                    .debug_bounds("frame-northwest-handle")
                    .unwrap()
                    .center(),
                _ => bounds.center(),
            };
            let to = from + point(px(28.), px(19.));
            view.simulate_mouse_down(from, MouseButton::Left, Default::default());
            view.simulate_mouse_move(to, MouseButton::Left, Default::default());
            view.run_until_parked();
            assert!(crate::shared::LOGGED.take().is_empty());
            view.simulate_mouse_up(to, MouseButton::Left, Default::default());
            view.run_until_parked();
            let logged = crate::shared::LOGGED.take();
            assert!(
                logged.iter().any(|line| line.starts_with(prefix)),
                "{id}: {logged:?}"
            );
        }
    }
}
