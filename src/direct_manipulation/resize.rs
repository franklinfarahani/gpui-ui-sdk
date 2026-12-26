use super::{Change, Input, Pointer, PointerKind};
use crate::layout::Point;
use std::{collections::BTreeMap, rc::Rc};

type ResizeSetter = Rc<dyn Fn(&BTreeMap<String, ResizeBox>, Change<'_, ResizeReason>) -> bool>;
type ResizeSizeLimit = Rc<dyn Fn(&str) -> Option<Point>>;
type ResizeBounds = Rc<dyn Fn(&str) -> Option<ResizeBox>>;
type ResizeAspect = Rc<dyn Fn(&str) -> Option<f64>>;
type ResizeScalar = Rc<dyn Fn() -> f64>;
type ResizeSnap = Rc<dyn Fn(&mut ResizeDraft, Pointer)>;
type ResizeDraftChange = Rc<dyn Fn(Option<&ResizeDraft>, Pointer)>;
type ResizeDisabled = Rc<dyn Fn(&str) -> bool>;
type ResizeLabel = Rc<dyn Fn(&str) -> String>;
type ResizeFormatter = Rc<dyn Fn(ResizeMessage<'_>) -> String>;

/// Initial boxes and policies for native box manipulation.
#[derive(Clone, Default)]
pub struct ResizeOptions {
    /// Writes the current resize preview to the primitive store.
    pub draft: Option<super::DraftWriter<ResizeDraft>>,
    /// Initial geometry keyed by stable box identifier.
    pub boxes: BTreeMap<String, ResizeBox>,
    /// Receives proposed geometry and can reject it.
    pub set: Option<ResizeSetter>,
    /// Minimum dimensions for a box.
    pub min: Option<ResizeSizeLimit>,
    /// Maximum dimensions for a box.
    pub max: Option<ResizeSizeLimit>,
    /// Containing rectangle for a box.
    pub bounds: Option<ResizeBounds>,
    /// Fixed width-to-height ratio for a box.
    pub aspect: Option<ResizeAspect>,
    /// Drop grid and keyboard step.
    pub step: Option<ResizeScalar>,
    /// Large keyboard step.
    #[doc(alias = "largeStep")]
    pub large_step: Option<ResizeScalar>,
    /// Screen pixels per coordinate unit.
    pub scale: Option<ResizeScalar>,
    /// Adjusts the preview and provides guides.
    pub snap: Option<ResizeSnap>,
    /// Observes the live preview from pickup to release.
    #[doc(alias = "onDraftChange")]
    pub on_draft_change: Option<ResizeDraftChange>,
    /// Rejects pointer and keyboard edits on a given box.
    pub disabled: Option<ResizeDisabled>,
    /// Accessible name for a box.
    pub label: Option<ResizeLabel>,
    /// Formats a completed resize for announcement.
    pub message: Option<ResizeFormatter>,
}

impl std::fmt::Debug for ResizeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResizeOptions")
            .field("boxes", &self.boxes)
            .finish_non_exhaustive()
    }
}

impl<I: IntoIterator<Item = (String, ResizeBox)>> From<I> for ResizeOptions {
    fn from(boxes: I) -> Self {
        Self {
            boxes: boxes.into_iter().collect(),
            ..Self::default()
        }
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
    pub(crate) fn valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width >= 0.0
            && self.height >= 0.0
            && (self.x + self.width).is_finite()
            && (self.y + self.height).is_finite()
    }

    pub(crate) fn origin(self) -> Point {
        Point {
            x: self.x,
            y: self.y,
        }
    }

    pub(crate) fn end(self) -> Point {
        Point {
            x: self.x + self.width,
            y: self.y + self.height,
        }
    }

