//! Layout and interaction state for a native UI adapter.

use std::ops::Range;

mod canvas_manipulation;
use crate::manipulation::Pointer;
use canvas_manipulation::CanvasManipulation;

/// A point or displacement on two axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate.
    pub y: f64,
}

impl Point {
    fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Canvas translation in surface-local pixels and a bounded zoom scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    offset: Point,
    zoom: f64,
    min_zoom: f64,
    max_zoom: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self::new(Point::default(), 1.0, 0.1, 4.0).unwrap()
    }
}

impl Viewport {
    /// Creates a viewport, clamping the initial zoom. Bounds must be finite,
    /// positive and ordered. Offset and initial zoom must be finite.
    #[must_use]
    pub fn new(offset: Point, zoom: f64, min_zoom: f64, max_zoom: f64) -> Option<Self> {
        if !offset.finite()
            || !zoom.is_finite()
            || !min_zoom.is_finite()
            || !max_zoom.is_finite()
            || min_zoom <= 0.0
            || min_zoom > max_zoom
        {
            return None;
        }
        Some(Self {
            offset,
            zoom: zoom.clamp(min_zoom, max_zoom),
            min_zoom,
            max_zoom,
        })
    }

    /// The position of the canvas origin in surface-local pixels.
    #[must_use]
    pub fn offset(&self) -> Point {
        self.offset
    }

    /// The current scale in pixels per canvas unit.
    #[must_use]
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Maps a surface-local pixel point to canvas units.
    #[must_use]
    pub fn to_canvas(&self, point: Point) -> Point {
        Point {
            x: (point.x - self.offset.x) / self.zoom,
            y: (point.y - self.offset.y) / self.zoom,
        }
    }

    /// Maps a canvas point to surface-local pixels.
    #[must_use]
    pub fn to_screen(&self, point: Point) -> Point {
        Point {
            x: point.x.mul_add(self.zoom, self.offset.x),
            y: point.y.mul_add(self.zoom, self.offset.y),
        }
    }

    /// Pans by a pixel displacement and returns whether the viewport changed.
    pub fn pan_by(&mut self, delta: Point) -> bool {
        let next = Point {
            x: self.offset.x + delta.x,
            y: self.offset.y + delta.y,
        };
        if !next.finite() || next == self.offset {
            return false;
        }
        self.offset = next;
        true
    }

    /// Scales by a finite positive factor around a surface-local pixel anchor.
    pub fn zoom_by(&mut self, factor: f64, anchor: Point) -> bool {
        if !factor.is_finite() || factor <= 0.0 {
            return false;
        }
        self.zoom_to((self.zoom * factor).min(self.max_zoom), anchor)
    }

    /// Sets the bounded scale while keeping the canvas point under the
    /// surface-local pixel anchor fixed. Returns whether the viewport changed.
    pub fn zoom_to(&mut self, zoom: f64, anchor: Point) -> bool {
        if !zoom.is_finite() || !anchor.finite() {
            return false;
        }
        let zoom = zoom.clamp(self.min_zoom, self.max_zoom);
        if zoom == self.zoom {
            return false;
        }
        let canvas = self.to_canvas(anchor);
        let next = Point {
            x: canvas.x.mul_add(-zoom, anchor.x),
            y: canvas.y.mul_add(-zoom, anchor.y),
        };
        if !next.finite() {
            return false;
        }
        self.offset = next;
        self.zoom = zoom;
        true
    }
}

/// Insets in screen pixels for canvas fit and reveal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportPadding {
    /// Top inset.
    pub top: f64,
    /// Right inset.
    pub right: f64,
    /// Bottom inset.
    pub bottom: f64,
    /// Left inset.
    pub left: f64,
}

impl ViewportPadding {
    /// Uses the same inset on every side.
    #[must_use]
    pub fn uniform(inset: f64) -> Self {
        Self {
            top: inset,
            right: inset,
            bottom: inset,
            left: inset,
        }
    }
}

/// Identifies how a canvas viewport was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportReason {
    /// Wheel or trackpad scroll.
    Wheel,
    /// One-pointer pan.
    Drag,
    /// Multiple-pointer pinch.
    Pinch,
    /// Keyboard zoom.
    ZoomKey,
    /// A focused canvas item was revealed.
    Focus,
    /// A matching canvas item was revealed.
    Find,
    /// A command from the application.
    Imperative,
}

/// A viewport update for listeners, including a default keyboard zoom announcement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportChange {
    /// New viewport transform.
    pub viewport: Viewport,
    /// Source of the change.
    pub reason: ViewportReason,
}

impl ViewportChange {
    /// Default English announcement for keyboard zoom.
    #[must_use]
    pub fn message(self) -> Option<String> {
        (self.reason == ViewportReason::ZoomKey)
            .then(|| format!("Zoom {}%", (self.viewport.zoom() * 100.).round()))
    }
}

#[derive(Clone, Copy, Debug)]
struct ViewportGesture {
    center: Point,
    distance: f64,
    viewport: Viewport,
}

/// A viewport with its window-relative surface and active pan or pinch input.
#[derive(Clone, Debug)]
pub struct CanvasViewport {
    viewport: Viewport,
    surface: ResizeBox,
    pointers: std::collections::BTreeMap<u64, Point>,
    gesture: Option<ViewportGesture>,
    panning: bool,
    space_held: bool,
}

/// Creates canvas controls for a viewport and its window-relative surface.
#[must_use]
pub fn create_viewport(viewport: Viewport, surface: ResizeBox) -> Option<CanvasViewport> {
    surface.valid().then(|| CanvasViewport {
        viewport,
        surface,
        pointers: Default::default(),
        gesture: None,
        panning: false,
        space_held: false,
    })
}

impl CanvasViewport {
    /// The current surface-local transform.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// Updates the surface after layout.
    pub fn set_surface(&mut self, surface: ResizeBox) -> bool {
        if !surface.valid() || surface == self.surface {
            return false;
        }
        self.surface = surface;
        self.rebase();
        true
    }

    /// Converts a window point to canvas units.
    #[must_use]
    pub fn to_canvas(&self, screen: Point) -> Point {
        self.viewport.to_canvas(self.local(screen))
    }

    /// Converts a canvas point to window-relative pixels.
    #[must_use]
    pub fn to_screen(&self, point: Point) -> Point {
        let local = self.viewport.to_screen(point);
        Point {
            x: local.x + self.surface.x,
            y: local.y + self.surface.y,
        }
    }

    /// Converts a window-relative rectangle to a canvas rectangle.
    #[must_use]
    pub fn rect_of(&self, screen: ResizeBox) -> ResizeBox {
        ResizeBox::between(
            self.to_canvas(screen.origin()),
            self.to_canvas(screen.end()),
        )
    }

    /// The part of the canvas currently visible.
    #[must_use]
    pub fn visible(&self) -> ResizeBox {
        self.rect_of(self.surface)
    }

    /// Replaces the transform while keeping the configured zoom limits.
    pub fn set_viewport(
        &mut self,
        offset: Point,
        zoom: f64,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let next = Viewport::new(offset, zoom, self.viewport.min_zoom, self.viewport.max_zoom)?;
        if self.viewport == next {
            return None;
        }
        self.viewport = next;
        Some(ViewportChange {
            viewport: next,
            reason,
        })
    }

    /// Pans by screen pixels.
    pub fn pan_by(&mut self, delta: Point, reason: ViewportReason) -> Option<ViewportChange> {
        self.viewport.pan_by(delta).then_some(ViewportChange {
            viewport: self.viewport,
            reason,
        })
    }

    /// Sets zoom around a window point, defaulting to the surface center.
    pub fn zoom_to(
        &mut self,
        zoom: f64,
        anchor: Option<Point>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let local = self.anchor(anchor);
        self.viewport
            .zoom_to(zoom, local)
            .then_some(ViewportChange {
                viewport: self.viewport,
                reason,
            })
    }

    /// Multiplies zoom around a window point, defaulting to the surface center.
    pub fn zoom_by(
        &mut self,
        factor: f64,
        anchor: Option<Point>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let local = self.anchor(anchor);
        self.viewport
            .zoom_by(factor, local)
            .then_some(ViewportChange {
                viewport: self.viewport,
                reason,
            })
    }

    /// Centers a canvas rectangle in the available room. Defaults to 32 pixels of padding and at most 100% zoom.
    pub fn fit(
        &mut self,
        rect: ResizeBox,
        padding: Option<ViewportPadding>,
        max_zoom: Option<f64>,
    ) -> Option<ViewportChange> {
        if !rect.valid() {
            return None;
        }
        let padding = padding.unwrap_or_else(|| ViewportPadding::uniform(32.));
        let room_x = self.surface.width - padding.left - padding.right;
        let room_y = self.surface.height - padding.top - padding.bottom;
        let width = rect.width.max(1.);
        let height = rect.height.max(1.);
        let zoom = (room_x / width)
            .min(room_y / height)
            .min(max_zoom.unwrap_or(1.))
            .clamp(self.viewport.min_zoom, self.viewport.max_zoom);
        self.set_viewport(
            Point {
                x: padding.left + room_x / 2. - (rect.x + width / 2.) * zoom,
                y: padding.top + room_y / 2. - (rect.y + height / 2.) * zoom,
            },
            zoom,
            ViewportReason::Imperative,
        )
    }

    /// Pans as little as possible to reveal a rectangle, centering oversized axes.
    pub fn reveal(
        &mut self,
        rect: ResizeBox,
        padding: Option<ViewportPadding>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        if !rect.valid() {
            return None;
        }
        let pad = padding.unwrap_or_else(|| ViewportPadding::uniform(24.));
        let left = self.viewport.to_screen(rect.origin());
        let right = self.viewport.to_screen(rect.end());
        let shift = |low: f64, high: f64, start: f64, end: f64| {
            if high - low > end - start {
                (start + end - low - high) / 2.
            } else if low < start {
                start - low
            } else if high > end {
                end - high
            } else {
                0.
            }
        };
        self.pan_by(
            Point {
                x: shift(left.x, right.x, pad.left, self.surface.width - pad.right),
                y: shift(left.y, right.y, pad.top, self.surface.height - pad.bottom),
            },
            reason,
        )
    }

    /// Handles normalized wheel deltas. Control or Command zooms at the pointer.
    pub fn wheel(&mut self, delta: Point, screen: Point, zoom: bool) -> Option<ViewportChange> {
        if !delta.finite() {
            return None;
        }
        if zoom {
            self.zoom_by(
                (-delta.y.clamp(-50., 50.) * 0.01).exp(),
                Some(screen),
                ViewportReason::Wheel,
            )
        } else {
            self.pan_by(
                Point {
                    x: -delta.x,
                    y: -delta.y,
                },
                ViewportReason::Wheel,
            )
        }
    }

    /// Handles unmodified zoom keys, returning whether the key was consumed.
    pub fn zoom_key(
        &mut self,
        name: &str,
        anchor: Option<Point>,
    ) -> (bool, Option<ViewportChange>) {
        let reason = ViewportReason::ZoomKey;
        let change = match name {
            "+" | "=" => self.zoom_by(1.25, anchor, reason),
            "-" | "_" => self.zoom_by(0.8, anchor, reason),
            "0" => self.zoom_to(1., anchor, reason),
            _ => return (false, None),
        };
        (true, change)
    }

    /// Arms primary-button panning while Space is held. Callers should let focused controls consume Space first.
    pub fn set_space_held(&mut self, held: bool) {
        self.space_held = held;
    }

    /// Whether a pan is active or armed.
    #[must_use]
    pub fn is_panning(&self) -> bool {
        self.panning || self.space_held
    }

