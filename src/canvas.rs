//! Upstream `foundation/canvas/viewport.ts` and `foundation/canvas/connect.ts`.
//!
//! ```
//! # use gpui_ui_sdk::canvas::{ViewportOptions, create_viewport};
//! # use gpui_ui_sdk::kernel::ChangeOptions;
//! let mut viewport = create_viewport(ViewportOptions::default());
//! viewport.zoom_by(1.25, None, ChangeOptions::default());
//! ```
//!
//! GPUI surfaces provide measured window bounds and native scroll and pinch
//! events. A typed reader and writer specify the viewport field. App search
//! can reveal a canvas box because GPUI has no browser find-in-page surface.
//! Pass a [`ViewportReason`] or [`ChangeOptions`] with a [`PlatformInput`] to
//! commands. The default reason is imperative, except for reveal (focus in).

use std::rc::Rc;

use crate::{direct_manipulation::ResizeBox, kernel::ChangeOptions, layout::Point};
use gpui::PlatformInput;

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

impl CanvasRect {
    fn finite(self) -> bool {
        [self.left, self.top, self.right, self.bottom]
            .into_iter()
            .all(f64::is_finite)
    }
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
    /// Reads the clipping surface's measured window bounds. Without a surface,
    /// geometry defaults to zero and wheel, pinch and pointer presses are ignored.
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
        viewport: Viewport::default(),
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

type Details = ChangeOptions<ViewportReason, PlatformInput>;

impl From<ViewportReason> for Details {
    fn from(reason: ViewportReason) -> Self {
        Self {
            reason: Some(reason),
            event: None,
        }
    }
}

/// A requested transform and its originating input, if any.
#[derive(Clone, Debug)]
pub struct ViewportChange {
    /// New viewport transform.
    pub viewport: Viewport,
    /// Source of the change.
    pub reason: ViewportReason,
    /// The initiating GPUI event.
    pub event: Option<PlatformInput>,
}

#[derive(Clone, Copy, Debug)]
struct ViewportGesture {
    press: Point,
    center: Point,
    distance: f64,
    viewport: Viewport,
}

/// A viewport with its window-relative surface and active pan or pinch input.
#[derive(Clone, Debug)]
pub struct CanvasViewport {
    viewport: Viewport,
    pointers: Vec<(u64, Point)>,
    gesture: Option<ViewportGesture>,
    panning: bool,
    pub(crate) space_held: bool,
    options: ViewportOptions,
}

impl CanvasViewport {
    /// The current viewport state.
    #[must_use]
    pub fn get(&self) -> Viewport {
        self.options
            .key
            .as_ref()
            .map_or(self.viewport, |key| (key.read)())
    }

    fn measured(&self) -> Option<ResizeBox> {
        self.options.surface.as_ref()?()
    }

    fn surface(&self) -> ResizeBox {
        self.measured().unwrap_or_default()
    }

