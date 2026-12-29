use super::{
    AnnouncementPriority, Change, DraftKey, Gesture, Input, Keystroke, Pointer,
    can_start_or_recover_lost_release,
};
use crate::layout::Point;
use std::{borrow::Cow, collections::BTreeMap, rc::Rc};

type Boxes = BTreeMap<String, ResizeBox>;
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
    /// Reads and writes the current resize preview in the owner's state.
    pub draft: Option<DraftKey<ResizeDraft>>,
    /// Initial geometry keyed by stable box identifier.
    pub boxes: BTreeMap<String, ResizeBox>,
    /// Reads live owner geometry instead of the initial boxes when controlled.
    pub read_boxes: Option<Rc<dyn Fn() -> Boxes>>,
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
    /// Delivers the formatted message after an accepted change.
    pub announce: Option<Rc<dyn Fn(String, AnnouncementPriority)>>,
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
pub(crate) struct ResizeLimits {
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
pub(crate) fn resize_box(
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
        } else if limits.aspect.is_some() {
            2. * (anchor - low).min(high - anchor)
        } else {
            high - origin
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

#[derive(Debug)]
pub(crate) struct ResizePress {
    pub(crate) key: String,
    pub(crate) handle: Option<ResizeHandle>,
    from: ResizeBox,
    pub(crate) gesture: Gesture,
}

/// Pointer and keyboard resizing of named rectangles, with a separate preview.
#[derive(Debug, Default)]
pub struct Resize {
    pub(crate) press: Option<ResizePress>,
    draft: Option<ResizeDraft>,
    options: ResizeOptions,
}

/// Creates arbitrary-box resize state. Invalid starting boxes are omitted.
#[doc(alias = "createResize")]
pub fn create_resize(options: impl Into<ResizeOptions>) -> Resize {
    let mut options = options.into();
    options.boxes.retain(|_, rect| rect.valid());
    Resize {
        options,
        press: None,
        draft: None,
    }
}

impl Drop for Resize {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Resize {
    /// The current committed boxes, including changes made by a controlled owner.
    #[must_use]
    pub fn boxes(&self) -> Cow<'_, BTreeMap<String, ResizeBox>> {
        self.options
            .read_boxes
            .as_ref()
            .map_or(
                Cow::Borrowed(&self.options.boxes),
                |read| Cow::Owned(read()),
            )
    }

    /// A box as shown, including any gesture preview.
    #[must_use]
    pub fn r#box(&self, key: &str) -> Option<ResizeBox> {
        self.style(key).or_else(|| self.box_style(key))
    }

    /// The handle actively dragging this box.
    #[must_use]
    pub fn dragging(&self, key: &str) -> Option<ResizeHandle> {
        self.draft()
            .filter(|draft| draft.key == key)
            .map(|draft| draft.handle)
    }

    /// Committed geometry to use as the element's position and size.
    #[must_use]
    #[doc(alias = "boxStyle")]
    pub fn box_style(&self, key: &str) -> Option<ResizeBox> {
        self.boxes().get(key).copied()
    }

    /// Preview geometry to apply while a box is being dragged.
    #[must_use]
    pub fn style(&self, key: &str) -> Option<ResizeBox> {
        self.draft()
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
    pub fn draft(&self) -> Option<Cow<'_, ResizeDraft>> {
        if let Some(draft) = &self.options.draft {
            (draft.read)().map(Cow::Owned)
        } else {
            self.draft.as_ref().map(Cow::Borrowed)
        }
    }

    fn disabled(&self, key: &str) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(key))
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

    /// Presses an existing box's body or handle. Route each press to its innermost part once.
    pub fn pointerdown(&mut self, key: &str, handle: ResizeHandle, event: Pointer) -> bool {
        let Some(from) = self.box_style(key) else {
            return false;
        };
        self.press(key, Some(handle), from, event)
    }