    /// Starts a pointer gesture. Pass either a surface press or a middle-button press as allowed.
    pub fn pointer_down(&mut self, id: u64, screen: Point, allowed: bool) -> bool {
        if !(screen.finite() && (allowed || self.space_held)) || self.pointers.contains_key(&id) {
            return false;
        }
        self.pointers.insert(id, screen);
        self.rebase();
        true
    }

    /// Updates a pressed pointer, preserving the canvas point under a pinch center.
    pub fn pointer_move(&mut self, id: u64, screen: Point) -> Option<ViewportChange> {
        if !screen.finite() {
            return None;
        }
        *self.pointers.get_mut(&id)? = screen;
        let gesture = self.gesture?;
        let (center, distance) = self.pointer_geometry()?;
        let dx = center.x - gesture.center.x;
        let dy = center.y - gesture.center.y;
        self.panning |= self.pointers.len() > 1 || dx.abs().max(dy.abs()) >= 3.;
        if self.pointers.len() > 1 && gesture.distance > 0. {
            let zoom = (gesture.viewport.zoom * (distance / gesture.distance))
                .clamp(self.viewport.min_zoom, self.viewport.max_zoom);
            let canvas = gesture.viewport.to_canvas(self.local(gesture.center));
            let center = self.local(center);
            self.set_viewport(
                Point {
                    x: center.x - canvas.x * zoom,
                    y: center.y - canvas.y * zoom,
                },
                zoom,
                ViewportReason::Pinch,
            )
        } else if self.panning {
            let origin = gesture.viewport.offset;
            self.set_viewport(
                Point {
                    x: origin.x + dx,
                    y: origin.y + dy,
                },
                gesture.viewport.zoom,
                ViewportReason::Drag,
            )
        } else {
            None
        }
    }

    /// Releases a pointer. True means the gesture crossed the threshold and should consume the click.
    pub fn pointer_up(&mut self, id: u64) -> bool {
        if self.pointers.remove(&id).is_none() {
            return false;
        }
        let panned = self.panning;
        if self.pointers.is_empty() {
            self.panning = false;
        }
        self.rebase();
        panned
    }

    /// Clears gesture and Space state after cancellation or focus loss.
    pub fn cancel(&mut self) {
        self.pointers.clear();
        self.gesture = None;
        self.panning = false;
        self.space_held = false;
    }

    fn local(&self, screen: Point) -> Point {
        Point {
            x: screen.x - self.surface.x,
            y: screen.y - self.surface.y,
        }
    }

    fn anchor(&self, screen: Option<Point>) -> Point {
        screen.map_or(
            Point {
                x: self.surface.width / 2.,
                y: self.surface.height / 2.,
            },
            |screen| self.local(screen),
        )
    }

    fn pointer_geometry(&self) -> Option<(Point, f64)> {
        let mut points = self.pointers.values();
        let first = points.next()?;
        let distance = points
            .next()
            .map_or(0., |p| (p.x - first.x).hypot(p.y - first.y));
        let count = self.pointers.len() as f64;
        let center = self
            .pointers
            .values()
            .fold(Point::default(), |sum, p| Point {
                x: sum.x + p.x / count,
                y: sum.y + p.y / count,
            });
        Some((center, distance))
    }

    fn rebase(&mut self) {
        self.gesture = self
            .pointer_geometry()
            .map(|(center, distance)| ViewportGesture {
                center,
                distance,
                viewport: self.viewport,
            });
    }
}

/// Logical keyboard commands for a split handle, after mapping its axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeKey {
    /// Shrink the leading pane one step.
    Decrease,
    /// Grow the leading pane one step.
    Increase,
    /// Shrink the leading pane one large step.
    PageDown,
    /// Grow the leading pane one large step.
    PageUp,
    /// Set the leading pane to its minimum.
    Home,
    /// Set the leading pane to its maximum.
    End,
}

/// A two-pane split measured along a single axis.
#[derive(Clone, Debug)]
pub struct Resize {
    total: f64,
    min: f64,
    max: f64,
    leading: f64,
    draft: Option<f64>,
}

impl Resize {
    /// Creates a split over usable space, excluding the handle. Returns
    /// `None` for non-finite inputs, negative dimensions, or incompatible minima.
    /// The initial leading size is clamped to the feasible range.
    #[must_use]
    pub fn new(total: f64, leading: f64, min_leading: f64, min_trailing: f64) -> Option<Self> {
        let max = total - min_trailing;
        if ![total, leading, min_leading, min_trailing]
            .iter()
            .all(|value| value.is_finite())
            || min_leading < 0.0
            || min_trailing < 0.0
            || max < min_leading
        {
            return None;
        }
        Some(Self {
            total,
            min: min_leading,
            max,
            leading: leading.clamp(min_leading, max),
            draft: None,
        })
    }

    /// The sizes to render, including the pointer preview while dragging.
    #[must_use]
    pub fn sizes(&self) -> (f64, f64) {
        let leading = self.draft.unwrap_or(self.leading);
        (leading, self.total - leading)
    }

    /// Applies a keyboard command immediately when no pointer drag is active.
    /// Steps are nonnegative pixel distances. Returns whether the committed split changed.
    pub fn key(&mut self, key: ResizeKey, step: f64, large_step: f64) -> bool {
        if self.draft.is_some() {
            return false;
        }
        let delta = match key {
            ResizeKey::Decrease if step >= 0.0 => -step,
            ResizeKey::Increase if step >= 0.0 => step,
            ResizeKey::PageDown if large_step >= 0.0 => -large_step,
            ResizeKey::PageUp if large_step >= 0.0 => large_step,
            ResizeKey::Home => return self.set_leading(self.min),
            ResizeKey::End => return self.set_leading(self.max),
            _ => return false,
        };
        delta.is_finite() && self.set_leading(self.leading + delta)
    }

    /// Starts a pointer preview from the committed split.
    pub fn begin_pointer(&mut self) -> bool {
        if self.draft.is_some() {
            return false;
        }
        self.draft = Some(self.leading);
        true
    }

    /// Updates the preview using the signed pixel displacement from the press.
    /// Positive displacement grows the leading pane.
    pub fn pointer_delta(&mut self, delta: f64) -> bool {
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        if !delta.is_finite() {
            return false;
        }
        let next = (self.leading + delta).clamp(self.min, self.max);
        let changed = *draft != next;
        *draft = next;
        changed
    }

    /// Commits the preview and reports whether the split changed.
    pub fn commit(&mut self) -> bool {
        self.draft
            .take()
            .is_some_and(|value| self.set_leading(value))
    }

    /// Discards the preview and reports whether a drag was active.
    pub fn cancel(&mut self) -> bool {
        self.draft.take().is_some()
    }

    fn set_leading(&mut self, value: f64) -> bool {
        let next = value.clamp(self.min, self.max);
        let changed = next != self.leading;
        self.leading = next;
        changed
    }
}

/// An axis-aligned rectangle, in the coordinate space of its caller.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ResizeBox {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Horizontal extent.
    pub width: f64,
    /// Vertical extent.
    pub height: f64,
}

impl ResizeBox {
    fn valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width >= 0.0
            && self.height >= 0.0
            && (self.x + self.width).is_finite()
            && (self.y + self.height).is_finite()
    }

    fn origin(self) -> Point {
        Point {
            x: self.x,
            y: self.y,
        }
    }

    fn end(self) -> Point {
        Point {
            x: self.x + self.width,
            y: self.y + self.height,
        }
    }

    fn between(origin: Point, end: Point) -> Self {
        Self {
            x: origin.x,
            y: origin.y,
            width: end.x - origin.x,
            height: end.y - origin.y,
        }
    }
}

/// An edge, corner, or body that can be manipulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResizeHandle {
    /// Top edge.
    North,
    /// Right edge.
    East,
    /// Bottom edge.
    South,
    /// Left edge.
    West,
    /// Top right corner.
    NorthEast,
    /// Top left corner.
    NorthWest,
    /// Bottom right corner.
    SouthEast,
    /// Bottom left corner.
    SouthWest,
    /// Entire box.
    Move,
}

impl ResizeHandle {
    fn axes(self) -> (f64, f64) {
        use ResizeHandle::*;
        match self {
            North => (0., -1.),
            East => (1., 0.),
            South => (0., 1.),
            West => (-1., 0.),
            NorthEast => (1., -1.),
            NorthWest => (-1., -1.),
            SouthEast => (1., 1.),
            SouthWest => (-1., 1.),
            Move => (0., 0.),
        }
    }
}

/// Size limits, containing rectangle and a fixed width-to-height ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeLimits {
    /// Minimum width and height.
    pub min: Point,
    /// Maximum width and height. Infinity leaves an axis unbounded.
    pub max: Point,
    /// Optional containing rectangle.
    pub bounds: Option<ResizeBox>,
    /// Optional positive width-to-height ratio.
    pub aspect: Option<f64>,
}

impl Default for ResizeLimits {
    fn default() -> Self {
        Self {
            min: Point { x: 1., y: 1. },
            max: Point {
                x: f64::INFINITY,
                y: f64::INFINITY,
            },
            bounds: None,
            aspect: None,
        }
    }
}

/// Computes the box resulting from moving a handle by a displacement.
pub fn resize_box(
    from: ResizeBox,
    handle: ResizeHandle,
    delta: Point,
    limits: ResizeLimits,
) -> Option<ResizeBox> {
    if !from.valid()
        || !limits.min.finite()
        || limits.min.x < 0.
        || limits.min.y < 0.
        || !(limits.max.x >= limits.min.x && limits.max.y >= limits.min.y)
        || limits.bounds.is_some_and(|bounds| !bounds.valid())
        || limits
            .aspect
            .is_some_and(|ratio| !ratio.is_finite() || ratio <= 0.)
        || delta.x.is_nan()
        || delta.y.is_nan()
    {
        return None;
    }
    let lo = limits.bounds.map_or(
        Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        },
        ResizeBox::origin,
    );
    let hi = limits.bounds.map_or(
        Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        },
        ResizeBox::end,
    );
    let (sx, sy) = handle.axes();
    let mut result = from;
    if handle == ResizeHandle::Move {
        result.x = (from.x + delta.x).clamp(lo.x, (hi.x - from.width).max(lo.x));
        result.y = (from.y + delta.y).clamp(lo.y, (hi.y - from.height).max(lo.y));
        return result.valid().then_some(result);
    }

    // Each moving edge measures from the opposite anchor; a coupled axis grows around its center.
    let axis = |origin: f64, size: f64, side: f64, low: f64, high: f64, max: f64| {
        let anchor = origin + size * (1. - side) / 2.;
        let room = if side < 0. {
            anchor - low
        } else if side > 0. {
            high - anchor
        } else {
            2. * (anchor - low).min(high - anchor)
        };
        (anchor, room.min(max))
    };
    let (anchor_x, room_x) = axis(from.x, from.width, sx, lo.x, hi.x, limits.max.x);
    let (anchor_y, room_y) = axis(from.y, from.height, sy, lo.y, hi.y, limits.max.y);
    let width = if sx == 0. {
        from.width
    } else {
        from.width + delta.x * sx
    };
    let height = if sy == 0. {
        from.height
    } else {
        from.height + delta.y * sy
    };
    (result.width, result.height) = if let Some(ratio) = limits.aspect {
        let width_leads = sx != 0.
            && (sy == 0.
                || if from.width > 0. && from.height > 0. {
                    (width / from.width - 1.).abs() >= (height / from.height - 1.).abs()
                } else {
                    width >= height * ratio
                });
        let width = if width_leads { width } else { height * ratio };
        let low = limits.min.x.max(limits.min.y * ratio);
        let high = room_x.min(room_y * ratio);
        let width = width.max(low).min(high);
        (width, width / ratio)
    } else {
        (
            width.clamp(limits.min.x, room_x.max(limits.min.x)),
            height.clamp(limits.min.y, room_y.max(limits.min.y)),
        )
    };
    result.x = anchor_x - result.width * (1. - sx) / 2.;
    result.y = anchor_y - result.height * (1. - sy) / 2.;
    result.valid().then_some(result)
}

