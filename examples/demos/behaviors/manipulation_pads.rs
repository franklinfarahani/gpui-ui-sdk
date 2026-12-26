// Adapted from UI SDK’s Area, Move and Resize examples (Apache-2.0).
use crate::shared::{log, styles};
use gpui::accesskit::Role;
use gpui::{App, Context, FocusHandle, MouseButton, Render, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::direct_manipulation::{
    Area, AreaAxis, AreaOptions, Move, MoveBounds, MoveOptions, MoveSnap, Pointer, Positions, Rect,
    Resize, ResizeBox, ResizeHandle, ResizeLimits, ResizeOptions, SnapGuide, create_area,
    create_move, create_resize,
};
use gpui_ui_sdk::{
    button::{Button, ButtonActionDetails},
    direct_manipulation::Point,
    focus::{SpatialRect, nearest_in_direction},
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
            ("Cactus", 24., 28., 46., 42.),
            ("Lemon", 108., 96., 46., 42.),
            ("Rocket", 192., 20., 46., 42.),
        ],
        "move-board" => &[
            ("Book the venue", 16., 32., 106., 76.),
            ("Send invites", 144., 48., 106., 76.),
            ("Order the cake", 32., 148., 106., 76.),
            ("Make a playlist", 152., 164., 106., 76.),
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
            ("Circle", 40., 40., 44., 44.),
            ("Square", 168., 88., 44., 44.),
        ],
        "move-seating" => &[
            ("Stage", 72., 8., 128., 42.),
            ("Table 1", 24., 80., 52., 52.),
            ("Table 2", 104., 80., 52., 52.),
            ("Table 3", 184., 80., 52., 52.),
            ("Table 4", 56., 176., 52., 52.),
            ("Table 5", 152., 176., 52., 52.),
        ],
        "move-desktop" => &[
            ("Projects", 16., 16., 74., 48.),
            ("Invoices", 16., 96., 74., 48.),
            ("Notes.txt", 96., 16., 74., 48.),
            ("Cover.png", 96., 96., 74., 48.),
            ("Demo.mp3", 16., 176., 74., 48.),
        ],
        "resize-dashboard" => &[
            ("Revenue", 8., 12., 144., 96.),
            ("Visitors", 168., 12., 96., 96.),
            ("Open orders", 8., 124., 256., 96.),
        ],
        "resize-windows" => &[
            ("Mail", 20., 20., 160., 100.),
            ("Notes", 200., 100., 140., 100.),
        ],
        "resize-slide" => &[
            ("Title", 16., 16., 142., 40.),
            ("Photo", 120., 62., 132., 99.),
        ],
        "resize-region" => &[("Capture area", 56., 48., 160., 96.)],
        "resize-ratio" => &[("Video", 56., 43., 160., 90.)],
        "resize-draw" => &[("Mark 1", 24., 24., 72., 56.)],
        _ => &[("Frame", 68., 40., 136., 96.)],
    }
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
    let mut nearest = [None::<(f64, f64)>; 2];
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
                        && nearest[axis].is_none_or(|(nearest, _)| shift.abs() < nearest.abs())
                    {
                        nearest[axis] = Some((shift, guide));
                    }
                }
            }
        }
    }
    let mut guides = Vec::new();
    if let Some((shift, x)) = nearest[0] {
        result.offset.x += shift;
        guides.push(SnapGuide {
            x1: x,
            x2: x,
            y1: 0.,
            y2: 176.,
        });
    }
    if let Some((shift, y)) = nearest[1] {
        result.offset.y += shift;
        guides.push(SnapGuide {
            x1: 0.,
            x2: 272.,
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

enum Behavior {
    Area(Area),
    Move(Move),
    Resize(Resize),
}

#[derive(Clone, Copy)]
pub(super) enum Mode {
    Area { step: f64 },
    Move { step: f64, scale: f64 },
    Resize { step: f64, aspect: bool },
}

struct Pad {
    title: &'static str,
    behavior: Behavior,
    focus: FocusHandle,
    item_focus: RefCell<std::collections::HashMap<(&'static str, usize), FocusHandle>>,
    bounds: Rc<Cell<Rect>>,
    active: &'static str,
    handle: ResizeHandle,
    selection: Rc<RefCell<Vec<String>>>,
    scale: Rc<Cell<f64>>,
    toggle: Rc<Cell<bool>>,
    lasso: Option<(Point, Point)>,
    drawing: u32,
    draw_key: String,
    hue: f64,
    hue_active: bool,
    effect_pressed: bool,
    bypass: bool,
}

impl Pad {
    fn start(&mut self, event: Pointer) -> bool {
        match &mut self.behavior {
            Behavior::Area(area) => {
                let started = area.pointerdown(event, self.bounds.get(), false);
                self.effect_pressed = started && self.title == "area-effect";
                started
            }
            Behavior::Move(_) if self.title == "move-desktop" => {
                self.lasso = Some((event.position, event.position));
                true
            }
            Behavior::Resize(resize) if self.title == "resize-draw" => {
                self.drawing += 1;
                self.draw_key = format!("Mark {}", self.drawing);
                let bounds = self.bounds.get();
                resize.surface_pointerdown(
                    &self.draw_key,
                    Point {
                        x: event.position.x - bounds.left,
                        y: event.position.y - bounds.top,
                    },
                    event.position,
                )
            }
            _ => false,
        }
    }

    fn item_start(&mut self, key: &'static str, handle: ResizeHandle, event: Pointer) -> bool {
        self.active = key;
        self.handle = handle;
        match &mut self.behavior {
            Behavior::Move(movement) => {
                let mut selected = self.selection.borrow_mut();
                if event.modifiers.shift && !locked(key) {
                    if let Some(index) = selected.iter().position(|item| item == key) {
                        selected.remove(index);
                    } else {
                        selected.push(key.into());
                    }
                } else if !selected.iter().any(|item| item == key) && !locked(key) {
                    *selected = vec![key.into()];
                }
                drop(selected);
                movement.pointer_down(event, key)
            }
            Behavior::Resize(resize) => resize.pointerdown(key, handle, event.position),
            Behavior::Area(_) => false,
        }
    }

    fn movement(&mut self, event: Pointer) {
        if let Some((_, end)) = &mut self.lasso {
            *end = event.position;
            return;
        }
        match &mut self.behavior {
            Behavior::Area(area) => area.pointer_move(event, self.bounds.get(), false),
            Behavior::Move(movement) => movement.pointer_move(event),
            Behavior::Resize(resize) => {
                resize.drag(event);
            }
        }
    }

    fn end(&mut self, event: Pointer) {
        if let Some((start, end)) = self.lasso.take() {
            let bounds = self.bounds.get();
            if let Behavior::Move(movement) = &self.behavior {
                *self.selection.borrow_mut() = items(self.title)
                    .iter()
                    .filter_map(|&(key, _, _, w, h)| {
                        let point = move_position(movement, key)?;
                        let x = bounds.left + point.x;
                        let y = bounds.top + point.y;
                        (x <= start.x.max(end.x)
                            && x + w >= start.x.min(end.x)
                            && y <= start.y.max(end.y)
                            && y + h >= start.y.min(end.y))
                        .then(|| key.to_owned())
                    })
                    .collect();
            }
            return;
        }
        match &mut self.behavior {
            Behavior::Area(area) => {
                area.pointer_up(event);
                if std::mem::take(&mut self.effect_pressed) && !self.toggle.get() {
                    area.sync_value(Point { x: 0.70, y: 0.20 });
                }
            }
            Behavior::Move(movement) => {
                if movement.pointer_up(event) {
                    log(format!(
                        "Placed {} {:?}",
                        self.active,
                        move_position(movement, self.active)
                    ));
                }
            }
            Behavior::Resize(resize) => {
                if let Some(change) = resize.finish_drag(event) {
                    log(format!(
                        "Resized to {} by {}",
                        change.rect.width, change.rect.height
                    ));
                }
            }
        }
    }

    fn key(&mut self, event: &gpui::KeyDownEvent, prevented: bool) -> bool {
        match &mut self.behavior {
            Behavior::Area(area) => area.keydown(&event.keystroke, false, prevented),
            Behavior::Move(movement) => {
                if self.title == "move-desktop" && event.keystroke.key == "space" {
                    *self.selection.borrow_mut() = vec![self.active.into()];
                    true
                } else {
                    movement.key_down(&event.keystroke, self.active)
                }
            }
            Behavior::Resize(resize) => {
                resize
                    .keydown(
                        self.active,
                        self.handle,
                        &event.keystroke.key,
                        event.keystroke.modifiers.shift,
                        (1., 10.),
                        ResizeLimits::default(),
                    )
                    .0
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
                    format!("{:.0}%, {:.0}%", value.x * 100., value.y * 100.),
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
            "area" => "Warmth and energy",
            "area-picker" | "area-color" => "Saturation and brightness",
            "area-effect" => "Effect pad",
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

    fn height(&self) -> f32 {
        match self.title {
            "area-picker" | "area-color" => 272.,
            "move-board" | "move-seating" | "move-desktop" | "resize-windows"
            | "resize-dashboard" => 248.,
            _ => 176.,
        }
    }

    fn color(&self, value: Point) -> gpui::Rgba {
        let hue = self.hue / 60.;
        let c = value.x * value.y;
        let mid = c * (1. - (hue.rem_euclid(2.) - 1.).abs());
        let (r, g, b) = match hue as u32 % 6 {
            0 => (c, mid, 0.),
            1 => (mid, c, 0.),
            2 => (0., c, mid),
            3 => (0., mid, c),
            4 => (mid, 0., c),
            _ => (c, 0., mid),
        };
        let m = value.y - c;
        gpui::Rgba {
            r: (r + m) as f32,
            g: (g + m) as f32,
            b: (b + m) as f32,
            a: 1.,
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

    fn parts(&self, cx: &mut Context<Self>, thumb: ResizeBox) -> Vec<gpui::AnyElement> {
        let colors = styles::colors();
        let mut parts = Vec::new();
        if let Behavior::Area(area) = &self.behavior {
            if matches!(self.title, "area-picker" | "area-color") {
                for row in 0..12 {
                    for col in 0..12 {
                        let swatch = self.color(Point {
                            x: col as f64 / 11.,
                            y: 1. - row as f64 / 11.,
                        });
                        parts.push(
                            div()
                                .absolute()
                                .left(gpui::relative(col as f32 / 12.))
                                .top(gpui::relative(row as f32 / 12.))
                                .w(gpui::relative(1. / 12.))
                                .h(gpui::relative(1. / 12.))
                                .bg(swatch)
                                .into_any_element(),
                        );
                    }
                }
            } else if self.title == "area-effect" {
                let filter = area.value();
                let cutoff = 20. * 1_000_f64.powf(filter.x);
                let q = 0.7 + filter.y * 7.;
                parts.push(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            let mut path = gpui::PathBuilder::stroke(px(2.));
                            for step in 0..=80 {
                                let x = step as f32 / 80.;
                                let ratio = 20. * 1_000_f64.powf(f64::from(x)) / cutoff;
                                let gain = 1. / (1. - ratio * ratio).hypot(ratio / q);
                                let db = (20. * gain.log10()).clamp(-40., 20.);
                                let y = (0.05 + (20. - db) / 60. * 0.9) as f32;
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
                parts.push(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(gpui::rgb(0x769faa))
                        .child(
                            div()
                                .absolute()
                                .left_8()
                                .bottom_0()
                                .w(px(120.))
                                .h(px(85.))
                                .rounded_full()
                                .bg(gpui::rgb(0x315954)),
                        )
                        .child(
                            div()
                                .absolute()
                                .right_4()
                                .top_4()
                                .size(px(38.))
                                .rounded_full()
                                .bg(gpui::rgb(0xf2d486)),
                        )
                        .into_any_element(),
                );
            }
            parts.push(
                Self::position(thumb, 1.)
                    .rounded_full()
                    .border_2()
                    .border_color(gpui::white())
                    .bg(self.color(area.value()))
                    .into_any_element(),
            );
            return parts;
        }
        let scale = self.scale.get();
        for (index, &(key, _, _, width, height)) in items(self.title).iter().enumerate() {
            let (rect, resize) = match &self.behavior {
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
            let selected = self.selection.borrow().iter().any(|item| item == key);
            let fill = gpui::rgb([0xf5c542, 0x7cc4f8, 0xf59bb5, 0x8fd694][index % 4]);
            let handle = if resize {
                ResizeHandle::r#move
            } else {
                ResizeHandle::Se
            };
            let focus = self
                .item_focus
                .borrow_mut()
                .entry((key, ResizeHandle::r#move as usize))
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone();
            let press_focus = focus.clone();
            let part = Self::position(rect, scale)
                .id(key)
                .track_focus(&focus)
                .aria_label(key)
                .rounded_md()
                .bg(fill)
                .border_1()
                .border_color(if selected { colors.ink } else { colors.line })
                .focus_visible(move |style| style.border_color(gpui::black()))
                .text_color(gpui::black())
                .text_xs()
                .px_1()
                .child(match key {
                    "Cactus" => "🌵",
                    "Lemon" => "🍋",
                    "Rocket" => "🚀",
                    _ => key,
                })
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
            if resize && !locked(key) {
                let handles: &[(ResizeHandle, f64, f64)] =
                    if matches!(self.title, "resize" | "resize-slide" | "resize-region") {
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
                        .entry((key, handle as usize))
                        .or_insert_with(|| cx.focus_handle().tab_stop(true))
                        .clone();
                    let press_focus = focus.clone();
                    parts.push(
                        Self::position(rect, scale)
                            .id((key, handle as usize))
                            .when(key == "Frame" && handle == ResizeHandle::Nw, |element| {
                                element.debug_selector(|| "frame-northwest-handle".into())
                            })
                            .role(Role::Button)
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
            && let Some(guides) = movement.draft().and_then(|draft| draft.guides.as_deref())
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
            parts.extend(
                resize
                    .boxes()
                    .keys()
                    .filter(|key| key.as_str() != "Mark 1")
                    .filter_map(|key| resize.r#box(key).map(|rect| (key, rect)))
                    .chain(
                        resize
                            .draft()
                            .and_then(|_| resize.r#box(&self.draw_key))
                            .map(|rect| (&self.draw_key, rect)),
                    )
                    .map(|(key, rect)| {
                        Self::position(rect, scale)
                            .border_2()
                            .border_color(gpui::rgb(0xf5c542))
                            .text_xs()
                            .child(key.clone())
                            .into_any_element()
                    }),
            );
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
        if event.keystroke.modifiers.alt {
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
                .get(&(next, ResizeHandle::r#move as usize))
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
            "move-zoom" => &["Zoom Out", "Zoom In", "Move Circle", "Nudge Circle"],
            "resize-ratio" => &["16:9"],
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
                        self.bypass
                    } else {
                        matches!(action, "Hold" | "Lock" | "16:9") && self.toggle.get()
                    };
                    styles::button(Button::new(), false)
                        .child(if checked {
                            format!("✓ {action}")
                        } else {
                            action.into()
                        })
                        .on_click(cx.listener(move |pad, _: &ButtonActionDetails, _, cx| {
                            pad.command(action);
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        ];
        if let Behavior::Area(area) = &self.behavior {
            if self.title == "area-picker" {
                let bounds = Rc::new(Cell::new(0.));
                let measured = bounds.clone();
                let pressed = bounds.clone();
                let hue = div()
                    .relative()
                    .h(px(24.))
                    .w(px(272.))
                    .id("hue")
                    .aria_label("Hue")
                    .child(
                        canvas(
                            move |rect, _, _| measured.set(f64::from(f32::from(rect.origin.x))),
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children((0..12).map(|index| {
                        div()
                            .absolute()
                            .left(px(index as f32 * 22.667))
                            .w(px(23.))
                            .h_full()
                            .bg(gpui::hsla(index as f32 / 12., 1., 0.5, 1.))
                    }))
                    .child(
                        div()
                            .absolute()
                            .left(px((self.hue / 360. * 270.) as f32))
                            .w(px(3.))
                            .h_full()
                            .bg(gpui::white()),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |pad, event: &gpui::MouseDownEvent, _, cx| {
                            pad.hue_active = true;
                            pad.set_hue(event.position.x, pressed.get());
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(
                        cx.listener(move |pad, event: &gpui::MouseMoveEvent, _, cx| {
                            if pad.hue_active && event.pressed_button == Some(MouseButton::Left) {
                                pad.set_hue(event.position.x, bounds.get());
                                cx.notify();
                            } else {
                                pad.hue_active = false;
                            }
                        }),
                    );
                result.push(hue.into_any_element());
            }
            if matches!(self.title, "area-color" | "area-picker" | "area-effect") {
                result.push(
                    div()
                        .w(px(80.))
                        .h(px(24.))
                        .rounded_md()
                        .bg(self.color(area.value()))
                        .into_any_element(),
                );
            }
            if self.title == "area-focal" {
                let point = area.value();
                result.push(
                    div()
                        .flex()
                        .gap_2()
                        .children([(96., 54.), (54., 54.)].map(|(width, height)| {
                            div()
                                .relative()
                                .overflow_hidden()
                                .w(px(width))
                                .h(px(height))
                                .bg(gpui::rgb(0x769faa))
                                .child(
                                    div()
                                        .absolute()
                                        .left(px((1. - point.x) as f32 * width - 40.))
                                        .bottom(px((point.y - 1.) as f32 * height))
                                        .w(px(100.))
                                        .h(px(38.))
                                        .rounded_full()
                                        .bg(gpui::rgb(0x315954)),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .left(px((1. - point.x) as f32 * width + 15.))
                                        .top(px(point.y as f32 * height - 15.))
                                        .size(px(18.))
                                        .rounded_full()
                                        .bg(gpui::rgb(0xf2d486)),
                                )
                        }))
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
                                    .rounded_md()
                                    .bg(colors.surface_2)
                                    .text_xs()
                                    .child(key),
                                )
                            }),
                    )
                    .into_any_element(),
            );
        }
        result
    }

    fn set_hue(&mut self, x: gpui::Pixels, left: f64) {
        self.hue = ((f64::from(f32::from(x)) - left) / 272.).clamp(0., 1.) * 359.99;
    }

    fn command(&mut self, action: &str) {
        match &mut self.behavior {
            Behavior::Area(area) => match action {
                "Lock" => {
                    self.toggle.set(!self.toggle.get());
                    area.set_disabled(self.toggle.get());
                }
                "Hold" => self.toggle.set(!self.toggle.get()),
                "Bypass" => {
                    self.bypass = !self.bypass;
                    area.set_disabled(self.bypass);
                }
                "Reset" => {
                    area.set(Point { x: 0.60, y: 0.80 });
                }
                color => {
                    let (hue, x, y) = match color {
                        "Coral" => (8., 0.64, 0.96),
                        "Marigold" => (40., 0.86, 0.98),
                        "Fern" => (132., 0.52, 0.62),
                        "Lagoon" => (188., 0.78, 0.72),
                        "Iris" => (252., 0.56, 0.88),
                        _ => return,
                    };
                    self.hue = hue;
                    area.set(Point { x, y });
                }
            },
            Behavior::Move(movement) => match action {
                "Zoom In" => self.scale.set((self.scale.get() + 0.25).min(1.5)),
                "Zoom Out" => self.scale.set((self.scale.get() - 0.25).max(0.5)),
                "Move Circle" => {
                    movement.move_to("Circle", Point { x: 112., y: 64. });
                }
                "Nudge Circle" => {
                    movement.move_by(&["Circle".into()], Point { x: 8., y: 0. });
                }
                _ => {}
            },
            Behavior::Resize(resize) => match action {
                "16:9" => self.toggle.set(!self.toggle.get()),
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
                    resize.resize_by(
                        "Mail",
                        ResizeHandle::Se,
                        Point { x: 20., y: 12. },
                        ResizeLimits::default(),
                    );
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let (rect, value) = self.geometry();
        let bounds = self.bounds.clone();
        let measure = canvas(
            move |measured, _, _| bounds.set(measured.into()),
            |_, (), _, _| {},
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.label())
            .child(
                div()
                    .id("manipulation-pad")
                    .debug_selector(|| "manipulation-pad".into())
                    .track_focus(&self.focus)
                    .aria_label(self.label())
                    .when_some(
                        match &self.behavior {
                            Behavior::Area(area) => Some(area.thumb_attrs()),
                            _ => None,
                        },
                        |element, attrs| element.role(attrs.role).aria_value(attrs.text),
                    )
                    .relative()
                    .overflow_hidden()
                    .w_full()
                    .max_w(px(if self.title == "resize-windows" {
                        360.
                    } else {
                        272.
                    }))
                    .h(px(self.height()))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_2)
                    .focus_visible(move |style| style.border_color(colors.ink))
                    .child(measure.absolute().inset_0())
                    .children(self.parts(cx, rect))
                    .children(self.lasso.map(|(a, b)| {
                        let bounds = self.bounds.get();
                        div()
                            .absolute()
                            .border_1()
                            .border_color(colors.ink)
                            .left(px((a.x.min(b.x) - bounds.left) as f32))
                            .top(px((a.y.min(b.y) - bounds.top) as f32))
                            .w(px((a.x - b.x).abs() as f32))
                            .h(px((a.y - b.y).abs() as f32))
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
                "area" => format!("Warmth and energy: {value}"),
                "area-picker" | "area-color" => format!("Saturation and brightness: {value}"),
                "area-effect" => format!("Cutoff and resonance: {value}"),
                "area-focal" => format!("Focal point: {value}"),
                _ => format!("{}: {value}", self.active),
            }))
            .children(self.controls(cx))
    }
}

pub(super) fn pad(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    mode: Mode,
) -> impl IntoElement {
    window.use_keyed_state("behavior-pad", cx, |_, cx| {
        let selection = Rc::new(RefCell::new(Vec::new()));
        let zoom = Rc::new(Cell::new(match mode {
            Mode::Move { scale, .. } => scale,
            _ if title == "resize-windows" => 0.75,
            _ => 1.,
        }));
        let toggle = Rc::new(Cell::new(title == "resize-ratio"));
        let behavior = match mode {
            Mode::Area { step } => Behavior::Area(create_area(AreaOptions {
                value: match title {
                    "area" => Point { x: 0.30, y: 0.70 },
                    "area-color" => Point { x: 0.60, y: 0.80 },
                    "area-effect" => Point { x: 0.70, y: 0.20 },
                    "area-picker" => Point { x: 0.64, y: 0.96 },
                    _ => Point { x: 0.5, y: 0.5 },
                },
                x: Some(Box::new(move || AreaAxis {
                    step,
                    ..Default::default()
                })),
                y: Some(Box::new(move || AreaAxis {
                    step,
                    ..Default::default()
                })),
                on_commit: Some(Box::new(|value, _| {
                    log(format!("Committed {:.2}, {:.2}", value.x, value.y))
                })),
                ..Default::default()
            })),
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
                            move || scale.get()
                        })),
                        set: Some(Box::new({
                            let stored = stored.clone();
                            move |positions, _| {
                                *stored.borrow_mut() = positions;
                                true
                            }
                        })),
                        bounds: Some(Box::new(move |key| {
                            let &(_, _, _, width, height) =
                                items(title).iter().find(|item| item.0 == key)?;
                            let stage_height = if matches!(
                                title,
                                "move-board" | "move-seating" | "move-desktop"
                            ) {
                                248.
                            } else {
                                176.
                            };
                            Some(MoveBounds {
                                min: Point { x: 0., y: 0. },
                                max: Point {
                                    x: 272. - width,
                                    y: stage_height - height,
                                },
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
                step: Some(Rc::new(move || step)),
                min: Some(Rc::new(|_| Some(Point { x: 16., y: 16. }))),
                disabled: Some(Rc::new(locked)),
                scale: Some(Rc::new({
                    let zoom = zoom.clone();
                    move || zoom.get()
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
            active: if matches!(mode, Mode::Area { .. }) {
                ITEM
            } else {
                items(title)[0].0
            },
            handle: ResizeHandle::Se,
            selection,
            scale: zoom,
            toggle,
            lasso: None,
            drawing: 1,
            draw_key: String::new(),
            hue: if title == "area-picker" { 8. } else { 210. },
            hue_active: false,
            effect_pressed: false,
            bypass: false,
            focus: cx.focus_handle().tab_stop(true),
            item_focus: RefCell::new(Default::default()),
            bounds: Rc::new(Cell::new(Rect {
                left: 0.,
                top: 0.,
                right: 280.,
                bottom: 146.,
            })),
        }
    })
}

#[cfg(test)]
mod tests {
    use gpui::{MouseButton, TestAppContext, point, px};

    #[gpui::test]
    fn pads_publish_native_pointer_changes_at_release(cx: &mut TestAppContext) {
        for (id, prefix) in [
            ("area", "Committed"),
            ("move", "Placed"),
            ("resize", "Resized"),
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