    pub(crate) fn between(origin: Point, end: Point) -> Self {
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
    #[doc(alias = "n")]
    N,
    /// Right edge.
    #[doc(alias = "e")]
    E,
    /// Bottom edge.
    #[doc(alias = "s")]
    S,
    /// Left edge.
    #[doc(alias = "w")]
    W,
    /// Top right corner.
    #[doc(alias = "ne")]
    Ne,
    /// Top left corner.
    #[doc(alias = "nw")]
    Nw,
    /// Bottom right corner.
    #[doc(alias = "se")]
    Se,
    /// Bottom left corner.
    #[doc(alias = "sw")]
    Sw,
    /// Entire box.
    #[allow(non_camel_case_types)]
    r#move,
}

impl ResizeHandle {
    pub(crate) fn axes(self) -> (f64, f64) {
        use ResizeHandle::*;
        match self {
            N => (0., -1.),
            E => (1., 0.),
            S => (0., 1.),
            W => (-1., 0.),
            Ne => (1., -1.),
            Nw => (-1., -1.),
            Se => (1., 1.),
            Sw => (-1., 1.),
            r#move => (0., 0.),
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
    if handle == ResizeHandle::r#move {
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
    /// Starting horizontal coordinate.
    pub x1: f64,
    /// Starting vertical coordinate.
    pub y1: f64,
    /// Ending horizontal coordinate.
    pub x2: f64,
    /// Ending vertical coordinate.
    pub y2: f64,
}

/// The visible result of an active pointer gesture.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeDraft {
    /// Box identifier.
    pub key: String,
    /// Handle currently moving.
    pub handle: ResizeHandle,
    /// Previewed box.
    pub r#box: ResizeBox,
    /// Snap lines supplied by the caller.
    pub guides: Vec<SnapGuide>,
}

/// Why a box change was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeReason {
    /// Pointer drop.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard adjustment.
    #[doc(alias = "resize-key")]
    ResizeKey,
    /// A direct command.
    #[doc(alias = "imperative")]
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

/// A named box change for an announcement formatter.
#[derive(Clone, Copy, Debug)]
pub struct ResizeMessage<'a> {
    /// Stable box key.
    pub key: &'a str,
    /// Accessible box label.
    pub label: &'a str,
    /// Handle that moved.
    pub handle: ResizeHandle,
    /// Resulting box.
    pub r#box: ResizeBox,
}

/// Formats the default English resize announcement.
#[must_use]
#[doc(alias = "resizeMessage")]
pub fn resize_message(message: ResizeMessage<'_>) -> String {
    let ResizeMessage {
        label,
        handle,
        r#box: rect,
        ..
    } = message;
    if handle == ResizeHandle::r#move {
        format!("{label} moved to {}, {}.", rect.x, rect.y)
    } else {
        format!("{label} resized to {} by {}.", rect.width, rect.height)
    }
}

