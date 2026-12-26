//! Upstream `foundation/canvas/viewport.ts` and `foundation/canvas/connect.ts`.
//!
//! ```
//! # use gpui_ui_sdk::canvas::{ViewportOptions, create_viewport};
//! let viewport = create_viewport(ViewportOptions::default());
//! ```
//!
//! GPUI surfaces provide measured window bounds and native scroll and pinch
//! events. A typed reader and writer specify the viewport field. App search
//! can reveal a canvas box because GPUI has no browser find-in-page surface.

use std::rc::Rc;

use crate::{direct_manipulation::ResizeBox, layout::Point};

mod connect;
mod pan;
pub use connect::*;

/// A rectangle in canvas units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasRect {
    /// Left edge.
    pub left: f64,
    /// Top edge.
    pub top: f64,
    /// Right edge.
    pub right: f64,
    /// Bottom edge.
    pub bottom: f64,
}

impl From<ResizeBox> for CanvasRect {
    fn from(rect: ResizeBox) -> Self {
        Self {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        }
    }
}

impl From<CanvasRect> for ResizeBox {
    fn from(rect: CanvasRect) -> Self {
        Self {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        }
    }
}

type ViewportSetter = Rc<dyn Fn(Viewport, ViewportChange) -> bool>;

/// Typed access to the viewport field of an owner's state.
#[derive(Clone)]
pub struct ViewportKey {
    read: Rc<dyn Fn() -> Viewport>,
    write: Rc<dyn Fn(Viewport)>,
}

impl std::fmt::Debug for ViewportKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportKey").finish_non_exhaustive()
    }
}

impl ViewportKey {
    /// Supplies the field's live reader and default writer.
    #[must_use]
    pub fn new(read: impl Fn() -> Viewport + 'static, write: impl Fn(Viewport) + 'static) -> Self {
        Self {
            read: Rc::new(read),
            write: Rc::new(write),
        }
    }
}

/// Controls where a viewport reads geometry and publishes changes.
#[derive(Clone, Default)]
pub struct ViewportOptions {
    /// Accesses the typed state field that holds the transform.
    pub key: Option<ViewportKey>,
    /// Reads the clipping surface's measured window bounds.
    pub surface: Option<Rc<dyn Fn() -> Option<ResizeBox>>>,
    /// Accepts or rejects a viewport change and permits the owner to publish it to state.
    pub set: Option<ViewportSetter>,
    /// Reads the minimum scale. Defaults to 0.1.
    #[doc(alias = "minZoom")]
    pub min_zoom: Option<Rc<dyn Fn() -> f64>>,
    /// Reads the maximum scale. Defaults to 4.
    #[doc(alias = "maxZoom")]
    pub max_zoom: Option<Rc<dyn Fn() -> f64>>,
    /// Formats an announcement after keyboard zoom.
    pub message: Option<Rc<dyn Fn(f64) -> String>>,
}

impl std::fmt::Debug for ViewportOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewportOptions").finish_non_exhaustive()
    }
}

/// Creates the viewport controls. Callers may supply a live state reader and writer.
#[must_use]
#[doc(alias = "createViewport")]
pub fn create_viewport(options: ViewportOptions) -> CanvasViewport {
    CanvasViewport {
        viewport: options
            .key
            .as_ref()
            .map_or_else(Viewport::default, |key| (key.read)()),
        surface: ResizeBox {
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
        },
        pointers: Default::default(),
        gesture: None,
        panning: false,
        space_held: false,
        options,
    }
}

/// Canvas translation in surface-local pixels and a bounded zoom scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// Horizontal origin in surface pixels.
    pub x: f64,
    /// Vertical origin in surface pixels.
    pub y: f64,
    /// Scale in pixels per canvas unit.
    pub zoom: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            zoom: 1.,
        }
    }
}

impl Viewport {
    pub(crate) fn checked(offset: Point, zoom: f64, min_zoom: f64, max_zoom: f64) -> Option<Self> {
        if !offset.finite()
            || !zoom.is_finite()
            || !min_zoom.is_finite()
            || !max_zoom.is_finite()
            || min_zoom <= 0.
            || min_zoom > max_zoom
        {
            return None;
        }
        Some(Self {
            x: offset.x,
            y: offset.y,
            zoom: zoom.clamp(min_zoom, max_zoom),
        })
    }