/// A line shown while a box snaps to another feature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapGuide {
    /// Start of the line.
    pub start: Point,
    /// End of the line.
    pub end: Point,
}

/// The visible result of an active pointer gesture.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeDraft {
    /// Box identifier.
    pub key: String,
    /// Handle currently moving.
    pub handle: ResizeHandle,
    /// Previewed box.
    pub rect: ResizeBox,
    /// Snap lines supplied by the caller.
    pub guides: Vec<SnapGuide>,
}

/// Why a box change was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeReason {
    /// Pointer drop.
    Drag,
    /// Keyboard adjustment.
    Key,
    /// A direct command.
    Imperative,
}

/// A completed resize, suitable for updating external state and announcing the change.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeChange {
    /// Box identifier.
    pub key: String,
    /// Handle that was used.
    pub handle: ResizeHandle,
    /// Committed rectangle.
    pub rect: ResizeBox,
    /// Source of the change.
    pub reason: ResizeReason,
}

impl ResizeChange {
    /// Default English announcement using the accessible name of the box.
    #[must_use]
    pub fn message(&self, label: &str) -> String {
        let ResizeBox {
            x,
            y,
            width,
            height,
        } = self.rect;
        if self.handle == ResizeHandle::Move {
            format!("{label} moved to {x}, {y}.")
        } else {
            format!("{label} resized to {width} by {height}.")
        }
    }
}

#[derive(Clone, Debug)]
struct ResizePress {
    key: String,
    handle: Option<ResizeHandle>,
    from: ResizeBox,
    screen: Point,
}

/// Pointer and keyboard resizing of named rectangles, with a separate preview.
#[derive(Clone, Debug, Default)]
pub struct BoxResize {
    boxes: std::collections::BTreeMap<String, ResizeBox>,
    press: Option<ResizePress>,
    draft: Option<ResizeDraft>,
    limits: ResizeLimits,
}

/// Creates arbitrary-box resize state. Invalid starting boxes are omitted.
pub fn create_resize(boxes: impl IntoIterator<Item = (String, ResizeBox)>) -> BoxResize {
    BoxResize {
        boxes: boxes.into_iter().filter(|(_, rect)| rect.valid()).collect(),
        ..BoxResize::default()
    }
}

impl BoxResize {
    /// The committed boxes.
    #[must_use]
    pub fn boxes(&self) -> &std::collections::BTreeMap<String, ResizeBox> {
        &self.boxes
    }

    /// A box as shown, including any gesture preview.
    #[must_use]
    pub fn displayed(&self, key: &str) -> Option<ResizeBox> {
        match &self.draft {
            Some(draft) if draft.key == key => Some(draft.rect),
            _ => self.boxes.get(key).copied(),
        }
    }

    /// The pending preview, including snap guides.
    #[must_use]
    pub fn draft(&self) -> Option<&ResizeDraft> {
        self.draft.as_ref()
    }

    /// Presses an existing box's body or handle, in screen pixels.
    pub fn begin(&mut self, key: &str, handle: ResizeHandle, screen: Point) -> bool {
        let Some(&from) = self.boxes.get(key) else {
            return false;
        };
        self.press(key, Some(handle), from, screen)
    }

    /// Starts drawing a box from a canvas point after the pointer crosses the drag threshold.
    pub fn begin_draw(&mut self, key: &str, origin: Point, screen: Point) -> bool {
        self.press(key, None, ResizeBox::between(origin, origin), screen)
    }

    fn press(
        &mut self,
        key: &str,
        handle: Option<ResizeHandle>,
        from: ResizeBox,
        screen: Point,
    ) -> bool {
        if self.press.is_some() || !screen.finite() || !from.valid() {
            return false;
        }
        self.press = Some(ResizePress {
            key: key.into(),
            handle,
            from,
            screen,
        });
        true
    }

    /// Moves the pressed handle. The snap callback receives the constrained preview.
    pub fn pointer_move(
        &mut self,
        screen: Point,
        scale: f64,
        shift: bool,
        limits: ResizeLimits,
        snap: impl FnOnce(&mut ResizeDraft),
    ) -> bool {
        self.pointer_move_with(screen, scale, shift, limits, |_| {}, snap)
    }

    fn pointer_move_with(
        &mut self,
        screen: Point,
        scale: f64,
        shift: bool,
        mut limits: ResizeLimits,
        started: impl FnOnce(ResizeDraft),
        snap: impl FnOnce(&mut ResizeDraft),
    ) -> bool {
        let Some(press) = &self.press else {
            return false;
        };
        let dx = screen.x - press.screen.x;
        let dy = screen.y - press.screen.y;
        if !screen.finite()
            || !scale.is_finite()
            || scale <= 0.
            || (self.draft.is_none() && dx.abs().max(dy.abs()) < 3.)
        {
            return false;
        }
        let handle = press.handle.unwrap_or(match (dx < 0., dy < 0.) {
            (true, true) => ResizeHandle::NorthWest,
            (true, false) => ResizeHandle::SouthWest,
            (false, true) => ResizeHandle::NorthEast,
            (false, false) => ResizeHandle::SouthEast,
        });
        let (x, y) = handle.axes();
        if limits.aspect.is_none() && shift && x != 0. && y != 0. {
            limits.aspect = if press.handle.is_none() {
                Some(1.)
            } else if press.from.width > 0. && press.from.height > 0. {
                Some(press.from.width / press.from.height)
            } else {
                None
            };
        }
        let Some(rect) = resize_box(
            press.from,
            handle,
            Point {
                x: dx / scale,
                y: dy / scale,
            },
            limits,
        ) else {
            return false;
        };
        let mut draft = ResizeDraft {
            key: press.key.clone(),
            handle,
            rect,
            guides: Vec::new(),
        };
        self.limits = limits;
        snap(&mut draft);
        draft.key.clone_from(&press.key);
        draft.handle = handle;
        if !draft.rect.valid() || self.draft.as_ref() == Some(&draft) {
            return false;
        }
        if self.draft.is_none() {
            started(ResizeDraft {
                key: press.key.clone(),
                handle: press.handle.unwrap_or(ResizeHandle::SouthEast),
                rect: press.from,
                guides: Vec::new(),
            });
        }
        self.draft = Some(draft);
        true
    }

    /// Snaps the active edges and reapplies constraints, preserving the opposite anchor.
    pub fn commit(&mut self, grid: f64) -> Option<ResizeChange> {
        self.press = None;
        let ResizeDraft {
            key, handle, rect, ..
        } = self.draft.take()?;
        if !grid.is_finite() || grid <= 0. {
            return None;
        }
        let round = |value: f64| ((value / grid) + 0.5).floor() * grid;
        let (sx, sy) = handle.axes();
        let delta = if handle == ResizeHandle::Move {
            Point {
                x: round(rect.x) - rect.x,
                y: round(rect.y) - rect.y,
            }
        } else {
            Point {
                x: sx * (round(rect.width) - rect.width),
                y: sy * (round(rect.height) - rect.height),
            }
        };
        let constrained = resize_box(rect, handle, delta, self.limits)?;
        self.set(&key, constrained, handle, ResizeReason::Drag)
    }

    /// Rounds all four fields of the final preview, as the SDK does on drop.
    /// This can move a fixed edge or round a dimension below its minimum.
    pub fn commit_on_grid(&mut self, grid: f64) -> Option<ResizeChange> {
        self.press = None;
        let ResizeDraft {
            key, handle, rect, ..
        } = self.draft.take()?;
        if !grid.is_finite() || grid <= 0. {
            return None;
        }
        let round = |value: f64| ((value / grid) + 0.5).floor() * grid;
        let rect = ResizeBox {
            x: round(rect.x),
            y: round(rect.y),
            width: round(rect.width),
            height: round(rect.height),
        };
        self.set(&key, rect, handle, ResizeReason::Drag)
    }

    /// Discards any press and preview.
    pub fn cancel(&mut self) -> bool {
        self.draft = None;
        self.press.take().is_some()
    }

    /// Sets a rectangle directly, including creating a new box.
    pub fn resize_to(&mut self, key: &str, rect: ResizeBox) -> Option<ResizeChange> {
        self.set(key, rect, ResizeHandle::SouthEast, ResizeReason::Imperative)
    }

    /// Moves a handle by the supplied canvas displacement, respecting limits.
    pub fn resize_by(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        delta: Point,
        limits: ResizeLimits,
    ) -> Option<ResizeChange> {
        let rect = resize_box(*self.boxes.get(key)?, handle, delta, limits)?;
        self.set(key, rect, handle, ResizeReason::Imperative)
    }

    /// Applies a GPUI key name. The result distinguishes consumed keys from committed changes.
    pub fn key(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        name: &str,
        shift: bool,
        steps: (f64, f64),
        limits: ResizeLimits,
    ) -> (bool, Option<ResizeChange>) {
        if name == "escape" {
            return (self.cancel(), None);
        }
        let (sx, sy) = handle.axes();
        let step = if shift { steps.1 } else { steps.0 };
        let delta = match name {
            "left" if sy == 0. || sx != 0. => Point { x: -step, y: 0. },
            "right" if sy == 0. || sx != 0. => Point { x: step, y: 0. },
            "up" if sx == 0. || sy != 0. => Point { x: 0., y: -step },
            "down" if sx == 0. || sy != 0. => Point { x: 0., y: step },
            _ if sx.abs() + sy.abs() == 1. => {
                let amount = match name {
                    "home" => f64::NEG_INFINITY,
                    "end" => f64::INFINITY,
                    "pageup" => steps.1,
                    "pagedown" => -steps.1,
                    _ => return (false, None),
                };
                if sx != 0. {
                    Point {
                        x: sx * amount,
                        y: 0.,
                    }
                } else {
                    Point {
                        x: 0.,
                        y: if amount.is_finite() {
                            -amount
                        } else {
                            sy * amount
                        },
                    }
                }
            }
            _ => return (false, None),
        };
        let Some(rect) = self
            .boxes
            .get(key)
            .and_then(|&from| resize_box(from, handle, delta, limits))
        else {
            return (false, None);
        };
        (true, self.set(key, rect, handle, ResizeReason::Key))
    }

    fn set(
        &mut self,
        key: &str,
        rect: ResizeBox,
        handle: ResizeHandle,
        reason: ResizeReason,
    ) -> Option<ResizeChange> {
        if !rect.valid() || self.boxes.get(key) == Some(&rect) {
            return None;
        }
        self.boxes.insert(key.into(), rect);
        Some(ResizeChange {
            key: key.into(),
            handle,
            rect,
            reason,
        })
    }
}

const BOX_EDGE_HANDLES: [ResizeHandle; 8] = [
    ResizeHandle::North,
    ResizeHandle::East,
    ResizeHandle::South,
    ResizeHandle::West,
    ResizeHandle::NorthEast,
    ResizeHandle::NorthWest,
    ResizeHandle::SouthEast,
    ResizeHandle::SouthWest,
];
const BOX_HANDLE_SIZE: f64 = 8.;

fn box_handle_offset(handle: ResizeHandle, width: f64, height: f64) -> Point {
    let (x, y) = handle.axes();
    Point {
        x: (x + 1.) * width / 2. - BOX_HANDLE_SIZE / 2.,
        y: (y + 1.) * height / 2. - BOX_HANDLE_SIZE / 2.,
    }
}

/// Native canvas surface combining viewport controls and arbitrary box handles.
#[derive(Debug)]
pub struct CanvasView {
    viewport: CanvasViewport,
    resize: BoxResize,
    focus: gpui::FocusHandle,
    handles: std::collections::BTreeMap<(String, ResizeHandle), gpui::FocusHandle>,
    surface: std::rc::Rc<std::cell::Cell<ResizeBox>>,
    pan_button: Option<gpui::MouseButton>,
    draw_key: Option<String>,
    manipulation: CanvasManipulation,
    options: CanvasResizeOptions,
    message: Option<String>,
    _activation: gpui::Subscription,
}