    fn apply(&mut self, next: Viewport, details: Details) -> Option<ViewportChange> {
        if next == self.get() {
            return None;
        }
        let change = ViewportChange {
            event: details.event,
            viewport: next,
            reason: details.reason.unwrap_or(ViewportReason::Imperative),
        };
        if let Some(set) = &self.options.set {
            if !set(next, change.clone()) {
                return None;
            }
        } else if let Some(key) = &self.options.key {
            (key.write)(next);
        }
        self.viewport = next;
        Some(change)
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
        let surface = self.surface();
        Point {
            x: local.x + surface.x,
            y: local.y + surface.y,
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
        let view = self.get();
        let surface = self.surface();
        CanvasRect {
            left: -view.x / view.zoom,
            top: -view.y / view.zoom,
            right: (surface.width - view.x) / view.zoom,
            bottom: (surface.height - view.y) / view.zoom,
        }
    }

    /// Replaces the transform while keeping the configured zoom limits.
    pub fn set_viewport(
        &mut self,
        viewport: Viewport,
        details: impl Into<Details>,
    ) -> Option<ViewportChange> {
        let (min, max) = self.zoom_limits();
        self.apply(
            Viewport::checked(viewport.offset(), viewport.zoom, min, max)?,
            details.into(),
        )
    }

    /// Pans by screen pixels.
    pub fn pan_by(&mut self, delta: Point, details: impl Into<Details>) -> Option<ViewportChange> {
        let mut next = self.get();
        next.x += delta.x;
        next.y += delta.y;
        self.set_viewport(next, details)
    }

    /// Sets zoom around a window point, defaulting to the surface center.
    pub fn zoom_to(
        &mut self,
        zoom: f64,
        anchor: Option<Point>,
        details: impl Into<Details>,
    ) -> Option<ViewportChange> {
        let view = self.get();
        let local = self.anchor(anchor);
        let (min, max) = self.zoom_limits();
        let zoom = Viewport::checked(view.offset(), zoom, min, max)?.zoom;
        let scale = zoom / view.zoom;
        self.set_viewport(
            Viewport {
                x: local.x - (local.x - view.x) * scale,
                y: local.y - (local.y - view.y) * scale,
                zoom,
            },
            details,
        )
    }

    /// Multiplies zoom around a window point, defaulting to the surface center.
    pub fn zoom_by(
        &mut self,
        factor: f64,
        anchor: Option<Point>,
        details: impl Into<Details>,
    ) -> Option<ViewportChange> {
        self.zoom_to(self.get().zoom * factor, anchor, details)
    }

    /// Centers a canvas rectangle in the available room. Defaults to 32 pixels of padding and at most 100% zoom.
    pub fn fit(
        &mut self,
        rect: impl Into<CanvasRect>,
        padding: Option<ViewportPadding>,
        max_zoom: Option<f64>,
        details: impl Into<Details>,
    ) -> Option<ViewportChange> {
        let rect = rect.into();
        if !rect.finite() {
            return None;
        }
        let padding = padding.unwrap_or_else(|| ViewportPadding::uniform(32.));
        let surface = self.surface();
        let room_x = surface.width - padding.left - padding.right;
        let room_y = surface.height - padding.top - padding.bottom;
        let width = (rect.right - rect.left).max(1.);
        let height = (rect.bottom - rect.top).max(1.);
        let zoom = (room_x / width)
            .min(room_y / height)
            .min(max_zoom.unwrap_or(1.));
        let (min_zoom, max_zoom) = self.zoom_limits();
        let zoom = Viewport::checked(Point::default(), zoom, min_zoom, max_zoom)?.zoom;
        self.set_viewport(
            Viewport {
                x: padding.left + room_x / 2. - (rect.left + width / 2.) * zoom,
                y: padding.top + room_y / 2. - (rect.top + height / 2.) * zoom,
                zoom,
            },
            details,
        )
    }

    /// Pans as little as possible to reveal a rectangle, centering oversized axes.
    pub fn reveal(
        &mut self,
        rect: impl Into<CanvasRect>,
        padding: Option<ViewportPadding>,
        details: impl Into<Details>,
    ) -> Option<ViewportChange> {
        let rect = rect.into();
        if !rect.finite() {
            return None;
        }
        let zoom = self.get().zoom;
        let seen = self.visible();
        let pad = padding.unwrap_or_else(|| ViewportPadding::uniform(24.));
        let shift = |low: f64, high: f64, start: f64, end: f64| {
            if high - low > end - start {
                (start + end) / 2. - (low + high) / 2.
            } else if low < start {
                start - low
            } else if high > end {
                end - high
            } else {
                0.
            }
        };
        let delta = Point {
            x: shift(
                rect.left,
                rect.right,
                seen.left + pad.left / zoom,
                seen.right - pad.right / zoom,
            ) * zoom,
            y: shift(
                rect.top,
                rect.bottom,
                seen.top + pad.top / zoom,
                seen.bottom - pad.bottom / zoom,
            ) * zoom,
        };
        if delta == Point::default() {
            return None;
        }
        let mut details = details.into();
        details.reason.get_or_insert(ViewportReason::FocusIn);
        self.pan_by(delta, details)
    }

    /// Pans with a scroll event or zooms at the pointer when Control or Command is held.
    /// Consumes the native default even if the owner refuses or the zoom is at a limit.
    pub fn wheel(
        &mut self,
        event: &gpui::ScrollEvent,
        window: &mut gpui::Window,
    ) -> Option<ViewportChange> {
        self.measured()?;
        window.prevent_default();
        let delta = event.delta.pixel_delta(gpui::px(16.));
        let details = Details {
            reason: Some(ViewportReason::Wheel),
            event: Some(PlatformInput::Scroll(event.clone())),
        };
        // GPUI reports content displacement, the opposite of DOM wheel deltas.
        if event.modifiers.control || event.modifiers.platform {
            self.zoom_by(
                (f64::from(delta.y).clamp(-50., 50.) * 0.01).exp(),
                Some(pan::screen(event.position)),
                details,
            )
        } else {
            self.pan_by(pan::screen(delta), details)
        }
    }

    /// Applies a native trackpad magnification delta at the gesture position.
    pub fn pinch(&mut self, event: &gpui::PinchEvent) -> Option<ViewportChange> {
        self.measured()?;
        self.zoom_by(
            1. + f64::from(event.delta),
            Some(pan::screen(event.position)),
            Details {
                reason: Some(ViewportReason::Pinch),
                event: Some(PlatformInput::Pinch(event.clone())),
            },
        )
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
        let zoom = match stroke.key_char.as_deref().unwrap_or(&stroke.key) {
            "+" | "=" => self.get().zoom * 1.25,
            "-" | "_" => self.get().zoom * 0.8,
            "0" => 1.,
            _ => return (false, None),
        };
        window.prevent_default();
        let change = self.zoom_to(
            zoom,
            at,
            Details {
                reason: Some(ViewportReason::ZoomKey),
                event: Some(PlatformInput::KeyDown(event.clone())),
            },
        );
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
    pub(crate) fn set_space_held(&mut self, held: bool) {
        self.space_held = held;
    }

    /// Whether a pan is active or armed.
    #[must_use]
    pub fn is_panning(&self) -> bool {
        self.panning || self.space_held
    }

    /// Starts a gesture on the measured surface. Use zero for the mouse and
    /// the host ID for touches. Route only primary and middle mouse presses.
    /// Prevent the default action if accepted. `allowed` marks empty space
    /// or a middle press. Space held by [`Self::bind_pan`] also permits a pan.
    #[doc(alias = "pointerdown")]
    pub fn pointer_down(&mut self, id: u64, screen: Point, allowed: bool) -> bool {
        if self.measured().is_none()
            || !(screen.finite() && (allowed || self.space_held))
            || self.pointers.iter().any(|(pointer, _)| *pointer == id)
        {
            return false;
        }
        self.pointers.push((id, screen));
        self.rebase();
        true
    }

    /// Updates a pressed pointer, preserving the canvas point under a pinch center.
    /// Mouse input uses pointer ID zero. Raw touch input uses its native ID.
    pub fn pointer_move(&mut self, event: PlatformInput) -> Option<ViewportChange> {
        let (id, screen) = match &event {
            PlatformInput::MouseMove(event) => (0, pan::screen(event.position)),
            PlatformInput::Touch(event) if event.phase == gpui::TouchPhase::Moved => {
                (event.id.0, pan::screen(event.position))
            }
            _ => return None,
        };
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
            || (screen.x - gesture.press.x)
                .abs()
                .max((screen.y - gesture.press.y).abs())
                >= f64::from(crate::drag_and_drop::DRAG_THRESHOLD);
        if self.pointers.len() > 1 && gesture.distance > 0. {
            let (min, max) = self.zoom_limits();
            let zoom = Viewport::checked(
                Point::default(),
                gesture.viewport.zoom * (distance / gesture.distance),
                min,
                max,
            )?
            .zoom;
            let surface = self.surface();
            let canvas = gesture.viewport.to_canvas(Point {
                x: gesture.center.x - surface.x,
                y: gesture.center.y - surface.y,
            });
            self.set_viewport(
                Viewport {
                    x: center.x - surface.x - canvas.x * zoom,
                    y: center.y - surface.y - canvas.y * zoom,
                    zoom,
                },
                Details {
                    reason: Some(ViewportReason::Pinch),
                    event: Some(event),
                },
            )
        } else {
            let origin = gesture.viewport.offset();
            self.set_viewport(
                Viewport {
                    x: origin.x + dx,
                    y: origin.y + dy,
                    zoom: gesture.viewport.zoom,
                },
                Details {
                    reason: Some(ViewportReason::Drag),
                    event: Some(event),
                },
            )
        }
    }

    /// Releases or cancels one pointer. Suppress the click only after the last panning pointer lifts.
    pub fn pointer_up(&mut self, id: u64) -> bool {
        let Some(index) = self.pointers.iter().position(|(pointer, _)| *pointer == id) else {
            return false;
        };
        self.pointers.remove(index);
        self.rebase();
        self.pointers.is_empty() && std::mem::take(&mut self.panning)
    }

    /// Clears gesture and Space state after cancellation or focus loss.
    pub fn cancel(&mut self) {
        self.pointers.clear();
        self.gesture = None;
        self.panning = false;
        self.space_held = false;
    }

    fn zoom_limits(&self) -> (f64, f64) {
        let max = self.options.max_zoom.as_ref().map_or(4., |get| get());
        let min = self.options.min_zoom.as_ref().map_or(0.1, |get| get());
        (min, max)
    }

    fn local(&self, screen: Point) -> Point {
        let surface = self.surface();
        Point {
            x: screen.x - surface.x,
            y: screen.y - surface.y,
        }
    }

    fn anchor(&self, screen: Option<Point>) -> Point {
        screen.map_or_else(
            || {
                let surface = self.surface();
                Point {
                    x: surface.width / 2.,
                    y: surface.height / 2.,
                }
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
                // Contact changes rebase the transform, but click suppression still
                // measures movement from the first press of the whole gesture.
                press: self.gesture.map_or(center, |gesture| gesture.press),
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

    fn surface() -> ViewportOptions {
        ViewportOptions {
            surface: Some(Rc::new(|| Some(ResizeBox::default()))),
            ..Default::default()
        }
    }

    fn moved(id: u64, point: Point) -> PlatformInput {
        PlatformInput::Touch(gpui::TouchEvent {
            id: gpui::TouchId(id),
            phase: gpui::TouchPhase::Moved,
            position: gpui::point(gpui::px(point.x as f32), gpui::px(point.y as f32)),
            ..Default::default()
        })
    }

    #[test]
    fn viewport_moves_before_the_click_threshold_and_consumes_only_the_last_release() {
        let mut view = create_viewport(surface());
        let at = |x| Point { x, y: 10. };
        assert!(view.pointer_down(1, at(10.), true));
        let first = view.pointer_move(moved(1, at(12.))).unwrap();
        assert_eq!(first.reason, ViewportReason::Drag);
        assert!(matches!(first.event, Some(PlatformInput::Touch(e)) if e.id.0 == 1));
        assert_eq!(view.get().x, 2.);
        assert!(!view.is_panning());
        assert!(!view.pointer_up(1));
        assert!(view.pointer_down(1, at(10.), true));
        assert!(view.pointer_down(2, at(20.), true));
        let pinch = view.pointer_move(moved(2, at(30.))).unwrap();
        assert_eq!(pinch.reason, ViewportReason::Pinch);
        assert!(matches!(pinch.event, Some(PlatformInput::Touch(e)) if e.id.0 == 2));
        assert!(!view.pointer_up(1));
        assert!(view.is_panning());
        let resumed = view.pointer_move(moved(2, at(31.))).unwrap();
        assert_eq!(resumed.reason, ViewportReason::Drag);
        assert_eq!(resumed.viewport.x, pinch.viewport.x + 1.);
        assert!(view.pointer_up(2));
    }

    #[test]
    fn visible_reads_one_live_transform_and_surface_per_snapshot() {
        let reads = Rc::new(Cell::new(0));
        let measures = Rc::new(Cell::new(0));
        let view = create_viewport(ViewportOptions {
            key: Some(ViewportKey::new(
                {
                    let reads = reads.clone();
                    move || {
                        reads.set(reads.get() + 1);
                        Viewport {
                            x: 10.,
                            y: -4.,
                            zoom: 2.,
                        }
                    }
                },
                |_| unreachable!(),
            )),
            surface: Some(Rc::new({
                let measures = measures.clone();
                move || {
                    let n = measures.get();
                    measures.set(n + 1);
                    Some(ResizeBox {
                        x: 50.,
                        y: 15.,
                        width: 100. + f64::from(n) * 20.,
                        height: 80.,
                    })
                }
            })),
            ..Default::default()
        });
        assert_eq!(reads.get(), 0);
        for right in [45., 55.] {
            assert_eq!(
                view.visible(),
                CanvasRect {
                    left: -5.,
                    top: 2.,
                    right,
                    bottom: 42.
                }
            );
        }
        assert_eq!((reads.get(), measures.get()), (2, 2));
    }

    #[test]
    fn rebasing_after_a_stationary_second_contact_keeps_the_original_click_origin() {
        let mut view = create_viewport(surface());
        let at = |x| Point { x, y: 10. };
        assert!(view.pointer_down(1, at(10.), true));
        view.pointer_move(moved(1, at(12.))).unwrap();
        assert!(view.pointer_down(2, at(20.), true));
        assert!(!view.pointer_up(2));
        view.pointer_move(moved(1, at(13.))).unwrap();
        assert_eq!(view.get().x, 3.);
        assert!(view.pointer_up(1));
    }

    #[test]
    fn fit_uses_one_canvas_unit_for_an_inverted_axis() {
        let mut view = create_viewport(ViewportOptions {
            surface: Some(Rc::new(|| {
                Some(ResizeBox {
                    width: 100.,
                    height: 80.,
                    ..Default::default()
                })
            })),
            ..Default::default()
        });
        view.fit(
            CanvasRect {
                left: 20.,
                right: 10.,
                top: 5.,
                bottom: 45.,
            },
            Some(ViewportPadding::default()),
            None,
            ChangeOptions::default(),
        )
        .unwrap();
        assert_eq!(
            view.get(),
            Viewport {
                x: 29.5,
                y: 15.,
                zoom: 1.
            }
        );
    }

    #[test]
    fn viewport_pan_and_reveal_follow_live_limits() {
        let max = Rc::new(Cell::new(3.));
        let mut view = create_viewport(ViewportOptions {
            max_zoom: Some(Rc::new({
                let max = max.clone();
                move || max.get()
            })),
            ..Default::default()
        });
        view.zoom_to(2., None, ViewportReason::Imperative).unwrap();
        max.set(1.);
        view.pan_by(Point { x: 5., y: 1. }, ViewportReason::Imperative)
            .unwrap();
        assert_eq!(view.get().zoom, 1.);
        max.set(0.75);
        view.pan_by(Point::default(), ChangeOptions::default())
            .unwrap();
        assert_eq!(view.get().zoom, 0.75);
        max.set(0.5);
        view.reveal(
            CanvasRect::default(),
            Some(ViewportPadding::default()),
            ViewportReason::FocusIn,
        )
        .unwrap();
        assert_eq!(
            view.get(),
            Viewport {
                x: 0.,
                y: 0.,
                zoom: 0.5
            }
        );
    }

    #[test]
    fn missing_live_surface_refuses_input() {
        let mut view = create_viewport(ViewportOptions {
            surface: Some(Rc::new(|| None)),
            ..Default::default()
        });
        assert!(!view.pointer_down(1, Point::default(), true));
        assert!(
            view.pinch(&gpui::PinchEvent {
                delta: 0.25,
                ..Default::default()
            })
            .is_none()
        );
    }

    #[test]
    fn viewport_forwards_native_input_and_operation_defaults_to_the_owner() {
        let mut view = create_viewport(ViewportOptions {
            set: Some(Rc::new(|_, change| {
                match change.reason {
                    ViewportReason::Pinch => assert!(
                        matches!(change.event, Some(PlatformInput::Pinch(e)) if e.delta == 0.5)
                    ),
                    ViewportReason::Drag => assert!(
                        matches!(change.event, Some(PlatformInput::MouseMove(e)) if e.modifiers.shift)
                    ),
                    ViewportReason::FindInPage => {
                        assert!(matches!(change.event, Some(PlatformInput::Scroll(_))))
                    }
                    ViewportReason::FocusIn | ViewportReason::Imperative => {
                        assert!(change.event.is_none())
                    }
                    other => panic!("unexpected {other:?}"),
                }
                true
            })),
            ..surface()
        });
        let event = gpui::PinchEvent {
            delta: 0.5,
            ..Default::default()
        };
        assert_eq!(view.pinch(&event).unwrap().viewport.zoom, 1.5);
        assert!(view.pointer_down(0, Point::default(), true));
        let mut moved = gpui::MouseMoveEvent::default();
        moved.modifiers.shift = true;
        moved.position.x = gpui::px(5.);
        view.pointer_move(PlatformInput::MouseMove(moved)).unwrap();
        assert!(view.pointer_up(0));
        view.fit(
            CanvasRect::default(),
            None,
            None,
            ChangeOptions {
                reason: Some(ViewportReason::FindInPage),
                event: Some(PlatformInput::Scroll(Default::default())),
            },
        )
        .unwrap();
        let focus = view
            .reveal(CanvasRect::default(), None, ChangeOptions::default())
            .unwrap();
        assert_eq!(focus.reason, ViewportReason::FocusIn);
        assert_eq!(
            view.zoom_by(2., None, ChangeOptions::default())
                .unwrap()
                .reason,
            ViewportReason::Imperative
        );
        view.zoom_by(0., None, ChangeOptions::default()).unwrap();
        assert_eq!(view.get().zoom, 0.1);
    }

    #[test]
    fn viewport_uses_the_first_two_pressed_pointers_and_releases_its_anchor() {
        let mut canvas = create_viewport(surface());
        let point = |x| Point { x, y: 20. };
        assert!(canvas.pointer_down(20, point(20.), true));
        assert!(canvas.pointer_down(40, point(40.), true));
        let anchor = canvas.to_canvas(point(30.));
        assert_eq!(
            canvas.pointer_move(moved(40, point(50.))).unwrap().reason,
            ViewportReason::Pinch
        );
        assert_eq!(canvas.to_screen(anchor), point(35.));
        assert_eq!(canvas.get().zoom, 1.5);

        assert!(canvas.pointer_down(5, point(80.), true));
        let after_third = canvas.pointer_move(moved(5, point(83.))).unwrap();
        assert_eq!(after_third.viewport.zoom, 1.5);
        assert!(!canvas.pointer_up(5));
        assert!(!canvas.pointer_up(20));
        assert_eq!(
            canvas.pointer_move(moved(40, point(60.))).unwrap().reason,
            ViewportReason::Drag
        );
        canvas.cancel();
        assert!(!canvas.is_panning());
        assert!(canvas.pointer_move(moved(40, point(70.))).is_none());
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
        view.fit(
            rect,
            Some(ViewportPadding::uniform(0.)),
            None,
            ViewportReason::Imperative,
        )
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