    /// The position of the canvas origin in surface-local pixels.
    #[must_use]
    pub(crate) fn offset(&self) -> Point {
        Point {
            x: self.x,
            y: self.y,
        }
    }

    /// Maps a surface-local pixel point to canvas units.
    #[must_use]
    pub(crate) fn to_canvas(self, point: Point) -> Point {
        Point {
            x: (point.x - self.x) / self.zoom,
            y: (point.y - self.y) / self.zoom,
        }
    }

    /// Maps a canvas point to surface-local pixels.
    #[must_use]
    pub(crate) fn to_screen(self, point: Point) -> Point {
        Point {
            x: point.x.mul_add(self.zoom, self.x),
            y: point.y.mul_add(self.zoom, self.y),
        }
    }

    /// Pans by a pixel displacement and returns whether the viewport changed.
    pub(crate) fn pan_by(&mut self, delta: Point) -> bool {
        let next = Point {
            x: self.x + delta.x,
            y: self.y + delta.y,
        };
        if !next.finite() || next == self.offset() {
            return false;
        }
        self.x = next.x;
        self.y = next.y;
        true
    }

    /// Sets the bounded scale while keeping the canvas point under the
    /// surface-local pixel anchor fixed. Returns whether the viewport changed.
    pub(crate) fn zoom_to(
        &mut self,
        zoom: f64,
        anchor: Point,
        min_zoom: f64,
        max_zoom: f64,
    ) -> bool {
        if !zoom.is_finite() || !anchor.finite() {
            return false;
        }
        let Some(target) = Self::checked(self.offset(), zoom, min_zoom, max_zoom) else {
            return false;
        };
        let zoom = target.zoom;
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
        self.x = next.x;
        self.y = next.y;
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
    #[doc(alias = "wheel")]
    Wheel,
    /// One-pointer pan.
    #[doc(alias = "drag")]
    Drag,
    /// Multiple-pointer pinch.
    #[doc(alias = "pinch")]
    Pinch,
    /// Keyboard zoom.
    #[doc(alias = "zoom-key")]
    ZoomKey,
    /// A focused canvas item was revealed.
    #[doc(alias = "focus-in")]
    FocusIn,
    /// A matching canvas item was revealed.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// A command from the application.
    #[doc(alias = "imperative")]
    Imperative,
}

/// A viewport update for listeners, including a default keyboard zoom announcement.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportChange {
    /// New viewport transform.
    pub viewport: Viewport,
    /// Source of the change.
    pub reason: ViewportReason,
    /// The originating key press for keyboard zoom.
    pub event: Option<gpui::KeyDownEvent>,
}

impl ViewportChange {
    /// Default English announcement for keyboard zoom.
    #[must_use]
    pub fn message(&self) -> Option<String> {
        (self.reason == ViewportReason::ZoomKey)
            .then(|| format!("Zoom {}%", (self.viewport.zoom * 100.).round()))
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
    pointers: Vec<(u64, Point)>,
    gesture: Option<ViewportGesture>,
    panning: bool,
    pub(crate) space_held: bool,
    options: ViewportOptions,
}

/// Creates canvas controls for a viewport and its window-relative surface.
#[must_use]
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
pub(crate) fn viewport_with_surface(
    viewport: Viewport,
    surface: ResizeBox,
) -> Option<CanvasViewport> {
    surface.valid().then(|| CanvasViewport {
        viewport,
        surface,
        pointers: Default::default(),
        gesture: None,
        panning: false,
        space_held: false,
        options: ViewportOptions::default(),
    })
}

impl CanvasViewport {
    /// The current surface-local transform.
    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.get()
    }

    /// The current viewport state.
    #[must_use]
    pub fn get(&self) -> Viewport {
        self.options
            .key
            .as_ref()
            .map_or(self.viewport, |key| (key.read)())
    }

    fn surface(&self) -> ResizeBox {
        self.options
            .surface
            .as_ref()
            .and_then(|surface| surface())
            .unwrap_or(self.surface)
    }

    fn apply(&mut self, next: Viewport, reason: ViewportReason) -> Option<ViewportChange> {
        self.apply_event(next, reason, None)
    }