type BoxContent = Box<dyn Fn(&str, ResizeBox) -> gpui::AnyElement>;
type SnapBox = Box<dyn Fn(&mut ResizeDraft, gpui::Modifiers)>;

/// Configures box presentation and editing on a native canvas.
pub struct CanvasResizeOptions {
    /// Per-box constraints.
    pub limits: Box<dyn Fn(&str) -> ResizeLimits>,
    /// Returns whether the box can be manipulated interactively.
    pub enabled: Box<dyn Fn(&str) -> bool>,
    /// Accessible and visible box name.
    pub label: Box<dyn Fn(&str) -> String>,
    /// Optional custom world content inside each box.
    pub content: Option<BoxContent>,
    /// Optional snapping policy and guides.
    pub snap: Option<SnapBox>,
    /// Grid and arrow step in canvas units.
    pub step: f64,
    /// Shift-arrow and page step in canvas units.
    pub large_step: f64,
}

impl std::fmt::Debug for CanvasResizeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CanvasResizeOptions")
            .field("step", &self.step)
            .field("large_step", &self.large_step)
            .finish_non_exhaustive()
    }
}

impl Default for CanvasResizeOptions {
    fn default() -> Self {
        Self {
            limits: Box::new(|_| ResizeLimits::default()),
            enabled: Box::new(|_| true),
            label: Box::new(str::to_owned),
            content: None,
            snap: None,
            step: 1.,
            large_step: 10.,
        }
    }
}

/// Reports changes to the visible resize preview and guides.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizePreviewChanged(pub Option<ResizeDraft>);

impl gpui::EventEmitter<ResizePreviewChanged> for CanvasView {}
impl gpui::EventEmitter<ResizeChange> for CanvasView {}
impl gpui::EventEmitter<ViewportChange> for CanvasView {}

impl gpui::Focusable for CanvasView {
    fn focus_handle(&self, _: &gpui::App) -> gpui::FocusHandle {
        self.focus.clone()
    }
}

impl CanvasView {
    /// Creates a surface that fills its parent. Box content is positioned in canvas coordinates.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the empty starting surface is valid.
    pub fn new(
        viewport: Viewport,
        resize: BoxResize,
        options: CanvasResizeOptions,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> Self {
        let surface = ResizeBox::default();
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if this.viewport.space_held {
                this.viewport.set_space_held(false);
                cx.notify();
            }
        })
        .detach();
        Self {
            viewport: create_viewport(viewport, surface).expect("empty surface is valid"),
            resize,
            focus,
            handles: Default::default(),
            surface: std::rc::Rc::new(std::cell::Cell::new(surface)),
            pan_button: None,
            draw_key: None,
            manipulation: CanvasManipulation::default(),
            options,
            message: None,
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.cancel(cx);
                }
            }),
        }
    }

    /// Enables drawing a named box on an empty-space primary press. Pass None to pan instead.
    pub fn set_draw_key(&mut self, key: Option<String>) {
        self.draw_key = key;
    }

    /// The committed boxes and any current preview.
    #[must_use]
    pub fn resize(&self) -> &BoxResize {
        &self.resize
    }

    /// Edits the viewport using its latest native surface bounds and emits any returned change.
    pub fn update_viewport(
        &mut self,
        update: impl FnOnce(&mut CanvasViewport) -> Option<ViewportChange>,
        cx: &mut gpui::Context<Self>,
    ) {
        self.viewport.set_surface(self.surface.get());
        let change = update(&mut self.viewport);
        self.viewport_changed(change, cx);
    }

    /// Sets a box directly and publishes the resize change.
    pub fn resize_to(&mut self, key: &str, rect: ResizeBox, cx: &mut gpui::Context<Self>) {
        let change = self.resize.resize_to(key, rect);
        self.resize_changed(change, cx);
    }

    fn viewport_changed(&mut self, change: Option<ViewportChange>, cx: &mut gpui::Context<Self>) {
        if let Some(change) = change {
            if let Some(message) = change.message() {
                self.message = Some(message);
            }
            cx.emit(change);
            cx.notify();
        }
    }

    fn resize_changed(&mut self, change: Option<ResizeChange>, cx: &mut gpui::Context<Self>) {
        if let Some(change) = change {
            self.message = Some(change.message(&(self.options.label)(&change.key)));
            cx.emit(change);
            cx.notify();
        }
    }

    fn cancel(&mut self, cx: &mut gpui::Context<Self>) {
        self.viewport.cancel();
        self.pan_button = None;
        let preview = self.resize.draft().is_some();
        self.resize.cancel();
        self.manipulation.cancel();
        if preview {
            cx.emit(ResizePreviewChanged(None));
        }
        cx.notify();
    }

    fn screen(position: gpui::Point<gpui::Pixels>) -> Point {
        Point {
            x: position.x.into(),
            y: position.y.into(),
        }
    }

    fn press_pan(&mut self, button: gpui::MouseButton, screen: Point) -> bool {
        self.viewport.set_surface(self.surface.get());
        if self.resize.press.is_none()
            && !self.manipulation.pointer_active()
            && self.viewport.pointer_down(0, screen, true)
        {
            self.pan_button = Some(button);
            true
        } else {
            false
        }
    }

    fn step_resize(
        &mut self,
        screen: Point,
        modifiers: gpui::Modifiers,
        cx: &mut gpui::Context<Self>,
    ) {
        let Some(press) = &self.resize.press else {
            return;
        };
        let limits = (self.options.limits)(&press.key);
        let snap = &self.options.snap;
        if self.resize.pointer_move_with(
            screen,
            self.viewport.viewport().zoom(),
            modifiers.shift,
            limits,
            |draft| cx.emit(ResizePreviewChanged(Some(draft))),
            |draft| {
                if let Some(snap) = snap {
                    snap(draft, modifiers);
                }
            },
        ) {
            cx.emit(ResizePreviewChanged(self.resize.draft().cloned()));
            cx.notify();
        }
    }

    fn finish_resize(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        let preview = self.resize.draft().is_some();
        let change = self.resize.commit_on_grid(self.options.step);
        if preview {
            cx.emit(ResizePreviewChanged(None));
            cx.notify();
        }
        self.resize_changed(change, cx);
        preview
    }

    fn handle_element(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        cx: &mut gpui::Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::{
            CursorStyle, InteractiveElement, StatefulInteractiveElement, Styled, accesskit::Role,
            div,
        };
        let focus = self
            .handles
            .entry((key.into(), handle))
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let label = (self.options.label)(key);
        let cursor = match handle {
            ResizeHandle::Move => CursorStyle::OpenHand,
            ResizeHandle::North | ResizeHandle::South => CursorStyle::ResizeUpDown,
            ResizeHandle::East | ResizeHandle::West => CursorStyle::ResizeLeftRight,
            ResizeHandle::NorthWest | ResizeHandle::SouthEast => CursorStyle::ResizeUpLeftDownRight,
            ResizeHandle::NorthEast | ResizeHandle::SouthWest => CursorStyle::ResizeUpRightDownLeft,
        };
        let id: gpui::SharedString = format!("{key}-{handle:?}").into();
        let pointer_key = key.to_owned();
        let keyboard_key = pointer_key.clone();
        div()
            .debug_selector(|| id.to_string())
            .id(id)
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::Group)
            .aria_label(format!("{label} {handle:?}"))
            .aria_description("Use arrow keys to adjust.")
            .cursor(cursor)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    if window.default_prevented() {
                        cx.stop_propagation();
                        return;
                    }
                    if this.viewport.space_held {
                        return;
                    }
                    if this.pan_button.is_none()
                        && !this.manipulation.pointer_active()
                        && (this.options.enabled)(&pointer_key)
                        && this
                            .resize
                            .begin(&pointer_key, handle, Self::screen(event.position))
                    {
                        focus.focus(window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                let stroke = &event.keystroke;
                let modifiers = stroke.modifiers;
                if !(modifiers.control || modifiers.platform || modifiers.alt || modifiers.function)
                    && !this.manipulation.connection_active()
                    && (this.options.enabled)(&keyboard_key)
                    && stroke.key != "escape"
                {
                    let (handled, change) = this.resize.key(
                        &keyboard_key,
                        handle,
                        &stroke.key,
                        modifiers.shift,
                        (this.options.step, this.options.large_step),
                        (this.options.limits)(&keyboard_key),
                    );
                    if handled {
                        this.resize_changed(change, cx);
                        cx.stop_propagation();
                    }
                }
            }))
    }
}

