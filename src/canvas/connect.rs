use std::borrow::Cow;

use gpui::KeyDownEvent;

use crate::direct_manipulation::{
    Announce, AnnouncementPriority, DraftKey, PartBounds, Pointer, Rect, say,
};
use crate::drag_and_drop::{Gesture, can_start_or_recover_lost_release};
use crate::focus::{SpatialRect, nearest_in_direction};
use crate::kernel::{InputEvent, Parts, SlotName};
use crate::layout::Point;

fn direction(key: &str) -> Option<[f64; 2]> {
    let direction = match key {
        "up" => [0., -1.],
        "down" => [0., 1.],
        "left" => [-1., 0.],
        "right" => [1., 0.],
        _ => return None,
    };
    Some(direction)
}

fn spatial_rect(rect: Rect) -> SpatialRect {
    SpatialRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// A connection in progress.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectDraft {
    /// Key of the source port.
    pub from: String,
    /// Key of the targeted port.
    pub to: Option<String>,
    /// Horizontal coordinate of the loose end.
    pub x: f64,
    /// Vertical coordinate of the loose end.
    pub y: f64,
    /// Whether the connection started from the keyboard.
    pub keyboard: bool,
}

impl ConnectDraft {
    pub(crate) fn point(&self) -> Point {
        Point {
            x: self.x,
            y: self.y,
        }
    }
}

/// How a connection was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectReason {
    /// Pointer drop.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard confirmation.
    #[doc(alias = "connect-key")]
    ConnectKey,
}

/// Details sent with a proposed connection.
#[derive(Clone, Debug)]
pub struct ConnectChange {
    /// How the connection was made.
    pub reason: ConnectReason,
    /// The originating GPUI event when the host supplies one.
    pub event: Option<InputEvent>,
}

/// A port's role in the connection in progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectRole {
    /// Where the connection started.
    Source,
    /// Where it would end if committed.
    Target,
    /// Eligible as an endpoint.
    Candidate,
}