    fn apply_event(
        &mut self,
        next: Viewport,
        reason: ViewportReason,
        event: Option<gpui::KeyDownEvent>,
    ) -> Option<ViewportChange> {
        let change = ViewportChange {
            event,
            viewport: next,
            reason,
        };
        if next == self.get()
            || self
                .options
                .set
                .as_ref()
                .is_some_and(|set| !set(next, change.clone()))
        {
            return None;
        }
        if self.options.set.is_none()
            && let Some(key) = &self.options.key
        {
            (key.write)(next);
        }
        self.viewport = next;
        Some(change)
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
        self.get().to_canvas(self.local(screen))
    }

    /// Converts a canvas point to window-relative pixels.
    #[must_use]
    pub fn to_screen(&self, point: Point) -> Point {
        let local = self.get().to_screen(point);
        Point {
            x: local.x + self.surface().x,
            y: local.y + self.surface().y,
        }
    }

    /// Converts a window-relative rectangle to a canvas rectangle.
    #[must_use]
    pub fn rect_of(&self, screen: ResizeBox) -> CanvasRect {
        ResizeBox::between(
            self.to_canvas(screen.origin()),
            self.to_canvas(screen.end()),
        )
        .into()
    }

    /// The part of the canvas currently visible.
    #[must_use]
    pub fn visible(&self) -> CanvasRect {
        self.rect_of(self.surface())
    }

    /// Replaces the transform while keeping the configured zoom limits.
    pub fn set_viewport(
        &mut self,
        viewport: Viewport,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let (min, max) = self.zoom_limits();
        self.apply(
            Viewport::checked(viewport.offset(), viewport.zoom, min, max)?,
            reason,
        )
    }

    /// Pans by screen pixels.
    pub fn pan_by(&mut self, delta: Point, reason: ViewportReason) -> Option<ViewportChange> {
        let mut next = self.get();
        next.pan_by(delta).then_some(())?;
        self.apply(next, reason)
    }

    /// Sets zoom around a window point, defaulting to the surface center.
    pub fn zoom_to(
        &mut self,
        zoom: f64,
        anchor: Option<Point>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let local = self.anchor(anchor);
        let (min, max) = self.zoom_limits();
        let mut next = self.get();
        next.zoom_to(zoom, local, min, max).then_some(())?;
        self.apply(next, reason)
    }

    /// Multiplies zoom around a window point, defaulting to the surface center.
    pub fn zoom_by(
        &mut self,
        factor: f64,
        anchor: Option<Point>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        if !factor.is_finite() || factor <= 0. {
            return None;
        }
        let (_, max) = self.zoom_limits();
        self.zoom_to((self.get().zoom * factor).min(max), anchor, reason)
    }

    /// Centers a canvas rectangle in the available room. Defaults to 32 pixels of padding and at most 100% zoom.
    pub fn fit(
        &mut self,
        rect: impl Into<CanvasRect>,
        padding: Option<ViewportPadding>,
        max_zoom: Option<f64>,
    ) -> Option<ViewportChange> {
        let rect = ResizeBox::from(rect.into());
        if !rect.valid() {
            return None;
        }
        let padding = padding.unwrap_or_else(|| ViewportPadding::uniform(32.));
        let room_x = self.surface().width - padding.left - padding.right;
        let room_y = self.surface().height - padding.top - padding.bottom;
        let width = rect.width.max(1.);
        let height = rect.height.max(1.);
        let zoom = (room_x / width)
            .min(room_y / height)
            .min(max_zoom.unwrap_or(1.));
        let (min_zoom, max_zoom) = self.zoom_limits();
        let zoom = Viewport::checked(Point::default(), zoom, min_zoom, max_zoom)?.zoom;
        self.set_viewport(
            Viewport {
                x: padding.left + room_x / 2. - (rect.x + width / 2.) * zoom,
                y: padding.top + room_y / 2. - (rect.y + height / 2.) * zoom,
                zoom,
            },
            ViewportReason::Imperative,
        )
    }