impl gpui::Render for CanvasView {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        let palette = crate::theme::Palette::get(cx);
        use gpui::{
            CursorStyle, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
            accesskit::Role, canvas, div, point, prelude::FluentBuilder, px, rgb,
        };
        let transform = self.viewport.viewport();
        let surface = self.surface.clone();
        let touch = cx.listener(Self::touch_manipulation);
        let movement = cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
            if this.manipulation.touch_start.is_some() {
                return;
            }
            let screen = Self::screen(event.position);
            if this.manipulation.pointer_active() {
                if event.pressed_button == Some(gpui::MouseButton::Left) {
                    this.manipulation.pointer_move(event.into());
                    cx.notify();
                } else {
                    this.cancel(cx);
                }
                cx.stop_propagation();
            } else if let Some(button) = this.pan_button {
                if event.pressed_button == Some(button) {
                    this.update_viewport(|viewport| viewport.pointer_move(0, screen), cx);
                    cx.stop_propagation();
                } else {
                    this.cancel(cx);
                }
            } else if this.resize.press.is_some() {
                if event.pressed_button != Some(gpui::MouseButton::Left) {
                    this.cancel(cx);
                    return;
                }
                this.step_resize(screen, event.modifiers, cx);
                cx.stop_propagation();
            }
        });
        let release = cx.listener(|this, event: &gpui::MouseUpEvent, _, cx| {
            if this.manipulation.touch_start.is_some() {
                return;
            }
            if event.button == gpui::MouseButton::Left && this.manipulation.pointer_active() {
                this.manipulation.pointer_up(event.into());
                cx.notify();
                cx.stop_propagation();
            } else if this.pan_button == Some(event.button) {
                this.pan_button = None;
                if this.viewport.pointer_up(0) {
                    cx.stop_propagation();
                }
                cx.notify();
            } else if event.button == gpui::MouseButton::Left
                && this.resize.press.is_some()
                && this.finish_resize(cx)
            {
                cx.stop_propagation();
            }
        });
        let guides = self
            .resize
            .draft()
            .map(|draft| draft.guides.clone())
            .unwrap_or_default();
        let (draft, connection_preview) = self.manipulation.previews(transform, self.surface.get());
        let lasso_preview = draft.as_ref().map(|draft| draft.rect());
        let input_layer = canvas(
            move |bounds, window, _| {
                surface.set(ResizeBox {
                    x: bounds.origin.x.into(),
                    y: bounds.origin.y.into(),
                    width: bounds.size.width.into(),
                    height: bounds.size.height.into(),
                });
                window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                window.on_mouse_event(move |event: &gpui::TouchDragEvent, phase, window, cx| {
                    let started = event.phase == gpui::TouchPhase::Started;
                    if (started
                        && phase.bubble()
                        && hitbox.is_hovered_at(event.start_position, window))
                        || (!started && phase.capture())
                    {
                        touch(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        movement(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                canvas_manipulation::paint_previews(
                    palette,
                    bounds,
                    window,
                    lasso_preview,
                    connection_preview,
                );
                for guide in guides {
                    let to_pixels = |p| {
                        let p = transform.to_screen(p);
                        bounds.origin + point(px(p.x as f32), px(p.y as f32))
                    };
                    let mut path = gpui::PathBuilder::stroke(px(1.));
                    path.move_to(to_pixels(guide.start));
                    path.line_to(to_pixels(guide.end));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, rgb(palette.accent));
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();

        let mut root = div()
            .id("canvas-viewport")
            .track_focus(&self.focus)
            .tab_stop(true)
            .role(Role::Group)
            .aria_label("Canvas")
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(if self.viewport.is_panning() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::Arrow
            })
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                let delta = Self::screen(event.delta.pixel_delta(px(16.)));
                let delta = Point {
                    x: -delta.x,
                    y: -delta.y,
                };
                this.update_viewport(
                    |viewport| {
                        viewport.wheel(
                            delta,
                            Self::screen(event.position),
                            event.modifiers.control || event.modifiers.platform,
                        )
                    },
                    cx,
                );
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|this, event: &gpui::PinchEvent, _, cx| {
                this.update_viewport(
                    |viewport| {
                        viewport.zoom_by(
                            1. + f64::from(event.delta),
                            Some(Self::screen(event.position)),
                            ViewportReason::Pinch,
                        )
                    },
                    cx,
                );
                cx.stop_propagation();
            }))
            .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                if this.manipulation.touch_start.is_some() {
                    cx.stop_propagation();
                    return;
                }
                if (event.button == gpui::MouseButton::Middle
                    || (event.button == gpui::MouseButton::Left && this.viewport.space_held))
                    && this.press_pan(event.button, Self::screen(event.position))
                {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    let screen = Self::screen(event.position);
                    this.viewport.set_surface(this.surface.get());
                    if this.manipulation.lasso.is_some() && !this.viewport.space_held {
                        if this.pan_button.is_none()
                            && this.resize.press.is_none()
                            && this.begin_lasso(Pointer::from(event))
                        {
                            cx.notify();
                            cx.stop_propagation();
                        }
                    } else if !this.viewport.space_held
                        && !this.manipulation.pointer_active()
                        && let Some(key) = &this.draw_key
                    {
                        if (this.options.enabled)(key)
                            && this
                                .resize
                                .begin_draw(key, this.viewport.to_canvas(screen), screen)
                        {
                            cx.stop_propagation();
                        }
                    } else {
                        this.press_pan(event.button, screen);
                    }
                }),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let modifiers = stroke.modifiers;
                if stroke.key == "escape"
                    && (this.resize.press.is_some()
                        || this.pan_button.is_some()
                        || this.manipulation.pointer_active()
                        || this.manipulation.connection_active())
                {
                    this.cancel(cx);
                    cx.stop_propagation();
                } else if this.manipulation.connection_active() {
                    if this.connection_key(stroke) {
                        cx.notify();
                        if stroke.key != "tab" {
                            cx.stop_propagation();
                        }
                    }
                } else if !(modifiers.alt
                    || modifiers.platform
                    || modifiers.control
                    || modifiers.function)
                {
                    if stroke.key == "space"
                        && !modifiers.shift
                        && (this.focus.is_focused(window)
                            || this
                                .handles
                                .values()
                                .any(|handle| handle.is_focused(window)))
                    {
                        this.viewport.set_space_held(true);
                        cx.notify();
                        cx.stop_propagation();
                    } else {
                        this.viewport.set_surface(this.surface.get());
                        let (handled, change) = this
                            .viewport
                            .zoom_key(stroke.key_char.as_deref().unwrap_or(&stroke.key), None);
                        this.viewport_changed(change, cx);
                        if handled {
                            cx.stop_propagation();
                        }
                    }
                }
            }))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" && this.viewport.space_held {
                    this.viewport.set_space_held(false);
                    cx.notify();
                }
            }));

        let mut keys: Vec<_> = self.resize.boxes().keys().cloned().collect();
        if let Some(draft) = self.resize.draft()
            && !self.resize.boxes().contains_key(&draft.key)
        {
            keys.push(draft.key.clone());
        }
        self.handles.retain(|(key, _), _| keys.contains(key));
        // A controlled draft is an owned snapshot. Read and index it once per frame.
        let draft_keys = draft.map(|draft| {
            draft
                .keys
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
        });
        for key in keys {
            let Some(rect) = self.resize.displayed(&key) else {
                continue;
            };
            let left = transform.to_screen(rect.origin());
            let width = rect.width * transform.zoom();
            let height = rect.height * transform.zoom();
            let enabled = (self.options.enabled)(&key);
            let body = if enabled {
                self.handle_element(&key, ResizeHandle::Move, cx)
            } else {
                div()
                    .id(gpui::SharedString::from(key.clone()))
                    .role(Role::Group)
                    .aria_label((self.options.label)(&key))
            };
            let body = body.size_full().child(match &self.options.content {
                Some(content) => content(&key, rect),
                None => {
                    gpui::IntoElement::into_any_element(div().child((self.options.label)(&key)))
                }
            });
            let selected = draft_keys.as_ref().map_or_else(
                || {
                    self.lasso()
                        .is_some_and(|lasso| lasso.selection().contains(&key))
                },
                |draft| draft.contains(&key),
            );
            let mut item = div()
                .absolute()
                .left(px(left.x as f32))
                .top(px(left.y as f32))
                .w(px(width as f32))
                .h(px(height as f32))
                .border_1()
                .border_color(rgb(if selected {
                    palette.on_highlight
                } else {
                    palette.accent
                }))
                .when(selected, |item| {
                    item.bg(gpui::rgb(palette.accent).opacity(0.14))
                })
                .child(body);
            if enabled {
                for handle in BOX_EDGE_HANDLES {
                    let offset = box_handle_offset(handle, width, height);
                    item = item.child(
                        self.handle_element(&key, handle, cx)
                            .absolute()
                            .left(px(offset.x as f32))
                            .top(px(offset.y as f32))
                            .size(px(BOX_HANDLE_SIZE as f32))
                            .bg(rgb(palette.accent)),
                    );
                }
            }
            root = root.child(item);
        }
        root.children(self.port_elements(transform, cx))
            .child(input_layer)
            .children(self.message.as_ref().map(|message| {
                div()
                    .id(gpui::SharedString::from(message.clone()))
                    .absolute()
                    .size(px(1.))
                    .overflow_hidden()
                    .role(Role::Alert)
                    .aria_label(message.clone())
            }))
    }
}

/// Input that picked up an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderInput {
    /// A keyboard pickup.
    Keyboard,
    /// A pointer pickup after the drag threshold.
    Pointer,
}

/// Navigation commands while a keyboard pickup is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderKey {
    /// Move one position toward the start.
    Previous,
    /// Move one position toward the end.
    Next,
    /// Move to the first position.
    Home,
    /// Move to the last position.
    End,
}

#[derive(Clone, Debug)]
struct Pickup {
    from: usize,
    to: usize,
    input: ReorderInput,
}

/// A single-item reorder session over an owned list.
#[derive(Clone, Debug)]
pub struct Reorder<T> {
    order: Vec<T>,
    pickup: Option<Pickup>,
}

impl<T> Reorder<T> {
    /// Takes ownership of the initial committed order.
    #[must_use]
    pub fn new(order: Vec<T>) -> Self {
        Self {
            order,
            pickup: None,
        }
    }

    /// The committed order.
    #[must_use]
    pub fn order(&self) -> &[T] {
        &self.order
    }

    /// Iterates over the displayed order, including an active draft.
    pub fn shown(&self) -> impl ExactSizeIterator<Item = &T> {
        (0..self.order.len()).map(|index| {
            let source = match &self.pickup {
                Some(pickup) if index == pickup.to => pickup.from,
                Some(pickup) if (pickup.from..pickup.to).contains(&index) => index + 1,
                Some(pickup) if index > pickup.to && index <= pickup.from => index - 1,
                _ => index,
            };
            &self.order[source]
        })
    }

    /// Picks up the item at a committed index if no other pickup is active.
    pub fn begin(&mut self, index: usize, input: ReorderInput) -> bool {
        if self.pickup.is_some() || index >= self.order.len() {
            return false;
        }
        self.pickup = Some(Pickup {
            from: index,
            to: index,
            input,
        });
        true
    }

    /// Moves a keyboard draft without wrapping. Returns whether it moved.
    pub fn key(&mut self, key: ReorderKey) -> bool {
        let Some(pickup) = self
            .pickup
            .as_mut()
            .filter(|p| p.input == ReorderInput::Keyboard)
        else {
            return false;
        };
        let last = self.order.len() - 1;
        let next = match key {
            ReorderKey::Previous => pickup.to.saturating_sub(1),
            ReorderKey::Next => (pickup.to + 1).min(last),
            ReorderKey::Home => 0,
            ReorderKey::End => last,
        };
        let changed = pickup.to != next;
        pickup.to = next;
        changed
    }

    /// Updates a pointer draft with an insertion index among the other items.
    /// The index is clamped to the final position. Returns whether it moved.
    pub fn pointer_target(&mut self, index: usize) -> bool {
        let Some(pickup) = self
            .pickup
            .as_mut()
            .filter(|p| p.input == ReorderInput::Pointer)
        else {
            return false;
        };
        let next = index.min(self.order.len() - 1);
        let changed = pickup.to != next;
        pickup.to = next;
        changed
    }

    /// Updates a pointer draft by counting other item midpoints strictly passed
    /// along its axis. Set `reversed` for layouts flowing toward smaller coordinates.
    /// Supply one finite midpoint for every item except the picked-up item.
    pub fn pointer_position(&mut self, position: f64, midpoints: &[f64], reversed: bool) -> bool {
        if !position.is_finite()
            || midpoints.len() != self.order.len().saturating_sub(1)
            || midpoints.iter().any(|value| !value.is_finite())
        {
            return false;
        }
        let index = midpoints
            .iter()
            .filter(|&&middle| {
                if reversed {
                    position < middle
                } else {
                    position > middle
                }
            })
            .count();
        self.pointer_target(index)
    }

    /// Drops the item, returning its original and final indices if it moved.
    pub fn commit(&mut self) -> Option<(usize, usize)> {
        let pickup = self.pickup.take()?;
        if pickup.from == pickup.to {
            return None;
        }
        let item = self.order.remove(pickup.from);
        self.order.insert(pickup.to, item);
        Some((pickup.from, pickup.to))
    }

    /// Discards the draft and reports whether a pickup was active.
    pub fn cancel(&mut self) -> bool {
        self.pickup.take().is_some()
    }
}

/// Alignment for an explicit scroll to a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollAlign {
    /// Move the minimum distance to reveal the row or fill the viewport with it.
    #[default]
    Auto,
    /// Align the row's starting edge with the viewport's starting edge.
    Start,
    /// Center the row in the viewport.
    Center,
    /// Align the row's ending edge with the viewport's ending edge.
    End,
}

/// A fixed-row virtualizer for a single scroll axis.
#[derive(Clone, Debug)]
pub struct Virtualizer {
    count: usize,
    row_size: f64,
    viewport_size: f64,
    overscan: usize,
    offset: f64,
}

impl Virtualizer {
    /// Creates a virtualizer at offset zero. The row size must be positive,
    /// the viewport size nonnegative, and the content size finite.
    #[must_use]
    pub fn new(count: usize, row_size: f64, viewport_size: f64, overscan: usize) -> Option<Self> {
        if !row_size.is_finite()
            || row_size <= 0.0
            || !viewport_size.is_finite()
            || viewport_size < 0.0
            || !(row_size * count as f64).is_finite()
        {
            return None;
        }
        Some(Self {
            count,
            row_size,
            viewport_size,
            overscan,
            offset: 0.0,
        })
    }

    /// Total scrollable content extent in pixels, including rows outside the window.
    #[must_use]
    pub fn content_size(&self) -> f64 {
        self.count as f64 * self.row_size
    }