/// Information for an announcement about a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectMessage<'a> {
    /// A keyboard connection began from this key.
    Start(&'a str),
    /// A port was targeted from the first key to the second.
    Target(&'a str, &'a str),
    /// A connection was made from the first key to the second.
    Connect(&'a str, &'a str),
    /// A keyboard connection from this key was canceled.
    Cancel(&'a str),
}

/// Formats the default English connection announcement.
#[doc(alias = "connectMessage")]
pub fn connect_message(message: ConnectMessage<'_>, label: &dyn Fn(&str) -> String) -> String {
    match message {
        ConnectMessage::Start(from) => format!(
            "Connecting from {}. Arrows choose a port, Enter connects, Escape cancels.",
            label(from)
        ),
        ConnectMessage::Target(_, to) => format!("To {}.", label(to)),
        ConnectMessage::Connect(from, to) => format!("Connected {} to {}.", label(from), label(to)),
        ConnectMessage::Cancel(_) => "Canceled.".into(),
    }
}

type KeyLabel = Box<dyn Fn(&str) -> String>;
type ConnectHandler = Box<dyn FnMut(&str, &str, ConnectChange) -> bool>;
type ConnectPolicy = Box<dyn Fn(&str, &str) -> bool>;
type ConnectMessageFormatter = Box<dyn Fn(ConnectMessage<'_>, &dyn Fn(&str) -> String) -> String>;

/// Connection policy and output callbacks.
#[derive(Default)]
pub struct ConnectOptions {
    /// The slot whose measured parts are the connection ports.
    pub slot: Option<SlotName>,
    /// Reads and publishes the live draft in the owner's typed state field.
    pub draft: Option<DraftKey<ConnectDraft>>,
    /// Receives a proposed connection and returns whether it was accepted.
    pub connect: Option<ConnectHandler>,
    /// Filters candidate endpoints. A source can never target itself.
    #[doc(alias = "canConnect")]
    pub can_connect: Option<ConnectPolicy>,
    /// Converts window pixels into the caller's coordinate system.
    pub point: Option<Box<dyn Fn(Point) -> Point>>,
    /// Returns pointer snap radius in window pixels. Defaults to 28.
    pub radius: Option<Box<dyn Fn() -> f64>>,
    /// Labels a port for announcements.
    pub label: Option<KeyLabel>,
    /// Formats spoken connection updates.
    pub message: Option<ConnectMessageFormatter>,
    /// Receives connection announcements.
    pub announce: Option<Announce>,
}

impl std::fmt::Debug for ConnectOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectOptions").finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct ConnectGesture {
    input: Gesture,
    from: String,
    targets: Vec<(String, Point)>,
    radius: f64,
}

/// Pointer and keyboard connection drawing.
#[derive(Debug)]
pub struct Connect {
    draft: Option<ConnectDraft>,
    options: ConnectOptions,
    gesture: Option<ConnectGesture>,
    window_point: Point,
}

/// Creates a connection model with no active connection.
#[must_use]
#[doc(alias = "createConnect")]
pub fn create_connect(options: ConnectOptions) -> Connect {
    Connect {
        draft: None,
        options,
        gesture: None,
        window_point: Point::default(),
    }
}

impl Connect {
    /// Whether a connection is being drawn.
    #[must_use]
    pub fn active(&self) -> bool {
        self.draft().is_some()
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
    pub(crate) fn pointer_active(&self) -> bool {
        self.gesture.is_some()
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
    pub(crate) fn window_point(&self) -> Point {
        self.window_point
    }

    /// The current loose line, read from the owner when a draft field is configured.
    #[must_use]
    pub fn draft(&self) -> Option<Cow<'_, ConnectDraft>> {
        if let Some(draft) = &self.options.draft {
            (draft.read)().map(Cow::Owned)
        } else {
            self.draft.as_ref().map(Cow::Borrowed)
        }
    }

    /// Reads measured port bounds from the configured slot for native input routing.
    #[must_use]
    pub fn ports(&self, parts: &Parts) -> Vec<PartBounds> {
        self.options.slot.map_or_else(Vec::new, |slot| {
            parts
                .all(slot)
                .into_iter()
                .filter_map(|part| {
                    Some(PartBounds {
                        key: part.key().to_string(),
                        rect: Rect::from(part.bounds()?),
                    })
                })
                .collect()
        })
    }

    fn set_draft(&mut self, draft: Option<ConnectDraft>) {
        if let Some(owner) = &self.options.draft {
            (owner.write)(draft.as_ref());
        } else {
            self.draft = draft;
        }
    }

    fn can(&self, from: &str, to: &str) -> bool {
        from != to
            && self
                .options
                .can_connect
                .as_ref()
                .is_none_or(|can| can(from, to))
    }

    fn point(&self, point: Point) -> Point {
        self.options.point.as_ref().map_or(point, |map| map(point))
    }

    fn say(&mut self, message: ConnectMessage<'_>) {
        let label = |key: &str| {
            self.options
                .label
                .as_ref()
                .map_or_else(|| key.to_string(), |label| label(key))
        };
        let text = match &self.options.message {
            Some(format) => format(message, &label),
            None => connect_message(message, &label),
        };
        say(
            &mut self.options.announce,
            text,
            AnnouncementPriority::Assertive,
        );
    }

    /// Starts a keyboard connection from a measured port with an eligible endpoint.
    pub fn start(&mut self, from: &str, ports: &[PartBounds]) -> bool {
        let Some(origin) = ports.iter().find(|port| port.key == from) else {
            return false;
        };
        if !ports.iter().any(|port| self.can(from, &port.key)) {
            return false;
        }
        self.window_point = origin.rect.center();
        let mapped = self.point(self.window_point);
        self.set_draft(Some(ConnectDraft {
            from: from.to_string(),
            to: None,
            x: mapped.x,
            y: mapped.y,
            keyboard: true,
        }));
        self.say(ConnectMessage::Start(from));
        true
    }

    /// Targets a port, or clears the target while leaving the endpoint where it is.
    pub fn target(&mut self, to: Option<&str>, ports: &[PartBounds]) -> bool {
        let Some(current) = self.draft() else {
            return false;
        };
        let named_target = to.filter(|to| !to.is_empty());
        if named_target.is_some_and(|to| !self.can(&current.from, to)) {
            return false;
        }
        let from = current.from.clone();
        let keyboard = current.keyboard;
        let mut point = current.point();
        if let Some(port) = named_target.and_then(|to| ports.iter().find(|part| part.key == to)) {
            self.window_point = port.rect.center();
            point = self.point(self.window_point);
        }
        self.set_draft(Some(ConnectDraft {
            from: from.clone(),
            to: to.map(str::to_string),
            x: point.x,
            y: point.y,
            keyboard,
        }));
        if let Some(to) = named_target {
            self.say(ConnectMessage::Target(&from, to));
        }
        true
    }

    /// Clears the draft and requests the connection if it has a target.
    /// An active pointer gesture can publish another draft on its next move.
    /// Pass `None` for a programmatic confirmation with reason `connect-key`.
    pub fn commit(&mut self, details: impl Into<Option<ConnectChange>>) -> bool {
        let draft = self.draft().map(Cow::into_owned);
        self.set_draft(None);
        let Some(ConnectDraft {
            from, to: Some(to), ..
        }) = draft
        else {
            return false;
        };
        if to.is_empty() {
            return false;
        }
        let details = details.into().unwrap_or(ConnectChange {
            reason: ConnectReason::ConnectKey,
            event: None,
        });
        let done = self
            .options
            .connect
            .as_mut()
            .is_some_and(|connect| connect(&from, &to, details));
        if done {
            self.say(ConnectMessage::Connect(&from, &to));
        }
        done
    }

    /// Cancels the drawing. Keyboard cancellations are announced.
    pub fn cancel(&mut self) {
        let draft = self.draft().map(Cow::into_owned);
        self.gesture = None;
        self.set_draft(None);
        if let Some(draft) = draft.filter(|draft| draft.keyboard) {
            self.say(ConnectMessage::Cancel(&draft.from));
        }
    }

    /// The role of a port in the active drawing.
    #[must_use]
    pub fn role(&self, key: &str) -> Option<ConnectRole> {
        let draft = self.draft()?;
        if draft.from == key {
            Some(ConnectRole::Source)
        } else if draft.to.as_deref() == Some(key) {
            Some(ConnectRole::Target)
        } else if self.can(&draft.from, key) {
            Some(ConnectRole::Candidate)
        } else {
            None
        }
    }

    /// Handles navigation, confirmation and cancellation. A host should prevent the
    /// default for handled keys, except Tab, which continues to traverse focus.
    #[doc(alias = "keydown")]
    pub fn key_down(&mut self, event: &KeyDownEvent, ports: &[PartBounds]) -> bool {
        let Some(draft) = self.draft() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        if let Some(direction) = direction(key) {
            if let Some(origin) = ports
                .iter()
                .find(|port| port.key == draft.to.as_deref().unwrap_or(&draft.from))
            {
                let eligible = ports.iter().filter_map(|port| {
                    (draft.to.as_ref() != Some(&port.key) && self.can(&draft.from, &port.key))
                        .then_some((port.key.as_str(), spatial_rect(port.rect)))
                });
                if let Some(next) =
                    nearest_in_direction(spatial_rect(origin.rect), eligible, direction)
                        .filter(|next| !next.is_empty())
                {
                    self.target(Some(next), ports);
                }
            }
            return true;
        }
        match key {
            "enter" | "space" => {
                if draft.to.as_ref().is_some_and(|to| !to.is_empty()) {
                    self.commit(ConnectChange {
                        reason: ConnectReason::ConnectKey,
                        event: Some(InputEvent::Key(event.clone())),
                    });
                }
                true
            }
            "escape" | "tab" => {
                self.cancel();
                true
            }
            _ => false,
        }
    }

    /// Starts pointer drawing and snapshots eligible endpoints in window pixels.
    /// Route each press once. A repeated primary press of the same kind recovers a lost release.
    #[doc(alias = "pointerdown")]
    pub fn pointer_down(&mut self, event: Pointer, from: &str, ports: &[PartBounds]) -> bool {
        if !can_start_or_recover_lost_release(
            self.gesture.as_ref().map(|gesture| &gesture.input),
            event,
        ) {
            return false;
        }
        if self.gesture.is_some() {
            self.cancel();
        }
        let radius = self.options.radius.as_ref().map_or(28.0, |radius| radius());
        let targets = ports
            .iter()
            .filter(|port| self.can(from, &port.key))
            .map(|port| (port.key.clone(), port.rect.center()))
            .collect();
        self.gesture = Some(ConnectGesture {
            input: Gesture::new(event, true),
            from: from.to_string(),
            targets,
            radius,
        });
        self.window_point = event.position;
        let mapped = self.point(event.position);
        self.set_draft(Some(ConnectDraft {
            from: from.to_string(),
            to: None,
            x: mapped.x,
            y: mapped.y,
            keyboard: false,
        }));
        true
    }

    /// Moves the loose end, snapping to the closest eligible port within the radius.
    pub fn pointer_move(&mut self, event: Pointer) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if !gesture.input.update(event) {
            return;
        }
        let mut best = None;
        let mut distance = gesture.radius;
        for (key, point) in &gesture.targets {
            let candidate = (point.x - event.position.x).hypot(point.y - event.position.y);
            if candidate <= gesture.radius && (best.is_none() || candidate < distance) {
                best = Some((key.clone(), *point));
                distance = candidate;
            }
        }
        let (to, point) = best.map_or((None, event.position), |(key, point)| (Some(key), point));
        let from = gesture.from.clone();
        self.window_point = point;
        let mapped = self.point(point);
        self.set_draft(Some(ConnectDraft {
            from,
            to,
            x: mapped.x,
            y: mapped.y,
            keyboard: false,
        }));
    }

    /// Commits the last targeted port and clears the active pointer gesture.
    /// Supply the real release event when one is available.
    pub fn pointer_up(&mut self, sample: Pointer, event: impl Into<Option<InputEvent>>) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|gesture| !gesture.input.matches(sample))
        {
            return false;
        }
        self.gesture = None;
        self.commit(ConnectChange {
            reason: ConnectReason::Drag,
            event: event.into(),
        })
    }

    /// Cancels a matching pointer gesture. Use `cancel` when the host loses focus
    /// or unmounts the connection surface without a pointer event.
    pub fn pointer_cancel(&mut self, event: Pointer) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|gesture| !gesture.input.matches(event))
        {
            return false;
        }
        self.cancel();
        true
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "canvas")))]
mod tests;
