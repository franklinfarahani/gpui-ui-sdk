//! Upstream `foundation/direct-manipulation/index.ts`.
//!
//! Use `bind_hold(options, window, cx)` to watch a native press. Measured
//! parts and typed state readers and writers replace DOM hit testing and
//! indexing an unknown owner by a string key.

pub use crate::layout::Point;
use gpui::{Keystroke, Modifiers};
use std::rc::Rc;

type DraftWriter<T> = Rc<dyn Fn(Option<&T>)>;

/// Access to a draft field in the owner's state. The owner can replace or
/// clear the draft synchronously, including from a change notification.
#[derive(Clone)]
pub struct DraftKey<T> {
    /// Read the current value without borrowing the owner across callbacks.
    pub read: Rc<dyn Fn() -> Option<T>>,
    /// Publish a draft, or clear the field with `None`.
    pub write: DraftWriter<T>,
}

impl<T> std::fmt::Debug for DraftKey<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DraftKey").finish_non_exhaustive()
    }
}

#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "direct_manipulation",
        sdk_focus = "timeline",
        sdk_focus = "motion"
    )
))]
pub(crate) fn record_draft<T: Clone + 'static>(
    record: impl Fn(Option<&T>) + 'static,
) -> DraftKey<T> {
    let draft = Rc::new(std::cell::RefCell::new(None));
    let reader = draft.clone();
    DraftKey {
        read: Rc::new(move || reader.borrow().clone()),
        write: Rc::new(move |value| {
            draft.replace(value.cloned());
            record(value);
        }),
    }
}

mod area;
mod movement;
mod press;
mod preview;
mod resize;
mod spans;
mod swipe;

pub use area::*;
pub use movement::*;
pub use press::*;
pub use preview::*;
pub use resize::*;
pub use spans::*;
pub use swipe::*;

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

    pub(crate) fn accepts(self) -> bool {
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

use crate::drag_and_drop::{Gesture, can_start_or_recover_lost_release};

fn round_to_grid(value: f64, grid: f64) -> f64 {
    let steps = value / grid;
    let floor = steps.floor();
    (if steps - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }) * grid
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests;