    /// Current scroll offset in pixels.
    #[must_use]
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Sets the offset, clamped to the scrollable extent. Returns whether it changed.
    pub fn set_offset(&mut self, offset: f64) -> bool {
        if !offset.is_finite() {
            return false;
        }
        let next = offset.clamp(0.0, (self.content_size() - self.viewport_size).max(0.0));
        let changed = self.offset != next;
        self.offset = next;
        changed
    }

    /// Updates the viewport extent and reclamps the current offset.
    /// Returns whether the supplied extent was valid.
    pub fn set_viewport_size(&mut self, size: f64) -> bool {
        if !size.is_finite() || size < 0.0 {
            return false;
        }
        self.viewport_size = size;
        self.set_offset(self.offset);
        true
    }

    /// The half-open render window, including overscan on each side.
    /// A zero-sized viewport includes its current row, if any.
    #[must_use]
    pub fn window(&self) -> Range<usize> {
        if self.count == 0 {
            return 0..0;
        }
        let first = ((self.offset / self.row_size) as usize).min(self.count - 1);
        let end =
            (((self.offset + self.viewport_size) / self.row_size).ceil() as usize).max(first + 1);
        first.saturating_sub(self.overscan)..end.saturating_add(self.overscan).min(self.count)
    }

    /// The row's position in content pixels, or `None` for an invalid index.
    #[must_use]
    pub fn row_start(&self, index: usize) -> Option<f64> {
        (index < self.count).then_some(index as f64 * self.row_size)
    }

