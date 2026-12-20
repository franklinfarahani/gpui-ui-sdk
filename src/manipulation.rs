//! Model contracts for pointer and keyboard manipulation.
//!
//! Feed window-relative input and measured bounds from a native view. Draft geometry
//! is exposed separately from committed state so views can render transient feedback.

use crate::layout::Point;
use gpui::{Keystroke, Modifiers};

mod area;
mod connect;
mod movement;
mod preview;

pub use area::*;
pub use connect::*;
pub use movement::*;
pub use preview::*;

/// A measured rectangle in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub left: f64,
    /// Top edge.
    pub top: f64,
    /// Right edge.
    pub right: f64,
    /// Bottom edge.
    pub bottom: f64,
}

impl Rect {
    /// Horizontal extent.
    #[must_use]
    pub fn width(self) -> f64 {
        self.right - self.left
    }

    /// Vertical extent.
    #[must_use]
    pub fn height(self) -> f64 {
        self.bottom - self.top
    }

    /// Center in window pixels.
    #[must_use]
    pub fn center(self) -> Point {
        Point {
            x: (self.left + self.right) / 2.0,
            y: (self.top + self.bottom) / 2.0,
        }
    }

    fn contains(self, p: Point) -> bool {
        p.x >= self.left && p.x <= self.right && p.y >= self.top && p.y <= self.bottom
    }
}

impl From<gpui::Bounds<gpui::Pixels>> for Rect {
    fn from(bounds: gpui::Bounds<gpui::Pixels>) -> Self {
        Self {
            left: f64::from(f32::from(bounds.left())),
            right: f64::from(f32::from(bounds.right())),
            top: f64::from(f32::from(bounds.top())),
            bottom: f64::from(f32::from(bounds.bottom())),
        }
    }
}

/// A keyed part measured by the caller, in traversal order.
#[derive(Clone, Debug, PartialEq)]
pub struct PartBounds {
    /// Stable part key.
    pub key: String,
    /// Window-relative bounds.
    pub rect: Rect,
}

/// Input device of a pointer gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    /// Mouse input, as reported by GPUI.
    #[default]
    Mouse,
    /// Touch input.
    Touch,
    /// Stylus input.
    Pen,
    /// Input with no device metadata.
    Unknown,
}

/// One sample of a pointer gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    /// Pointer identity, or zero for GPUI mouse input.
    pub id: u64,
    /// Device kind.
    pub kind: PointerKind,
    /// Window-relative pointer position.
    pub position: Point,
    /// Modifiers held during the sample.
    pub modifiers: Modifiers,
    /// Whether this is the device's primary pointer.
    pub primary: bool,
    /// Whether this is the main button on a press.
    pub main_button: bool,
    /// Whether an earlier handler prevented the press.
    pub prevented: bool,
}

impl Pointer {
    /// Creates a main-button mouse sample.
    #[must_use]
    pub fn mouse(position: Point, modifiers: Modifiers) -> Self {
        Self {
            id: 0,
            kind: PointerKind::Mouse,
            position,
            modifiers,
            primary: true,
            main_button: true,
            prevented: false,
        }
    }

    fn accepts(self) -> bool {
        self.main_button
            && !self.prevented
            && (self.primary || matches!(self.kind, PointerKind::Mouse | PointerKind::Unknown))
    }
}

impl From<&gpui::MouseDownEvent> for Pointer {
    fn from(event: &gpui::MouseDownEvent) -> Self {
        Self {
            main_button: event.button == gpui::MouseButton::Left,
            ..mouse_sample(event.position, event.modifiers)
        }
    }
}

impl From<&gpui::MouseMoveEvent> for Pointer {
    fn from(event: &gpui::MouseMoveEvent) -> Self {
        mouse_sample(event.position, event.modifiers)
    }
}

impl From<&gpui::MouseUpEvent> for Pointer {
    fn from(event: &gpui::MouseUpEvent) -> Self {
        mouse_sample(event.position, event.modifiers)
    }
}

fn mouse_sample(position: gpui::Point<gpui::Pixels>, modifiers: Modifiers) -> Pointer {
    Pointer::mouse(
        Point {
            x: f64::from(f32::from(position.x)),
            y: f64::from(f32::from(position.y)),
        },
        modifiers,
    )
}

/// The originating input for a requested change.
#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    /// Pointer input.
    Pointer(Pointer),
    /// Keyboard input.
    Key(&'a Keystroke),
}

/// The reason for a change and the input that initiated it, when available.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a, R> {
    /// Why the model requested a change.
    pub reason: R,
    /// Input for this change.
    pub event: Option<Input<'a>>,
}

impl<'a, R> Change<'a, R> {
    /// Constructs change details.
    pub fn new(reason: R, event: Option<Input<'a>>) -> Self {
        Self { reason, event }
    }
}

/// Announcement delivery priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnouncementPriority {
    /// Queue after the current announcement.
    Polite,
    /// Deliver promptly.
    Assertive,
}

/// Supplies an announcement to the host view or application.
pub type Announce = Box<dyn FnMut(String, AnnouncementPriority)>;

pub(crate) type ChangeHandler<T, R> = Box<dyn FnMut(T, Change<'_, R>) -> bool>;
pub(crate) type KeyFilter = Box<dyn Fn(&str) -> bool>;
type KeyLabel = Box<dyn Fn(&str) -> String>;

pub(crate) fn say(
    announce: &mut Option<Announce>,
    message: String,
    priority: AnnouncementPriority,
) {
    if let Some(announce) = announce {
        announce(message, priority);
    }
}

/// Minimum displacement along either axis required to start a thresholded drag.
pub const DRAG_THRESHOLD: f64 = 3.0;

#[derive(Debug)]
pub(crate) struct Gesture {
    pub(crate) down: Pointer,
    last: Pointer,
    started: bool,
}

impl Gesture {
    pub(crate) fn new(down: Pointer, started: bool) -> Self {
        Self {
            down,
            last: down,
            started,
        }
    }

    pub(crate) fn matches(&self, sample: Pointer) -> bool {
        self.down.id == sample.id && self.down.kind == sample.kind
    }

    fn offset(&self, sample: Pointer) -> Point {
        Point {
            x: sample.position.x - self.down.position.x,
            y: sample.position.y - self.down.position.y,
        }
    }

    pub(crate) fn update(&mut self, sample: Pointer) -> bool {
        let offset = self.offset(sample);
        if !self.matches(sample)
            || (!self.started && offset.x.abs() < DRAG_THRESHOLD && offset.y.abs() < DRAG_THRESHOLD)
        {
            return false;
        }
        self.last = sample;
        self.started = true;
        true
    }
}

pub(crate) fn can_start_or_recover_lost_release(
    gesture: Option<&Gesture>,
    sample: Pointer,
) -> bool {
    sample.accepts() && gesture.is_none_or(|gesture| gesture.down.kind == sample.kind)
}

fn direction(key: &str) -> Option<Point> {
    let (x, y) = match key {
        "up" => (0.0, -1.0),
        "down" => (0.0, 1.0),
        "left" => (-1.0, 0.0),
        "right" => (1.0, 0.0),
        _ => return None,
    };
    Some(Point { x, y })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "manipulation")))]
mod tests;