    /// Draws from a model-space corner after crossing the screen-space threshold.
    #[doc(alias = "surfacePointerdown")]
    pub fn surface_pointerdown(&mut self, key: &str, origin: Point, event: Pointer) -> bool {
        self.press(key, None, ResizeBox::between(origin, origin), event)
    }

    fn press(
        &mut self,
        key: &str,
        handle: Option<ResizeHandle>,
        from: ResizeBox,
        event: Pointer,
    ) -> bool {
        if !event.position.finite()
            || !from.valid()
            || !can_start_or_recover_lost_release(
                self.press.as_ref().map(|press| &press.gesture),
                event,
            )
        {
            return false;
        }
        self.cancel();
        if self.disabled(key) {
            return false;
        }
        self.press = Some(ResizePress {
            key: key.into(),
            handle,
            from,
            gesture: Gesture::new(event, false),
        });
        true
    }

    fn publish(&mut self, draft: Option<ResizeDraft>, event: Pointer) {
        self.draft = draft;
        if let Some(key) = &self.options.draft {
            (key.write)(self.draft.as_ref());
        }
        if let Some(changed) = &self.options.on_draft_change {
            changed(self.draft.as_ref(), event);
        }
    }

    /// Updates the preview for a move from the owning pointer.
    pub fn drag(&mut self, event: Pointer) -> bool {
        self.drag_with(event, 1., ResizeLimits::default(), |_| {}, |_| {})
    }