impl ResizeChange {
    /// Default English announcement using the accessible name of the box.
    #[must_use]
    pub fn message(&self, label: &str) -> String {
        resize_message(ResizeMessage {
            key: &self.key,
            label,
            handle: self.handle,
            r#box: self.rect,
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ResizePress {
    pub(crate) key: String,
    pub(crate) handle: Option<ResizeHandle>,
    from: ResizeBox,
    screen: Point,
    pointer: Option<(u64, PointerKind)>,
}

impl ResizePress {
    fn accepts(&self, event: Pointer) -> bool {
        self.pointer.map_or_else(
            || event.accepts(),
            |pointer| pointer == (event.id, event.kind),
        )
    }
}

/// Pointer and keyboard resizing of named rectangles, with a separate preview.
#[derive(Clone, Debug, Default)]
pub struct Resize {
    boxes: std::collections::BTreeMap<String, ResizeBox>,
    pub(crate) press: Option<ResizePress>,
    draft: Option<ResizeDraft>,
    options: ResizeOptions,
    event: Option<Pointer>,
}

/// Creates arbitrary-box resize state. Invalid starting boxes are omitted.
#[doc(alias = "createResize")]
pub fn create_resize(options: impl Into<ResizeOptions>) -> Resize {
    let mut options = options.into();
    let mut boxes = std::mem::take(&mut options.boxes);
    boxes.retain(|_, rect| rect.valid());
    Resize {
        boxes,
        options,
        ..Resize::default()
    }
}

impl Resize {
    /// The committed boxes.
    #[must_use]
    pub fn boxes(&self) -> &std::collections::BTreeMap<String, ResizeBox> {
        &self.boxes
    }

    /// A box as shown, including any gesture preview.
    #[must_use]
    pub fn r#box(&self, key: &str) -> Option<ResizeBox> {
        match &self.draft {
            Some(draft) if draft.key == key => Some(draft.r#box),
            _ => self.boxes.get(key).copied(),
        }
    }

    /// The handle actively dragging this box.
    #[must_use]
    pub fn dragging(&self, key: &str) -> Option<ResizeHandle> {
        self.draft
            .as_ref()
            .filter(|draft| draft.key == key)
            .map(|draft| draft.handle)
    }

    /// Committed geometry to use as the element's position and size.
    #[must_use]
    #[doc(alias = "boxStyle")]
    pub fn box_style(&self, key: &str) -> Option<ResizeBox> {
        self.boxes.get(key).copied()
    }

    /// Preview geometry to apply while a box is being dragged.
    #[must_use]
    pub fn style(&self, key: &str) -> Option<ResizeBox> {
        self.draft
            .as_ref()
            .filter(|draft| draft.key == key)
            .map(|draft| draft.r#box)
    }

    /// Native cursor for the handle's movement direction.
    #[must_use]
    #[doc(alias = "handleAttrs")]
    pub fn handle_attrs(&self, handle: ResizeHandle) -> gpui::CursorStyle {
        use gpui::CursorStyle;
        match handle {
            ResizeHandle::r#move => CursorStyle::OpenHand,
            ResizeHandle::N | ResizeHandle::S => CursorStyle::ResizeUpDown,
            ResizeHandle::E | ResizeHandle::W => CursorStyle::ResizeLeftRight,
            ResizeHandle::Nw | ResizeHandle::Se => CursorStyle::ResizeUpLeftDownRight,
            ResizeHandle::Ne | ResizeHandle::Sw => CursorStyle::ResizeUpRightDownLeft,
        }
    }

    /// The pending preview, including snap guides.
    #[must_use]
    pub fn draft(&self) -> Option<&ResizeDraft> {
        self.draft.as_ref()
    }

    /// Updates a pressed box from native pointer input and its configured policies.
    pub fn drag(&mut self, event: Pointer) -> bool {
        let Some(press) = self.press.as_mut().filter(|press| press.accepts(event)) else {
            return false;
        };
        if !event.position.finite() {
            return false;
        }
        press.pointer = Some((event.id, event.kind));
        let key = press.key.clone();
        let limits = self.resolve_limits(&key, ResizeLimits::default());
        let step = self.options.snap.clone();
        let changed = self.options.on_draft_change.clone();
        self.event = Some(event);
        let moved = self.pointer_move_with(
            event.position,
            self.options.scale.as_ref().map_or(1., |scale| scale()),
            event.modifiers.shift,
            limits,
            |initial| {
                if let Some(changed) = &changed {
                    changed(Some(&initial), event);
                }
            },
            |draft| {
                if let Some(snap) = &step {
                    snap(draft, event);
                }
            },
        );
        if moved && let Some(changed) = changed {
            changed(self.draft.as_ref(), event);
        }
        moved
    }

    /// Clears and commits a native pointer preview on the configured grid.
    pub fn finish_drag(&mut self, event: Pointer) -> Option<ResizeChange> {
        self.press.as_ref().filter(|press| press.accepts(event))?;
        self.event = Some(event);
        if self.draft.is_some()
            && let Some(changed) = &self.options.on_draft_change
        {
            changed(None, event);
        }
        let change = self.commit_on_grid(self.options.step.as_ref().map_or(1., |step| step()));
        self.event = None;
        change
    }

    /// Formats a completed change using the configured label and message.
    #[must_use]
    pub fn announcement(&self, change: &ResizeChange) -> String {
        let label = self
            .options
            .label
            .as_ref()
            .map_or_else(|| change.key.clone(), |label| label(&change.key));
        let message = ResizeMessage {
            key: &change.key,
            label: &label,
            handle: change.handle,
            r#box: change.rect,
        };
        self.options
            .message
            .as_ref()
            .map_or_else(|| resize_message(message), |format| format(message))
    }

    fn resolve_limits(&self, key: &str, fallback: ResizeLimits) -> ResizeLimits {
        ResizeLimits {
            min: self
                .options
                .min
                .as_ref()
                .and_then(|min| min(key))
                .unwrap_or(fallback.min),
            max: self
                .options
                .max
                .as_ref()
                .and_then(|max| max(key))
                .unwrap_or(fallback.max),
            bounds: self
                .options
                .bounds
                .as_ref()
                .and_then(|bounds| bounds(key))
                .or(fallback.bounds),
            aspect: self
                .options
                .aspect
                .as_ref()
                .and_then(|aspect| aspect(key))
                .or(fallback.aspect),
        }
    }

    /// Presses an existing box's body or handle, in screen pixels.
    pub fn pointerdown(&mut self, key: &str, handle: ResizeHandle, screen: Point) -> bool {
        let Some(&from) = self.boxes.get(key) else {
            return false;
        };
        self.press(key, Some(handle), from, screen)
    }

    /// Starts drawing a box from a canvas point after the pointer crosses the drag threshold.
    #[doc(alias = "surfacePointerdown")]
    pub fn surface_pointerdown(&mut self, key: &str, origin: Point, screen: Point) -> bool {
        self.press(key, None, ResizeBox::between(origin, origin), screen)
    }

    fn press(
        &mut self,
        key: &str,
        handle: Option<ResizeHandle>,
        from: ResizeBox,
        screen: Point,
    ) -> bool {
        if self.press.is_some()
            || !screen.finite()
            || !from.valid()
            || self
                .options
                .disabled
                .as_ref()
                .is_some_and(|disabled| disabled(key))
        {
            return false;
        }
        self.press = Some(ResizePress {
            key: key.into(),
            handle,
            from,
            screen,
            pointer: None,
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

    pub(crate) fn pointer_move_with(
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
            (true, true) => ResizeHandle::Nw,
            (true, false) => ResizeHandle::Sw,
            (false, true) => ResizeHandle::Ne,
            (false, false) => ResizeHandle::Se,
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
            r#box: rect,
            guides: Vec::new(),
        };
        snap(&mut draft);
        draft.key.clone_from(&press.key);
        draft.handle = handle;
        if !draft.r#box.valid() || self.draft.as_ref() == Some(&draft) {
            return false;
        }
        if self.draft.is_none() {
            let initial = ResizeDraft {
                key: press.key.clone(),
                handle: press.handle.unwrap_or(ResizeHandle::Se),
                r#box: press.from,
                guides: Vec::new(),
            };
            if let Some(write) = &self.options.draft {
                write(Some(&initial));
            }
            started(initial);
        }
        self.draft = Some(draft);
        if let Some(write) = &self.options.draft {
            write(self.draft.as_ref());
        }
        true
    }

    /// Rounds all four fields of the final preview, as the SDK does on drop.
    /// This can move a fixed edge or round a dimension below its minimum.
    pub(crate) fn commit_on_grid(&mut self, grid: f64) -> Option<ResizeChange> {
        self.press = None;
        let ResizeDraft {
            key,
            handle,
            r#box: rect,
            ..
        } = self.draft.take()?;
        if let Some(write) = &self.options.draft {
            write(None);
        }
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
        let draft = self.draft.take();
        if draft.is_some()
            && let Some(write) = &self.options.draft
        {
            write(None);
        }
        if draft.is_some()
            && let (Some(changed), Some(event)) = (&self.options.on_draft_change, self.event)
        {
            changed(None, event);
        }
        self.event = None;
        self.press.take().is_some()
    }

    /// Sets a rectangle directly, including creating a new box.
    #[doc(alias = "resizeTo")]
    pub fn resize_to(&mut self, key: &str, rect: ResizeBox) -> Option<ResizeChange> {
        self.set(key, rect, ResizeHandle::Se, ResizeReason::Imperative)
    }

    /// Moves a handle by the supplied canvas displacement, respecting limits.
    #[doc(alias = "resizeBy")]
    pub fn resize_by(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        delta: Point,
        limits: ResizeLimits,
    ) -> Option<ResizeChange> {
        let rect = resize_box(
            *self.boxes.get(key)?,
            handle,
            delta,
            self.resolve_limits(key, limits),
        )?;
        self.set(key, rect, handle, ResizeReason::Imperative)
    }

    /// Applies a GPUI key name. The result distinguishes consumed keys from committed changes.
    pub fn keydown(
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
        if self
            .options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(key))
        {
            return (false, None);
        }
        let limits = self.resolve_limits(key, limits);
        let steps = (
            self.options.step.as_ref().map_or(steps.0, |step| step()),
            self.options
                .large_step
                .as_ref()
                .map_or(steps.1, |step| step()),
        );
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
        (true, self.set(key, rect, handle, ResizeReason::ResizeKey))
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
        if let Some(set) = &self.options.set {
            let mut next = self.boxes.clone();
            next.insert(key.into(), rect);
            if !set(&next, Change::new(reason, self.event.map(Input::Pointer))) {
                return None;
            }
            self.boxes = next;
        } else {
            self.boxes.insert(key.into(), rect);
        }
        Some(ResizeChange {
            key: key.into(),
            handle,
            rect,
            reason,
        })
    }
}