    /// Pans as little as possible to reveal a rectangle, centering oversized axes.
    pub fn reveal(
        &mut self,
        rect: impl Into<CanvasRect>,
        padding: Option<ViewportPadding>,
        reason: ViewportReason,
    ) -> Option<ViewportChange> {
        let rect = ResizeBox::from(rect.into());
        if !rect.valid() {
            return None;
        }
        let pad = padding.unwrap_or_else(|| ViewportPadding::uniform(24.));
        let left = self.get().to_screen(rect.origin());
        let right = self.get().to_screen(rect.end());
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
                x: shift(left.x, right.x, pad.left, self.surface().width - pad.right),
                y: shift(left.y, right.y, pad.top, self.surface().height - pad.bottom),
            },
            reason,
        )
    }

    /// Pans with a scroll event or zooms at the pointer when Control or Command is held.
    pub fn wheel(&mut self, event: &gpui::ScrollEvent) -> Option<ViewportChange> {
        let delta = event.delta.pixel_delta(gpui::px(16.));
        self.wheel_delta(
            Point {
                x: -f64::from(delta.x),
                y: -f64::from(delta.y),
            },
            Point {
                x: f64::from(event.position.x),
                y: f64::from(event.position.y),
            },
            event.modifiers.control || event.modifiers.platform,
        )
    }

    /// Applies a native trackpad magnification delta at the gesture position.
    pub fn pinch(&mut self, event: &gpui::PinchEvent) -> Option<ViewportChange> {
        self.zoom_by(
            1. + f64::from(event.delta),
            Some(Point {
                x: f64::from(event.position.x),
                y: f64::from(event.position.y),
            }),
            ViewportReason::Pinch,
        )
    }

    pub(crate) fn wheel_delta(
        &mut self,
        delta: Point,
        screen: Point,
        zoom: bool,
    ) -> Option<ViewportChange> {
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

    /// Handles +, =, -, _ and 0. A recognized key is consumed even at a zoom limit.
    pub fn keydown(
        &mut self,
        event: &gpui::KeyDownEvent,
        at: Option<Point>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> bool {
        self.key_change(event, at, window, cx).0
    }

    pub(crate) fn key_change(
        &mut self,
        event: &gpui::KeyDownEvent,
        at: Option<Point>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> (bool, Option<ViewportChange>) {
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        if modifiers.alt || modifiers.control || modifiers.platform {
            return (false, None);
        }
        let mut next = self.get();
        let zoom = match stroke.key_char.as_deref().unwrap_or(&stroke.key) {
            "+" | "=" => next.zoom * 1.25,
            "-" | "_" => next.zoom * 0.8,
            "0" => 1.,
            _ => return (false, None),
        };
        window.prevent_default();
        let (min, max) = self.zoom_limits();
        if !next.zoom_to(zoom, self.anchor(at), min, max) {
            return (true, None);
        }
        let change = self.apply_event(next, ViewportReason::ZoomKey, Some(event.clone()));
        if change.is_some() {
            let zoom = self.get().zoom;
            let text = self.options.message.as_ref().map_or_else(
                || format!("Zoom {}%", (zoom * 100.).round()),
                |format| format(zoom),
            );
            crate::platform::announce(
                text,
                crate::platform::AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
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
        if !(screen.finite() && (allowed || self.space_held))
            || self.pointers.iter().any(|(pointer, _)| *pointer == id)
        {
            return false;
        }
        self.pointers.push((id, screen));
        self.rebase();
        true
    }

    /// Updates a pressed pointer, preserving the canvas point under a pinch center.
    pub fn pointer_move(&mut self, id: u64, screen: Point) -> Option<ViewportChange> {
        if !screen.finite() {
            return None;
        }
        let (_, position) = self
            .pointers
            .iter_mut()
            .find(|(pointer, _)| *pointer == id)?;
        *position = screen;
        let gesture = self.gesture?;
        let (center, distance) = self.pointer_geometry()?;
        let dx = center.x - gesture.center.x;
        let dy = center.y - gesture.center.y;
        self.panning |= self.pointers.len() > 1
            || dx.abs().max(dy.abs()) >= f64::from(crate::drag_and_drop::DRAG_THRESHOLD);
        if self.pointers.len() > 1 && gesture.distance > 0. {
            let (min, max) = self.zoom_limits();
            let zoom = Viewport::checked(
                Point::default(),
                gesture.viewport.zoom * (distance / gesture.distance),
                min,
                max,
            )?
            .zoom;
            let canvas = gesture.viewport.to_canvas(self.local(gesture.center));
            let center = self.local(center);
            self.set_viewport(
                Viewport {
                    x: center.x - canvas.x * zoom,
                    y: center.y - canvas.y * zoom,
                    zoom,
                },
                ViewportReason::Pinch,
            )
        } else if self.panning {
            let origin = gesture.viewport.offset();
            self.set_viewport(
                Viewport {
                    x: origin.x + dx,
                    y: origin.y + dy,
                    zoom: gesture.viewport.zoom,
                },
                ViewportReason::Drag,
            )
        } else {
            None
        }
    }

    /// Releases a pointer. True means the gesture crossed the threshold and should consume the click.
    pub fn pointer_up(&mut self, id: u64) -> bool {
        let Some(index) = self.pointers.iter().position(|(pointer, _)| *pointer == id) else {
            return false;
        };
        self.pointers.remove(index);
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

    fn zoom_limits(&self) -> (f64, f64) {
        (
            self.options.min_zoom.as_ref().map_or(0.1, |get| get()),
            self.options.max_zoom.as_ref().map_or(4., |get| get()),
        )
    }

    fn local(&self, screen: Point) -> Point {
        Point {
            x: screen.x - self.surface().x,
            y: screen.y - self.surface().y,
        }
    }

    fn anchor(&self, screen: Option<Point>) -> Point {
        screen.map_or(
            Point {
                x: self.surface().width / 2.,
                y: self.surface().height / 2.,
            },
            |screen| self.local(screen),
        )
    }

    fn pointer_geometry(&self) -> Option<(Point, f64)> {
        let mut points = self.pointers.iter().map(|(_, point)| point);
        let first = points.next()?;
        let distance = points
            .next()
            .map_or(0., |p| (p.x - first.x).hypot(p.y - first.y));
        let count = self.pointers.len() as f64;
        let center = self
            .pointers
            .iter()
            .fold(Point::default(), |sum, (_, p)| Point {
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
                viewport: self.get(),
            });
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "canvas")))]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn viewport_uses_the_first_two_pressed_pointers_and_releases_its_anchor() {
        let mut canvas = create_viewport(ViewportOptions::default());
        let point = |x| Point { x, y: 20. };
        assert!(canvas.pointer_down(20, point(20.), true));
        assert!(canvas.pointer_down(40, point(40.), true));
        let anchor = canvas.to_canvas(point(30.));
        assert_eq!(
            canvas.pointer_move(40, point(50.)).unwrap().reason,
            ViewportReason::Pinch
        );
        assert_eq!(canvas.to_screen(anchor), point(35.));
        assert_eq!(canvas.get().zoom, 1.5);

        assert!(canvas.pointer_down(5, point(80.), true));
        let after_third = canvas.pointer_move(5, point(83.)).unwrap();
        assert_eq!(after_third.viewport.zoom, 1.5);
        assert!(canvas.pointer_up(5));
        assert!(canvas.pointer_up(20));
        assert_eq!(
            canvas.pointer_move(40, point(60.)).unwrap().reason,
            ViewportReason::Drag
        );
        canvas.cancel();
        assert!(!canvas.is_panning());
        assert!(canvas.pointer_move(40, point(70.)).is_none());
        assert!(!canvas.pointer_up(40));
    }

    #[test]
    fn controlled_viewport_keeps_the_pointer_anchor_and_respects_owner_refusal() {
        let state = Rc::new(Cell::new(Viewport::default()));
        let accept = Rc::new(Cell::new(false));
        let mut view = create_viewport(ViewportOptions {
            key: Some(ViewportKey::new(
                {
                    let state = state.clone();
                    move || state.get()
                },
                {
                    let state = state.clone();
                    move |value| state.set(value)
                },
            )),
            surface: Some(Rc::new(|| {
                Some(ResizeBox {
                    x: 10.,
                    y: 20.,
                    width: 200.,
                    height: 100.,
                })
            })),
            set: Some(Rc::new({
                let state = state.clone();
                let accept = accept.clone();
                move |value, _| {
                    if accept.get() {
                        state.set(value);
                    }
                    accept.get()
                }
            })),
            ..Default::default()
        });
        let screen = Point { x: 60., y: 70. };
        let canvas = view.to_canvas(screen);
        assert!(
            view.zoom_to(2., Some(screen), ViewportReason::Wheel)
                .is_none()
        );
        assert_eq!(state.get(), Viewport::default());
        accept.set(true);
        assert!(
            view.zoom_to(2., Some(screen), ViewportReason::Wheel)
                .is_some()
        );
        assert_eq!(view.to_canvas(screen), canvas);
        assert_eq!(state.get().zoom, 2.);
    }

    #[test]
    fn fit_and_reveal_use_canvas_edges_and_surface_padding() {
        let mut view = create_viewport(ViewportOptions {
            surface: Some(Rc::new(|| {
                Some(ResizeBox {
                    x: 12.,
                    y: 20.,
                    width: 300.,
                    height: 200.,
                })
            })),
            ..Default::default()
        });
        let rect = CanvasRect {
            left: 150.,
            top: 100.,
            right: 350.,
            bottom: 200.,
        };
        view.fit(rect, Some(ViewportPadding::uniform(0.)), None)
            .unwrap();
        assert_eq!(
            view.visible(),
            CanvasRect {
                left: 100.,
                top: 50.,
                right: 400.,
                bottom: 250.
            }
        );
        assert!(view.reveal(rect, None, ViewportReason::FocusIn).is_none());
    }

    #[test]
    fn app_search_and_focus_reveal_report_the_source() {
        let mut control = create_viewport(ViewportOptions {
            surface: Some(Rc::new(|| {
                Some(ResizeBox {
                    x: 0.,
                    y: 0.,
                    width: 400.,
                    height: 300.,
                })
            })),
            ..Default::default()
        });
        let rect = CanvasRect {
            left: 500.,
            right: 550.,
            top: 0.,
            bottom: 40.,
        };
        let search = control
            .reveal(
                rect,
                Some(ViewportPadding::uniform(0.)),
                ViewportReason::FindInPage,
            )
            .unwrap();
        assert_eq!(search.reason, ViewportReason::FindInPage);
        assert_eq!(search.viewport.x, -150.);
        let rect = CanvasRect {
            left: 0.,
            right: 50.,
            top: 0.,
            bottom: 40.,
        };
        let focus = control
            .reveal(
                rect,
                Some(ViewportPadding::uniform(0.)),
                ViewportReason::FocusIn,
            )
            .unwrap();
        assert_eq!(focus.reason, ViewportReason::FocusIn);
        assert_eq!(focus.viewport.x, 0.);
    }

    #[test]
    fn canvas_stroke_sector_uses_clockwise_angles_and_dead_zone() {
        use crate::motion::{SectorOptions, sector_of};
        assert_eq!(sector_of(0., -40., 4, SectorOptions::default()), Some(0));
        assert_eq!(sector_of(40., 2., 4, SectorOptions::default()), Some(1));
        assert_eq!(sector_of(0., 40., 4, SectorOptions::default()), Some(2));
        assert_eq!(sector_of(-40., 0., 4, SectorOptions::default()), Some(3));
        assert_eq!(sector_of(30., -30., 8, SectorOptions::default()), Some(1));
        assert_eq!(sector_of(3., 4., 8, SectorOptions::default()), None);
        assert_eq!(
            sector_of(
                3.,
                4.,
                8,
                SectorOptions {
                    dead_zone: 2.,
                    ..SectorOptions::default()
                }
            ),
            Some(3)
        );
    }

    #[test]
    fn native_world_coordinates_share_one_translation_and_scale() {
        let mut world = create_viewport(ViewportOptions::default());
        world
            .set_viewport(
                Viewport {
                    x: 5.,
                    y: 6.,
                    zoom: 2.,
                },
                ViewportReason::Imperative,
            )
            .unwrap();
        assert_eq!(
            world.to_screen(Point { x: 0., y: 0. }),
            Point { x: 5., y: 6. }
        );
        assert_eq!(
            world.to_screen(Point { x: 2., y: 3. }),
            Point { x: 9., y: 12. }
        );
    }
}