    pub(crate) fn drag_with(
        &mut self,
        event: Pointer,
        scale: f64,
        limits: ResizeLimits,
        started: impl FnOnce(ResizeDraft),
        snap: impl FnOnce(&mut ResizeDraft),
    ) -> bool {
        let Some(press) = self.press.as_mut() else {
            return false;
        };
        if !event.position.finite() || !press.gesture.update(event) {
            return false;
        }
        let offset = press.gesture.offset(event);
        let key = press.key.clone();
        let from = press.from;
        let pressed = press.handle;
        if self.draft.is_none() {
            let initial = ResizeDraft {
                key: key.clone(),
                handle: pressed.unwrap_or(ResizeHandle::Se),
                r#box: from,
                guides: Vec::new(),
            };
            self.publish(Some(initial.clone()), event);
            started(initial);
        }
        let scale = self.options.scale.as_ref().map_or(scale, |scale| scale());
        if !scale.is_finite() || scale <= 0. {
            return false;
        }
        let delta = Point {
            x: offset.x / scale,
            y: offset.y / scale,
        };
        let handle = pressed.unwrap_or(match (delta.x < 0., delta.y < 0.) {
            (true, true) => ResizeHandle::Nw,
            (true, false) => ResizeHandle::Sw,
            (false, true) => ResizeHandle::Ne,
            (false, false) => ResizeHandle::Se,
        });
        let mut limits = self.resolve_limits(&key, limits);
        if limits.aspect.is_none() && event.modifiers.shift {
            limits.aspect = if pressed.is_none() {
                Some(1.)
            } else if from.width > 0. && from.height > 0. {
                Some(from.width / from.height)
            } else {
                None
            };
        }
        let Some(rect) = resize_box(from, handle, delta, limits) else {
            return false;
        };
        let mut draft = ResizeDraft {
            key: key.clone(),
            handle,
            r#box: rect,
            guides: Vec::new(),
        };
        if let Some(policy) = &self.options.snap {
            policy(&mut draft, event);
        }
        snap(&mut draft);
        draft.key = key;
        draft.handle = handle;
        if !draft.r#box.valid() {
            return false;
        }
        self.publish(Some(draft), event);
        true
    }

    /// Clears a preview and commits its rounded geometry on release.
    pub fn finish_drag(&mut self, event: Pointer) -> Option<ResizeChange> {
        self.finish_with(event, 1.)
    }

    pub(crate) fn finish_with(&mut self, event: Pointer, grid: f64) -> Option<ResizeChange> {
        self.press
            .as_ref()
            .filter(|press| press.gesture.matches(event))?;
        self.press = None;
        let draft = self.take_draft()?;
        let ResizeDraft {
            key,
            handle,
            r#box: rect,
            ..
        } = draft;
        self.publish(None, event);
        let grid = self.options.step.as_ref().map_or(grid, |step| step());
        if !grid.is_finite() || grid <= 0. {
            return None;
        }
        let round = |value: f64| super::round_to_grid(value, grid);
        let rect = ResizeBox {
            x: round(rect.x),
            y: round(rect.y),
            width: round(rect.width),
            height: round(rect.height),
        };
        self.resize_to_with(
            &key,
            rect,
            Change::new(ResizeReason::Drag, Some(Input::Pointer(event))),
            handle,
        )
    }

    /// Discards the preview only when the canceled pointer owns the press.
    pub fn pointer_cancel(&mut self, event: Pointer) -> bool {
        if !self
            .press
            .as_ref()
            .is_some_and(|press| press.gesture.matches(event))
        {
            return false;
        }
        self.press = None;
        if self.take_draft().is_some() {
            self.publish(None, event);
        }
        true
    }

    fn take_draft(&mut self) -> Option<ResizeDraft> {
        let local = self.draft.take();
        self.options
            .draft
            .as_ref()
            .map_or_else(|| local, |draft| (draft.read)())
    }

    /// Discards the active gesture when its owner goes away.
    pub fn cancel(&mut self) -> bool {
        let Some(press) = &self.press else {
            return false;
        };
        self.pointer_cancel(press.gesture.down)
    }

    /// Sets a rectangle directly, including creating a new box.
    #[doc(alias = "resizeTo")]
    pub fn resize_to(&mut self, key: &str, rect: ResizeBox) -> Option<ResizeChange> {
        self.resize_to_with(
            key,
            rect,
            Change::new(ResizeReason::Imperative, None),
            ResizeHandle::Se,
        )
    }

    /// Sets a rectangle with explicit change details and announcement handle.
    pub fn resize_to_with(
        &mut self,
        key: &str,
        rect: ResizeBox,
        details: Change<'_, ResizeReason>,
        handle: ResizeHandle,
    ) -> Option<ResizeChange> {
        let current = self.boxes();
        if !rect.valid() || current.get(key) == Some(&rect) {
            return None;
        }
        if self.options.set.is_some() || self.options.read_boxes.is_some() {
            let mut next = current.into_owned();
            next.insert(key.into(), rect);
            if self
                .options
                .set
                .as_ref()
                .is_some_and(|set| !set(&next, details))
            {
                return None;
            }
            if self.options.read_boxes.is_none() {
                self.options.boxes = next;
            }
        } else {
            self.options.boxes.insert(key.into(), rect);
        }
        let label = self.options.label.as_ref().map(|label| label(key));
        let message = ResizeMessage {
            key,
            label: label.as_deref().unwrap_or(key),
            handle,
            r#box: rect,
        };
        let message = self
            .options
            .message
            .as_ref()
            .map_or_else(|| resize_message(message), |format| format(message));
        if let Some(announce) = &self.options.announce {
            announce(message, AnnouncementPriority::Assertive);
        }
        Some(ResizeChange {
            key: key.into(),
            handle,
            rect,
            reason: details.reason,
        })
    }

    /// Moves a handle by a displacement, respecting the configured limits.
    #[doc(alias = "resizeBy")]
    pub fn resize_by(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        delta: Point,
    ) -> Option<ResizeChange> {
        self.resize_by_with(
            key,
            handle,
            delta,
            Change::new(ResizeReason::Imperative, None),
        )
    }

    /// Moves a handle with explicit change details.
    pub fn resize_by_with(
        &mut self,
        key: &str,
        handle: ResizeHandle,
        delta: Point,
        details: Change<'_, ResizeReason>,
    ) -> Option<ResizeChange> {
        let from = self.box_style(key)?;
        if self.disabled(key) {
            return None;
        }
        let rect = resize_box(
            from,
            handle,
            delta,
            self.resolve_limits(key, ResizeLimits::default()),
        )?;
        self.resize_to_with(key, rect, details, handle)
    }

    /// Returns whether the key was consumed and any accepted change.
    pub fn keydown(
        &mut self,
        event: &Keystroke,
        key: &str,
        handle: ResizeHandle,
    ) -> (bool, Option<ResizeChange>) {
        self.keydown_with(event, key, handle, None, ResizeLimits::default())
    }

    pub(crate) fn keydown_with(
        &mut self,
        event: &Keystroke,
        key: &str,
        handle: ResizeHandle,
        steps: Option<(f64, f64)>,
        limits: ResizeLimits,
    ) -> (bool, Option<ResizeChange>) {
        let name = event.key.as_str();
        if name == "escape" && self.draft.is_some() {
            if let Some(press) = &self.press {
                self.pointer_cancel(press.gesture.last);
            }
            return (true, None);
        }
        let modifiers = event.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return (false, None);
        }
        let (sx, sy) = handle.axes();
        let size_key =
            sx.abs() + sy.abs() == 1. && matches!(name, "home" | "end" | "pageup" | "pagedown");
        let direction = super::direction(name);
        if !size_key
            && direction.is_none_or(|d| {
                (sx != 0. && sy == 0. && d.y != 0.) || (sy != 0. && sx == 0. && d.x != 0.)
            })
        {
            return (false, None);
        }
        let Some(from) = self.box_style(key).filter(|_| !self.disabled(key)) else {
            return (!size_key, None);
        };
        let step = self
            .options
            .step
            .as_ref()
            .map_or_else(|| steps.map_or(1., |pair| pair.0), |step| step());
        let large = || {
            self.options
                .large_step
                .as_ref()
                .map_or_else(|| steps.map_or(step * 10., |pair| pair.1), |step| step())
        };
        let delta = if let Some(direction) = direction {
            let amount = if modifiers.shift { large() } else { step };
            Point {
                x: direction.x * amount,
                y: direction.y * amount,
            }
        } else {
            let amount = match name {
                "home" => f64::NEG_INFINITY,
                "end" => f64::INFINITY,
                "pageup" => large(),
                _ => -large(),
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
        };
        let Some(rect) = resize_box(from, handle, delta, self.resolve_limits(key, limits)) else {
            return (false, None);
        };
        (
            true,
            self.resize_to_with(
                key,
                rect,
                Change::new(ResizeReason::ResizeKey, Some(Input::Key(event))),
                handle,
            ),
        )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn bound_resize_renders_and_drops_the_owners_draft() {
        let draft = Rc::new(RefCell::new(None));
        let read = draft.clone();
        let write = draft.clone();
        let start = ResizeBox {
            x: 0.,
            y: 0.,
            width: 10.,
            height: 10.,
        };
        let mut resize = create_resize(ResizeOptions {
            boxes: Boxes::from([("a".into(), start)]),
            draft: Some(DraftKey {
                read: Rc::new(move || read.borrow().clone()),
                write: Rc::new(move |next| *write.borrow_mut() = next.cloned()),
            }),
            ..ResizeOptions::default()
        });
        let pointer = |x| Pointer::mouse(Point { x, y: 0. }, Default::default());
        assert!(resize.pointerdown("a", ResizeHandle::E, pointer(0.)));
        assert!(resize.drag(pointer(8.)));
        draft.borrow_mut().as_mut().unwrap().r#box.width = 25.2;
        assert_eq!(resize.r#box("a").unwrap().width, 25.2);
        assert_eq!(resize.finish_drag(pointer(8.)).unwrap().rect.width, 25.);
        assert!(draft.borrow().is_none());

        assert!(resize.pointerdown("a", ResizeHandle::E, pointer(0.)));
        assert!(resize.drag(pointer(8.)));
        *draft.borrow_mut() = None;
        assert_eq!(resize.r#box("a").unwrap().width, 25.);
        assert!(resize.finish_drag(pointer(8.)).is_none());
    }
}