    /// Scrolls to a row and returns whether the offset changed.
    pub fn scroll_to_row(&mut self, index: usize, align: ScrollAlign) -> bool {
        let Some(start) = self.row_start(index) else {
            return false;
        };
        let end_offset = start + self.row_size - self.viewport_size;
        let target = match align {
            ScrollAlign::Start => start,
            ScrollAlign::Center => start + (self.row_size - self.viewport_size) / 2.0,
            ScrollAlign::End => end_offset,
            ScrollAlign::Auto => self
                .offset
                .clamp(start.min(end_offset), start.max(end_offset)),
        };
        self.set_offset(target)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
mod tests {
    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> ResizeBox {
        ResizeBox {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn resize_preserves_anchors_and_centers_the_coupled_axis() {
        let from = rectangle(20., 20., 40., 20.);
        let limits = ResizeLimits {
            aspect: Some(2.),
            bounds: Some(rectangle(0., 0., 100., 60.)),
            ..ResizeLimits::default()
        };
        assert_eq!(
            resize_box(from, ResizeHandle::West, Point { x: -30., y: 0. }, limits),
            Some(rectangle(0., 15., 60., 30.))
        );
        assert_eq!(
            resize_box(
                from,
                ResizeHandle::NorthWest,
                Point { x: -10., y: -10. },
                limits
            ),
            Some(rectangle(0., 10., 60., 30.))
        );
    }

    #[test]
    fn resize_preview_snaps_cancels_and_commits_once() {
        let start = rectangle(20., 20., 40., 20.);
        let mut resize = create_resize([("crop".into(), start)]);
        let press = Point { x: 10., y: 10. };
        assert!(resize.begin("crop", ResizeHandle::Move, press));
        assert!(!resize.pointer_move(
            Point { x: 12., y: 10. },
            2.,
            false,
            ResizeLimits::default(),
            |_| {}
        ));
        assert!(resize.pointer_move(
            Point { x: 20., y: 10. },
            2.,
            false,
            ResizeLimits::default(),
            |draft| {
                assert_eq!(draft.rect.x, 25.);
                draft.rect.x = 28.;
                draft.guides.push(SnapGuide {
                    start: Point::default(),
                    end: press,
                });
            }
        ));
        assert_eq!(resize.boxes()["crop"], start);
        assert_eq!(resize.displayed("crop").unwrap().x, 28.);
        assert_eq!(resize.draft().unwrap().guides.len(), 1);
        assert!(resize.cancel());
        assert_eq!(resize.displayed("crop"), Some(start));
        assert!(resize.begin_draw("new", press, press));
        assert!(resize.pointer_move(
            Point { x: 2., y: 5. },
            1.,
            true,
            ResizeLimits::default(),
            |_| {}
        ));
        let change = resize.commit(1.).unwrap();
        assert_eq!(change.handle, ResizeHandle::NorthWest);
        assert_eq!(change.rect, rectangle(2., 2., 8., 8.));
        assert!(resize.commit(1.).is_none());
    }

    #[test]
    fn resize_edge_keys_follow_the_edge_and_obey_limits() {
        let start = rectangle(20., 20., 40., 20.);
        let mut resize = create_resize([("crop".into(), start)]);
        let limits = ResizeLimits {
            max: Point { x: 50., y: 30. },
            ..ResizeLimits::default()
        };
        assert!(
            !resize
                .key(
                    "crop",
                    ResizeHandle::North,
                    "right",
                    false,
                    (1., 10.),
                    limits
                )
                .0
        );
        let (_, change) = resize.key(
            "crop",
            ResizeHandle::North,
            "pageup",
            false,
            (1., 10.),
            limits,
        );
        assert_eq!(change.unwrap().rect, rectangle(20., 10., 40., 30.));
        let (_, change) = resize.key(
            "crop",
            ResizeHandle::North,
            "home",
            false,
            (1., 10.),
            limits,
        );
        assert_eq!(change.unwrap().rect, rectangle(20., 39., 40., 1.));
        let (_, change) = resize.key("crop", ResizeHandle::West, "end", false, (1., 10.), limits);
        assert_eq!(change.unwrap().message("Crop"), "Crop resized to 50 by 1.");
    }

    #[test]
    fn viewport_fit_reveal_and_pinch_use_surface_coordinates() {
        let surface = rectangle(100., 50., 200., 100.);
        let mut canvas = create_viewport(Viewport::default(), surface).unwrap();
        canvas
            .fit(
                rectangle(20., 30., 400., 200.),
                Some(ViewportPadding::uniform(0.)),
                None,
            )
            .unwrap();
        assert_eq!(canvas.visible(), rectangle(20., 30., 400., 200.));
        let target = rectangle(420., 50., 20., 20.);
        canvas
            .reveal(
                target,
                Some(ViewportPadding::uniform(0.)),
                ViewportReason::Focus,
            )
            .unwrap();
        assert_eq!(canvas.visible(), rectangle(40., 30., 400., 200.));
        let center = Point { x: 200., y: 100. };
        let pinned = canvas.to_canvas(center);
        assert!(canvas.pointer_down(1, Point { x: 180., y: 100. }, true));
        assert!(canvas.pointer_down(2, Point { x: 220., y: 100. }, true));
        let change = canvas.pointer_move(2, Point { x: 260., y: 100. }).unwrap();
        assert_eq!(change.reason, ViewportReason::Pinch);
        assert_eq!(change.viewport.zoom(), 1.);
        assert_eq!(canvas.to_screen(pinned), Point { x: 220., y: 100. });
        assert!(canvas.pointer_up(2));
        assert!(canvas.pointer_up(1));
        assert!(!canvas.is_panning());
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_canvas_handles_resize_keyboard_and_pointer_cancel(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};
        let initial = rectangle(50., 50., 100., 80.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("crop".into(), initial)]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        });
        let start = cx.debug_bounds("crop-East").expect("east handle").center();
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            start + point(px(30.), px(0.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().displayed("crop").unwrap().width),
            130.
        );
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().displayed("crop").unwrap()),
            initial
        );
        cx.simulate_keystrokes("right");
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["crop"].width),
            101.
        );
        cx.simulate_keystrokes("=");
        assert_eq!(
            view.read_with(cx, |view, _| view.viewport.viewport().zoom()),
            1.25
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_resize_emits_start_step_clear_then_commit(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};
        use std::{cell::RefCell, rc::Rc};

        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("box".into(), rectangle(50., 50., 40., 40.))]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let previews = events.clone();
            app.subscribe(&view, move |_, event: &ResizePreviewChanged, _| {
                previews
                    .borrow_mut()
                    .push((false, event.0.as_ref().map(|draft| draft.rect.width)));
            })
            .detach();
            let commits = events.clone();
            app.subscribe(&view, move |_, event: &ResizeChange, _| {
                commits.borrow_mut().push((true, Some(event.rect.width)));
            })
            .detach();
        });
        let start = cx.debug_bounds("box-SouthEast").unwrap().center();
        let end = start + point(px(20.), px(20.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        assert!(events.borrow().is_empty());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        assert_eq!(*events.borrow(), [(false, Some(40.)), (false, Some(60.))]);
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["box"].width),
            40.
        );
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(
            *events.borrow(),
            [
                (false, Some(40.)),
                (false, Some(60.)),
                (false, None),
                (true, Some(60.)),
            ]
        );
        assert_eq!(
            view.read_with(cx, |view, _| view.resize().boxes()["box"].width),
            60.
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_middle_pan_captures_press_on_canvas_item(cx: &mut gpui::TestAppContext) {
        use gpui::{
            InteractiveElement, IntoElement, Modifiers, MouseButton, StatefulInteractiveElement,
            Styled, div, point, px,
        };
        use std::{cell::Cell, rc::Rc};

        let presses = Rc::new(Cell::new(0));
        let count = presses.clone();
        let aux_clicks = Rc::new(Cell::new(0));
        let aux = aux_clicks.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("box".into(), rectangle(30., 30., 100., 100.))]),
                CanvasResizeOptions {
                    content: Some(Box::new(move |_, _| {
                        let count = count.clone();
                        let aux = aux.clone();
                        div()
                            .id("middle-pan-item")
                            .size_full()
                            .on_aux_click(move |_, _, _| aux.set(aux.get() + 1))
                            .on_mouse_down(MouseButton::Middle, move |_, _, _| {
                                count.set(count.get() + 1);
                            })
                            .into_any_element()
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let start = cx.debug_bounds("box-Move").unwrap().center();
        let end = start + point(px(40.), px(0.));
        cx.simulate_mouse_down(start, MouseButton::Middle, Modifiers::default());
        assert_eq!(presses.get(), 0);
        assert!(!view.read_with(cx, |view, _| view.viewport.is_panning()));
        cx.simulate_mouse_move(end, MouseButton::Middle, Modifiers::default());
        assert!(view.read_with(cx, |view, _| view.viewport.is_panning()));
        cx.simulate_mouse_up(end, MouseButton::Middle, Modifiers::default());
        let (offset, panning) = view.read_with(cx, |view, _| {
            (
                view.viewport.viewport().offset(),
                view.viewport.is_panning(),
            )
        });
        assert_eq!(offset, Point { x: 40., y: 0. });
        assert!(!panning);
        assert_eq!(aux_clicks.get(), 0);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_space_pan_takes_primary_press_from_focused_handle(cx: &mut gpui::TestAppContext) {
        use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, point, px};

        let initial = rectangle(30., 30., 100., 100.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("box".into(), initial)]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        });
        let start = cx.debug_bounds("box-Move").unwrap().center();
        let end = start + point(px(30.), px(-10.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
        let space = Keystroke::parse("space").unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        assert!(view.read_with(cx, |view, _| view.viewport.is_panning()));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.simulate_event(KeyUpEvent { keystroke: space });
        let (rect, offset, panning) = view.read_with(cx, |view, _| {
            (
                view.resize().boxes()["box"],
                view.viewport.viewport().offset(),
                view.viewport.is_panning(),
            )
        });
        assert_eq!(rect, initial);
        assert_eq!(offset, Point { x: 30., y: -10. });
        assert!(!panning);
    }

    #[gpui::test]
    fn native_canvas_pan_consumes_drag_release_but_keeps_click(cx: &mut gpui::TestAppContext) {
        use gpui::{
            AppContext, InteractiveElement, Modifiers, MouseButton, ParentElement,
            StatefulInteractiveElement, Styled, div, point, px,
        };
        use std::{cell::Cell, rc::Rc};

        struct Surface {
            view: gpui::Entity<CanvasView>,
            clicks: Rc<Cell<usize>>,
        }

        impl gpui::Render for Surface {
            fn render(
                &mut self,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let clicks = self.clicks.clone();
                div()
                    .id("canvas-test-parent")
                    .size_full()
                    .child(self.view.clone())
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
            }
        }

        let clicks = Rc::new(Cell::new(0));
        let (surface, cx) = cx.add_window_view(|window, cx| Surface {
            view: cx.new(|cx| {
                CanvasView::new(
                    Viewport::default(),
                    create_resize([]),
                    CanvasResizeOptions::default(),
                    window,
                    cx,
                )
            }),
            clicks: clicks.clone(),
        });
        let view = surface.read_with(cx, |surface, _| surface.view.clone());
        let start = point(px(100.), px(100.));
        let end = point(px(140.), px(100.));
        let panning =
            |cx: &gpui::VisualTestContext| view.read_with(cx, |view, _| view.viewport.is_panning());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        assert!(!panning(cx));
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        assert!(panning(cx));
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert!(!panning(cx));
        assert_eq!(clicks.get(), 0);
        cx.simulate_click(start, Modifiers::default());
        assert_eq!(clicks.get(), 1);
    }

    #[gpui::test]
    fn native_canvas_leaves_space_to_focused_button(cx: &mut gpui::TestAppContext) {
        use crate::button::{AgentButton, Pressed};
        use gpui::{AppContext, Focusable, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke};
        use std::{cell::Cell, rc::Rc};

        let button = cx.new(|cx| AgentButton::new("Activate", cx));
        let presses = Rc::new(Cell::new(0));
        let content = button.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("item".into(), rectangle(30., 30., 100., 100.))]),
                CanvasResizeOptions {
                    content: Some(Box::new(move |_, _| content.clone().into_any_element())),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, app| {
            let presses = presses.clone();
            app.subscribe(&button, move |_, _: &Pressed, _| {
                presses.set(presses.get() + 1)
            })
            .detach();
            button.read(app).focus_handle(app).focus(window, app);
        });
        let space = Keystroke::parse("space").unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        assert!(!view.read_with(cx, |view, _| view.viewport.is_panning()));
        cx.simulate_event(KeyUpEvent { keystroke: space });
        assert_eq!(presses.get(), 1);
    }

    #[gpui::test]
    fn native_canvas_leaves_space_to_focused_text_field(cx: &mut gpui::TestAppContext) {
        use crate::text::TextInput;
        use gpui::{AppContext, Focusable, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke};

        let field_entity = std::cell::OnceCell::new();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let field = cx.new(|cx| TextInput::new("Name", window, cx));
            field_entity.set(field.clone()).unwrap();
            CanvasView::new(
                Viewport::default(),
                create_resize([("item".into(), rectangle(30., 30., 100., 100.))]),
                CanvasResizeOptions {
                    content: Some(Box::new(move |_, _| field.clone().into_any_element())),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let field = field_entity.into_inner().unwrap();
        cx.update(|window, app| {
            let focus = field.read(app).focus_handle(app);
            focus.focus(window, app);
            assert!(focus.is_focused(window));
        });
        let before = view.read_with(cx, |view, _| view.viewport.viewport());
        let space = Keystroke::parse("space").unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        view.read_with(cx, |view, _| assert!(!view.viewport.is_panning()));
        cx.simulate_event(KeyUpEvent { keystroke: space });
        assert_eq!(
            view.read_with(cx, |view, _| view.viewport.viewport()),
            before
        );
    }

    #[gpui::test]
    fn native_viewport_fit_reveal_and_coordinates(cx: &mut gpui::TestAppContext) {
        use gpui::{VisualTestContext, px, size};
        use std::{cell::RefCell, rc::Rc};

        let window = cx.open_window(size(px(400.), px(300.)), |window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([]),
                CanvasResizeOptions::default(),
                window,
                cx,
            )
        });
        let view = window.root(cx).unwrap();
        let cx = &mut VisualTestContext::from_window(*window, cx);
        cx.run_until_parked();
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let events = events.clone();
            app.subscribe(&view, move |_, event: &ViewportChange, _| {
                events.borrow_mut().push(event.reason);
            })
            .detach();
        });
        view.update(cx, |view, cx| {
            let bottom = |bottom| {
                Some(ViewportPadding {
                    bottom,
                    ..Default::default()
                })
            };
            view.update_viewport(
                |port| port.fit(rectangle(0., 0., 200., 100.), bottom(100.), Some(4.)),
                cx,
            );
            assert_eq!(view.viewport.viewport().offset(), Point::default());
            assert_eq!(view.viewport.viewport().zoom(), 2.);
            view.update_viewport(
                |port| {
                    port.fit(
                        rectangle(0., 0., 300., 200.),
                        Some(ViewportPadding::uniform(50.)),
                        None,
                    )
                },
                cx,
            );
            assert_eq!(view.viewport.viewport().offset(), Point { x: 50., y: 50. });
            assert_eq!(view.viewport.viewport().zoom(), 1.);
            view.update_viewport(
                |port| port.set_viewport(Point::default(), 1., ViewportReason::Imperative),
                cx,
            );
            for _ in 0..2 {
                view.update_viewport(
                    |port| {
                        port.reveal(
                            rectangle(0., 260., 40., 30.),
                            bottom(60.),
                            ViewportReason::Imperative,
                        )
                    },
                    cx,
                );
            }
            assert_eq!(view.viewport.viewport().offset(), Point { x: 0., y: -50. });
            assert_eq!(view.viewport.viewport().zoom(), 1.);
            view.update_viewport(
                |port| port.set_viewport(Point { x: 50., y: 20. }, 2., ViewportReason::Imperative),
                cx,
            );
            let screen = Point { x: 150., y: 120. };
            let canvas = Point { x: 50., y: 50. };
            assert_eq!(view.viewport.to_canvas(screen), canvas);
            assert_eq!(view.viewport.to_screen(canvas), screen);
            assert_eq!(view.viewport.visible(), rectangle(-25., -10., 200., 150.));
        });
        assert_eq!(*events.borrow(), [ViewportReason::Imperative; 5]);
    }

    #[gpui::test]
    fn native_canvas_draw_respects_direction_shift_and_disabled_keys(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::{Modifiers, MouseButton, point, px};

        let initial = rectangle(0., 0., 40., 40.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("first".into(), initial)]),
                CanvasResizeOptions {
                    enabled: Box::new(|key| key != "disabled"),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        for (key, start, end, shift, expected) in [
            ("disabled", (100., 100.), (160., 140.), false, None),
            ("click", (100., 100.), (100., 100.), false, None),
            (
                "drawn",
                (100., 100.),
                (160., 130.),
                false,
                Some(rectangle(100., 100., 60., 30.)),
            ),
            (
                "reverse",
                (300., 100.),
                (270., 60.),
                false,
                Some(rectangle(270., 60., 30., 40.)),
            ),
            (
                "tall",
                (100., 200.),
                (120., 280.),
                true,
                Some(rectangle(100., 200., 80., 80.)),
            ),
            (
                "wide",
                (300., 200.),
                (360., 200.),
                true,
                Some(rectangle(300., 200., 60., 60.)),
            ),
        ] {
            view.update(cx, |view, _| view.set_draw_key(Some(key.into())));
            let start = point(px(start.0), px(start.1));
            let end = point(px(end.0), px(end.1));
            let modifiers = Modifiers {
                shift,
                ..Default::default()
            };
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
            assert_eq!(
                view.read_with(cx, |view, _| view.resize().boxes().get(key).copied()),
                None
            );
            cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
            assert_eq!(
                view.read_with(cx, |view, _| view.resize().boxes().get(key).copied()),
                expected
            );
        }
        assert_eq!(view.read_with(cx, |view, _| view.resize().boxes().len()), 5);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_resize_handle_focus_and_keyboard_constraints(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        use std::{cell::RefCell, rc::Rc};

        let initial = rectangle(20., 120., 300., 80.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([
                    ("lane".into(), initial),
                    ("unbounded".into(), rectangle(500., 120., 80., 80.)),
                ]),
                CanvasResizeOptions {
                    limits: Box::new(|key| ResizeLimits {
                        min: Point { x: 100., y: 40. },
                        max: if key == "lane" {
                            Point { x: 600., y: 200. }
                        } else {
                            ResizeLimits::default().max
                        },
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let unhandled = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, app| {
            let unhandled = unhandled.clone();
            app.observe_keystrokes(move |event, _, _| {
                unhandled.borrow_mut().push(event.keystroke.key.clone());
            })
            .detach();
        });
        for (handle, stroke, expected) in [
            ("lane-North", "pageup", rectangle(20., 110., 300., 90.)),
            ("lane-South", "pagedown", rectangle(20., 110., 300., 100.)),
            ("lane-North", "pagedown", rectangle(20., 120., 300., 90.)),
            ("lane-South", "home", rectangle(20., 120., 300., 40.)),
            ("lane-South", "end", rectangle(20., 120., 300., 200.)),
            ("lane-East", "pageup", rectangle(20., 120., 310., 200.)),
            (
                "lane-East",
                "pagedown pagedown",
                rectangle(20., 120., 290., 200.),
            ),
            ("lane-SouthEast", "home", rectangle(20., 120., 290., 200.)),
            ("lane-Move", "pageup", rectangle(20., 120., 290., 200.)),
            ("unbounded-South", "end", rectangle(500., 120., 80., 80.)),
        ] {
            let start = cx.debug_bounds(handle).unwrap().center();
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(start, MouseButton::Left, Modifiers::default());
            cx.simulate_keystrokes(stroke);
            let key = handle.split_once('-').unwrap().0;
            assert_eq!(
                view.read_with(cx, |view, _| view.resize().boxes()[key]),
                expected
            );
        }
        assert_eq!(*unhandled.borrow(), ["home", "pageup", "end"]);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_resize_drag_preserves_bounds_and_shift_ratio(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};

        let initial = rectangle(100., 100., 100., 50.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("box".into(), initial)]),
                CanvasResizeOptions {
                    limits: Box::new(|_| ResizeLimits {
                        bounds: Some(rectangle(0., 0., 400., 300.)),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        for (handle, dx, dy, shift, expected) in [
            (
                "box-SouthEast",
                100.,
                10.,
                true,
                rectangle(100., 100., 200., 100.),
            ),
            (
                "box-Move",
                1000.,
                -1000.,
                false,
                rectangle(300., 0., 100., 50.),
            ),
            (
                "box-SouthWest",
                -1000.,
                1000.,
                false,
                rectangle(0., 0., 400., 300.),
            ),
        ] {
            let start = cx.debug_bounds(handle).unwrap().center();
            let end = start + point(px(dx), px(dy));
            let modifiers = Modifiers {
                shift,
                ..Default::default()
            };
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
            assert_eq!(
                view.read_with(cx, |view, _| view.resize().boxes()["box"]),
                expected
            );
            if shift {
                view.update(cx, |view, cx| view.resize_to("box", initial, cx));
                cx.run_until_parked();
            }
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn native_resize_uses_snapped_handle_preview_and_drop(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};

        let initial = rectangle(20., 20., 40., 40.);
        let (view, cx) = cx.add_window_view(|window, cx| {
            CanvasView::new(
                Viewport::default(),
                create_resize([("first".into(), initial)]),
                CanvasResizeOptions {
                    snap: Some(Box::new(|draft, _| {
                        if (draft.rect.width - 100.).abs() < 8. {
                            draft.rect.width = 100.;
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let start = cx.debug_bounds("first-SouthEast").unwrap().center();
        let end = start + point(px(56.), px(10.));
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        let expected = rectangle(20., 20., 100., 50.);
        view.read_with(cx, |view, _| {
            assert_eq!(view.resize().boxes()["first"], initial);
            assert_eq!(view.resize().displayed("first"), Some(expected));
            assert_eq!(
                view.resize().draft().unwrap().handle,
                ResizeHandle::SouthEast
            );
        });
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        view.read_with(cx, |view, _| {
            assert_eq!(view.resize().boxes()["first"], expected);
            assert!(view.resize().draft().is_none());
        });
    }

    use super::*;

    #[test]
    fn pan_and_zoom_keep_canvas_coordinates_under_the_cursor() {
        let mut view = Viewport::default();
        assert!(view.pan_by(Point { x: 30.0, y: -10.0 }));
        let cursor = Point { x: 50.0, y: 15.0 };
        let canvas = view.to_canvas(cursor);
        assert_eq!(canvas, Point { x: 20.0, y: 25.0 });
        assert!(view.zoom_to(8.0, cursor));
        assert_eq!(view.zoom(), 4.0);
        assert_eq!(view.to_canvas(cursor), canvas);
        assert_eq!(view.to_screen(canvas), cursor);
        assert!(view.zoom_by(0.5, cursor));
        assert_eq!(view.zoom(), 2.0);
        assert_eq!(view.to_screen(canvas), cursor);
    }

    #[test]
    fn viewport_wheel_pans_then_zooms_at_the_pointer() {
        let mut canvas =
            create_viewport(Viewport::default(), rectangle(0., 0., 400., 300.)).unwrap();
        let cursor = Point { x: 75., y: 50. };
        let pan = canvas
            .wheel(Point { x: 10., y: 30. }, cursor, false)
            .unwrap();
        assert_eq!(pan.reason, ViewportReason::Wheel);
        assert_eq!(pan.viewport.offset(), Point { x: -10., y: -30. });
        assert_eq!(pan.viewport.zoom(), 1.);
        let before = canvas.to_canvas(cursor);
        let zoom = canvas
            .wheel(Point { x: 0., y: -20. }, cursor, true)
            .unwrap();
        assert_eq!(zoom.reason, ViewportReason::Wheel);
        assert!((zoom.viewport.zoom() - 0.2_f64.exp()).abs() < 1e-10);
        let after = canvas.to_canvas(cursor);
        assert!((before.x - after.x).abs() < 1e-10);
        assert!((before.y - after.y).abs() < 1e-10);
    }

    #[test]
    fn viewport_zoom_keys_zoom_in_out_and_reset() {
        let mut canvas =
            create_viewport(Viewport::default(), rectangle(0., 0., 400., 300.)).unwrap();
        let (handled, zoom) = canvas.zoom_key("+", None);
        assert!(handled);
        assert_eq!(zoom.unwrap().viewport.zoom(), 1.25);
        let (handled, zoom) = canvas.zoom_key("-", None);
        assert!(handled);
        assert_eq!(zoom.unwrap().viewport.zoom(), 1.);
        canvas.zoom_key("+", None);
        let (handled, zoom) = canvas.zoom_key("0", None);
        assert!(handled);
        assert_eq!(zoom.unwrap().viewport.zoom(), 1.);
        assert_eq!(canvas.zoom_key("a", None), (false, None));
    }

    #[test]
    fn resize_draw_caps_shift_square_at_canvas_bounds() {
        let mut resize = create_resize([]);
        let start = Point { x: 100., y: 100. };
        let limits = ResizeLimits {
            bounds: Some(rectangle(0., 0., 150., 400.)),
            ..Default::default()
        };
        assert!(resize.begin_draw("drawn", start, start));
        assert!(resize.pointer_move(Point { x: 180., y: 120. }, 1., true, limits, |_| {}));
        assert!(resize.boxes().is_empty());
        let expected = rectangle(100., 100., 50., 50.);
        assert_eq!(resize.displayed("drawn"), Some(expected));
        assert_eq!(resize.commit(1.).unwrap().rect, expected);
        assert_eq!(resize.boxes()["drawn"], expected);
        assert!(resize.draft().is_none());
    }

    #[test]
    fn resize_commit_uses_the_snapped_box_and_rounds_all_fields() {
        let initial = rectangle(0., 0., 40., 40.);
        let mut resize = create_resize([("crop".into(), initial)]);
        assert!(resize.begin("crop", ResizeHandle::SouthEast, Point { x: 40., y: 40. }));
        assert!(resize.pointer_move(
            Point { x: 96., y: 50. },
            1.,
            false,
            ResizeLimits::default(),
            |draft| {
                assert_eq!(draft.rect, rectangle(0., 0., 96., 50.));
                draft.rect = rectangle(1.2, 2.7, 99.8, 50.1);
            },
        ));
        assert_eq!(resize.boxes()["crop"], initial);
        assert_eq!(
            resize.displayed("crop"),
            Some(rectangle(1.2, 2.7, 99.8, 50.1))
        );
        let committed = resize.commit_on_grid(1.).unwrap();
        assert_eq!(committed.reason, ResizeReason::Drag);
        assert_eq!(committed.rect, rectangle(1., 3., 100., 50.));
        assert!(resize.draft().is_none());
        assert!(resize.commit(1.).is_none());
    }

    #[test]
    fn resize_draw_click_never_creates_a_box() {
        let initial = rectangle(0., 0., 40., 40.);
        let mut resize = create_resize([("first".into(), initial)]);
        let start = Point { x: 100., y: 100. };
        assert!(resize.begin_draw("drawn", start, start));
        assert!(resize.draft().is_none());
        assert!(resize.commit(1.).is_none());
        assert_eq!(resize.boxes().len(), 1);
        assert_eq!(resize.boxes()["first"], initial);
    }

    #[test]
    fn viewport_rejects_invalid_updates() {
        assert!(Viewport::new(Point::default(), 1.0, 0.0, 4.0).is_none());
        let mut view = Viewport::default();
        assert!(!view.pan_by(Point {
            x: f64::INFINITY,
            y: 0.0
        }));
        assert!(!view.zoom_to(f64::NAN, Point::default()));
        assert_eq!(view, Viewport::default());
    }

    #[test]
    fn split_clamps_keys_and_previews_absolute_pointer_deltas() {
        let mut split = Resize::new(100.0, 50.0, 20.0, 30.0).unwrap();
        assert!(split.key(ResizeKey::PageUp, 2.0, 50.0));
        assert_eq!(split.sizes(), (70.0, 30.0));
        assert!(!split.key(ResizeKey::Increase, 2.0, 50.0));
        assert!(split.key(ResizeKey::Home, 2.0, 50.0));
        assert!(split.begin_pointer());
        assert!(split.pointer_delta(100.0));
        assert_eq!(split.sizes(), (70.0, 30.0));
        assert!(split.pointer_delta(30.0));
        assert_eq!(split.sizes(), (50.0, 50.0));
        assert!(split.cancel());
        assert_eq!(split.sizes(), (20.0, 80.0));
        assert!(split.begin_pointer());
        assert!(split.pointer_delta(25.0));
        assert!(split.commit());
        assert_eq!(split.sizes(), (45.0, 55.0));
        assert!(!split.commit());
    }

    #[test]
    fn split_rejects_invalid_dimensions_and_deltas() {
        assert!(Resize::new(10.0, 5.0, 6.0, 6.0).is_none());
        assert!(Resize::new(f64::INFINITY, 5.0, 0.0, 0.0).is_none());
        let mut split = Resize::new(10.0, 5.0, 5.0, 5.0).unwrap();
        assert!(split.begin_pointer());
        assert!(!split.pointer_delta(f64::NAN));
        assert!(!split.commit());
        assert_eq!(split.sizes(), (5.0, 5.0));
    }

    #[test]
    fn keyboard_reorder_previews_bounds_and_commits_once() {
        let mut list = Reorder::new(vec!['a', 'b', 'c', 'd']);
        assert!(list.begin(1, ReorderInput::Keyboard));
        assert!(list.key(ReorderKey::Home));
        assert!(!list.key(ReorderKey::Previous));
        assert_eq!(
            list.shown().copied().collect::<Vec<_>>(),
            ['b', 'a', 'c', 'd']
        );
        assert!(list.key(ReorderKey::End));
        assert!(!list.key(ReorderKey::Next));
        assert_eq!(list.order(), ['a', 'b', 'c', 'd']);
        assert_eq!(list.commit(), Some((1, 3)));
        assert_eq!(list.order(), ['a', 'c', 'd', 'b']);
        assert_eq!(list.commit(), None);
    }

    #[test]
    fn pointer_reorder_uses_strict_midpoints_and_can_cancel() {
        let mut list = Reorder::new(vec!['a', 'b', 'c', 'd']);
        assert!(list.begin(3, ReorderInput::Pointer));
        assert!(!list.key(ReorderKey::Home));
        assert!(list.pointer_position(20.0, &[30.0, 20.0, 10.0], true));
        assert_eq!(
            list.shown().copied().collect::<Vec<_>>(),
            ['a', 'd', 'b', 'c']
        );
        assert!(list.cancel());
        assert_eq!(list.order(), ['a', 'b', 'c', 'd']);
        assert!(list.begin(0, ReorderInput::Pointer));
        assert!(list.pointer_target(99));
        assert_eq!(list.commit(), Some((0, 3)));
        assert_eq!(list.order(), ['b', 'c', 'd', 'a']);
    }

    #[test]
    fn fixed_rows_render_with_overscan_and_scroll_alignment() {
        let mut rows = Virtualizer::new(100, 10.0, 20.0, 2).unwrap();
        assert_eq!(rows.window(), 0..4);
        assert!(rows.set_offset(25.0));
        assert_eq!(rows.window(), 0..7);
        assert_eq!(rows.row_start(4), Some(40.0));
        assert!(rows.scroll_to_row(4, ScrollAlign::Auto));
        assert_eq!(rows.offset(), 30.0);
        assert!(!rows.scroll_to_row(4, ScrollAlign::Auto));
        assert!(rows.scroll_to_row(4, ScrollAlign::Center));
        assert_eq!(rows.offset(), 35.0);
        assert!(rows.scroll_to_row(99, ScrollAlign::Start));
        assert_eq!(rows.offset(), 980.0);
        assert_eq!(rows.window(), 96..100);
        assert!(rows.set_viewport_size(35.0));
        assert_eq!(rows.offset(), 965.0);
        assert!(!rows.scroll_to_row(100, ScrollAlign::End));
    }

    #[test]
    fn auto_scroll_stops_when_a_tall_row_covers_the_viewport() {
        let mut rows = Virtualizer::new(4, 40., 20., 0).unwrap();
        assert!(rows.scroll_to_row(1, ScrollAlign::Auto));
        assert!(!rows.scroll_to_row(1, ScrollAlign::Auto));
        rows.set_offset(50.);
        assert!(!rows.scroll_to_row(1, ScrollAlign::Auto));
        rows.set_offset(110.);
        assert!(rows.scroll_to_row(1, ScrollAlign::Auto));
        assert!(!rows.scroll_to_row(1, ScrollAlign::Auto));
    }

    #[test]
    fn virtualizer_handles_empty_and_zero_sized_viewports() {
        let empty = Virtualizer::new(0, 10.0, 20.0, usize::MAX).unwrap();
        assert_eq!(empty.window(), 0..0);
        let mut hidden = Virtualizer::new(3, 10.0, 0.0, 0).unwrap();
        assert_eq!(hidden.window(), 0..1);
        assert!(hidden.set_offset(30.0));
        assert_eq!(hidden.window(), 2..3);
        assert!(!hidden.set_offset(f64::NAN));
        assert!(Virtualizer::new(2, f64::MAX, 0.0, 0).is_none());
    }
}
