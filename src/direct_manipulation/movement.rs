use super::*;
use std::{borrow::Cow, collections::BTreeMap};

impl MoveDraft {
    /// The displacement as a model point.
    #[must_use]
    pub(super) fn offset(&self) -> Point {
        Point {
            x: self.dx,
            y: self.dy,
        }
    }
}

/// A position in model units.
pub type MovePoint = Point;
/// Positions indexed by item key.
pub type Positions = BTreeMap<String, MovePoint>;

/// The moving group and its temporary displacement.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveDraft {
    /// Keys moving together.
    pub keys: Vec<String>,
    /// Horizontal displacement in model units.
    pub dx: f64,
    /// Vertical displacement in model units.
    pub dy: f64,
    /// Guides supplied by the snap policy.
    pub guides: Option<Vec<SnapGuide>>,
}

/// New displacement and any guides from a snap policy.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveSnap {
    /// Displacement in model units.
    pub offset: Point,
    /// Guides supplied by the snap policy.
    pub guides: Option<Vec<SnapGuide>>,
}

/// Allowed position of an item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveBounds {
    /// Minimum coordinates.
    pub min: Point,
    /// Maximum coordinates.
    pub max: Point,
}

/// Source of a position change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveReason {
    /// Pointer drop.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard nudge.
    #[doc(alias = "move-key")]
    MoveKey,
    /// Programmatic change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Information used to announce a move.
#[derive(Debug)]
pub struct MoveMessage<'a> {
    /// Keys in movement order.
    pub keys: &'a [String],
    /// Label of the first item.
    pub label: &'a str,
    /// New position of the first item.
    pub at: Point,
}

/// Returns the default English announcement for a move.
#[must_use]
#[doc(alias = "moveMessage")]
pub fn move_message(message: MoveMessage<'_>) -> String {
    let subject = if message.keys.len() > 1 {
        format!("{} items", message.keys.len())
    } else {
        message.label.to_string()
    };
    format!("{subject} moved to {}, {}.", message.at.x, message.at.y)
}

type MoveGroup = Box<dyn Fn(&str) -> Vec<String>>;
type BoundsPolicy = Box<dyn Fn(&str) -> Option<MoveBounds>>;
type SnapPolicy = Box<dyn Fn(Point, &[String], Pointer) -> MoveSnap>;
type DraftHandler = Box<dyn FnMut(Option<&MoveDraft>, Pointer)>;
type MoveMessageFormatter = Box<dyn Fn(MoveMessage<'_>) -> String>;

/// Movement configuration and output callbacks.
#[derive(Default)]
pub struct MoveOptions {
    /// Reads the current positions from the owner's state.
    pub key: Option<Box<dyn Fn() -> Positions>>,
    /// Reads and writes the live draft in the owner's state.
    pub draft: Option<super::DraftKey<MoveDraft>>,
    /// Receives one proposed position map per move and may reject it.
    pub set: Option<ChangeHandler<Positions, MoveReason>>,
    /// Resolves the moving group from the pressed key.
    pub group: Option<MoveGroup>,
    /// Returns the normal keyboard step and drop grid. Defaults to one.
    pub step: Option<Box<dyn Fn() -> f64>>,
    /// Returns the Shift nudge size. Defaults to ten steps.
    #[doc(alias = "largeStep")]
    pub large_step: Option<Box<dyn Fn() -> f64>>,
    /// Returns screen pixels per model unit. Defaults to one.
    pub scale: Option<Box<dyn Fn() -> f64>>,
    /// Supplies optional bounds for each item after rounding.
    pub bounds: Option<BoundsPolicy>,
    /// Adjusts live drag displacement and supplies guides.
    pub snap: Option<SnapPolicy>,
    /// Receives draft start, movement and clear notifications in order.
    #[doc(alias = "onDraftChange")]
    pub on_draft_change: Option<DraftHandler>,
    /// Excludes keys from pointer and keyboard moves.
    pub disabled: Option<KeyFilter>,
    /// Labels an item for announcements.
    pub label: Option<KeyLabel>,
    /// Formats a movement announcement.
    pub message: Option<MoveMessageFormatter>,
    /// Receives announcements after accepted moves.
    pub announce: Option<Announce>,
}

impl std::fmt::Debug for MoveOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoveOptions").finish_non_exhaustive()
    }
}

/// Group movement and pointer draft state.
#[derive(Debug)]
pub struct Move {
    positions: Positions,
    options: MoveOptions,
    gesture: Option<(Gesture, String)>,
    draft: Option<MoveDraft>,
}

/// Creates a movement model from current positions and interaction policy.
#[must_use]
#[doc(alias = "createMove")]
pub fn create_move(positions: Positions, options: MoveOptions) -> Move {
    Move {
        positions,
        options,
        gesture: None,
        draft: None,
    }
}

impl Move {
    /// Current committed positions.
    #[must_use]
    pub fn positions(&self) -> Cow<'_, Positions> {
        self.options
            .key
            .as_ref()
            .map_or(Cow::Borrowed(&self.positions), |read| Cow::Owned(read()))
    }

    /// Syncs positions changed outside this model.
    pub fn sync_positions(&mut self, positions: Positions) {
        self.positions = positions;
    }

    /// Current active drag draft, once past the movement threshold.
    #[must_use]
    pub fn draft(&self) -> Option<Cow<'_, MoveDraft>> {
        if let Some(draft) = &self.options.draft {
            (draft.read)().map(Cow::Owned)
        } else {
            self.draft.as_ref().map(Cow::Borrowed)
        }
    }

    /// Whether this item is in the moving group.
    #[must_use]
    pub fn dragging(&self, key: &str) -> bool {
        self.style(key).is_some()
    }

    /// Live translation for this item's native view.
    #[must_use]
    pub fn style(&self, key: &str) -> Option<Point> {
        self.draft()
            .filter(|draft| draft.keys.iter().any(|item| item == key))
            .map(|draft| draft.offset())
    }

    fn disabled(&self, key: &str) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(key))
    }

    fn group(&self, key: &str) -> Vec<String> {
        let mut keys = self
            .options
            .group
            .as_ref()
            .map_or_else(|| vec![key.to_string()], |group| group(key));
        keys.retain(|item| !self.disabled(item));
        keys
    }

    fn step(&self) -> f64 {
        self.options.step.as_ref().map_or(1.0, |step| step())
    }

    /// Moves the keys together by an offset with imperative rounding.
    pub fn move_by(&mut self, keys: &[String], offset: Point) -> bool {
        self.move_by_with(keys, offset, Change::new(MoveReason::Imperative, None))
    }

    /// Moves the keys together and supplies the source of the change.
    pub fn move_by_with(
        &mut self,
        keys: &[String],
        offset: Point,
        details: Change<'_, MoveReason>,
    ) -> bool {
        let grid = if details.reason == MoveReason::Imperative {
            1.0
        } else {
            self.step()
        };
        let round = |value: f64| super::round_to_grid(value, grid);
        let positions = self.positions();
        let mut next = (*positions).clone();
        for key in keys {
            let current = positions.get(key).copied().unwrap_or_default();
            let mut point = Point {
                x: round(current.x + offset.x),
                y: round(current.y + offset.y),
            };
            if let Some(bounds) = self.options.bounds.as_ref().and_then(|bounds| bounds(key)) {
                point.x = point.x.max(bounds.min.x).min(bounds.max.x);
                point.y = point.y.max(bounds.min.y).min(bounds.max.y);
            }
            next.insert(key.clone(), point);
        }
        if keys.iter().all(|key| next.get(key) == positions.get(key))
            || self
                .options
                .set
                .as_mut()
                .is_some_and(|set| !set(next.clone(), details))
        {
            return false;
        }
        self.positions = next;
        let first = &keys[0];
        let label = self
            .options
            .label
            .as_ref()
            .map_or_else(|| first.clone(), |label| label(first));
        let details = MoveMessage {
            keys,
            label: &label,
            at: self.positions[first],
        };
        let message = match &self.options.message {
            Some(format) => format(details),
            None => move_message(details),
        };
        say(
            &mut self.options.announce,
            message,
            AnnouncementPriority::Assertive,
        );
        true
    }

    /// Moves one item to an absolute position with imperative rounding.
    pub fn move_to(&mut self, key: &str, point: Point) -> bool {
        self.move_to_with(key, point, Change::new(MoveReason::Imperative, None))
    }

    /// Moves one item to an absolute position with explicit change details.
    pub fn move_to_with(
        &mut self,
        key: &str,
        point: Point,
        details: Change<'_, MoveReason>,
    ) -> bool {
        let current = self.positions().get(key).copied().unwrap_or_default();
        self.move_by_with(
            &[key.to_string()],
            Point {
                x: point.x - current.x,
                y: point.y - current.y,
            },
            details,
        )
    }

    /// Handles Alt with an arrow to move the group, or Escape to cancel a drag.
    pub fn key_down(&mut self, event: &Keystroke, key: &str) -> bool {
        if event.key == "escape" && self.draft.is_some() {
            if let Some((gesture, _)) = &self.gesture {
                self.end(gesture.last, true);
            }
            return true;
        }
        let Some(direction) = direction(&event.key) else {
            return false;
        };
        if !event.modifiers.alt || self.disabled(key) {
            return false;
        }
        let step = self.step();
        let amount = if event.modifiers.shift {
            self.options
                .large_step
                .as_ref()
                .map_or(step * 10.0, |step| step())
        } else {
            step
        };
        self.move_by_with(
            &self.group(key),
            Point {
                x: direction.x * amount,
                y: direction.y * amount,
            },
            Change::new(MoveReason::MoveKey, Some(Input::Key(event))),
        );
        true
    }

    /// Tracks a press on a movable item without creating a draft yet.
    /// Route each press once. A repeated primary press of the same kind recovers a lost release.
    pub fn pointer_down(&mut self, event: Pointer, key: &str) -> bool {
        if !can_start_or_recover_lost_release(
            self.gesture.as_ref().map(|(gesture, _)| gesture),
            event,
        ) {
            return false;
        }
        self.cancel();
        if self.disabled(key) {
            return false;
        }
        self.gesture = Some((Gesture::new(event, false), key.to_string()));
        true
    }

    /// Updates the live displacement from the initial press.
    pub fn pointer_move(&mut self, event: Pointer) {
        let Some((gesture, key)) = self.gesture.as_mut() else {
            return;
        };
        if !gesture.update(event) {
            return;
        }
        let offset = gesture.offset(event);
        if self.draft.is_none() {
            let key = key.clone();
            self.set_draft(
                Some(MoveDraft {
                    keys: self.group(&key),
                    dx: 0.,
                    dy: 0.,
                    guides: None,
                }),
                event,
            );
        }
        let keys = match self.draft() {
            Some(Cow::Borrowed(draft)) => draft.keys.clone(),
            Some(Cow::Owned(draft)) => draft.keys,
            None => return,
        };
        let scale = self.options.scale.as_ref().map_or(1.0, |scale| scale());
        let offset = Point {
            x: offset.x / scale,
            y: offset.y / scale,
        };
        let snap = self.options.snap.as_ref().map_or(
            MoveSnap {
                offset,
                guides: None,
            },
            |snap| snap(offset, &keys, event),
        );
        self.set_draft(
            Some(MoveDraft {
                keys,
                dx: snap.offset.x,
                dy: snap.offset.y,
                guides: snap.guides,
            }),
            event,
        );
    }

    /// Clears the draft before committing its final displacement once.
    pub fn pointer_up(&mut self, event: Pointer) -> bool {
        self.end(event, false)
    }

    /// Cancels only the pointer that owns the current gesture.
    pub fn pointer_cancel(&mut self, event: Pointer) -> bool {
        if !self
            .gesture
            .as_ref()
            .is_some_and(|(gesture, _)| gesture.matches(event))
        {
            return false;
        }
        self.end(event, true);
        true
    }

    /// Clears the draft without committing movement.
    pub fn cancel(&mut self) {
        if let Some((gesture, _)) = &self.gesture {
            self.end(gesture.down, true);
        }
    }

    fn end(&mut self, event: Pointer, canceled: bool) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|(gesture, _)| !gesture.matches(event))
        {
            return false;
        }
        self.gesture = None;
        let local = self.draft.take();
        let Some(draft) = self
            .options
            .draft
            .as_ref()
            .map_or_else(|| local, |draft| (draft.read)())
        else {
            return false;
        };
        self.set_draft(None, event);
        !canceled
            && draft.offset() != Point::default()
            && self.move_by_with(
                &draft.keys,
                draft.offset(),
                Change::new(MoveReason::Drag, Some(Input::Pointer(event))),
            )
    }

    fn set_draft(&mut self, draft: Option<MoveDraft>, event: Pointer) {
        self.draft = draft;
        if let Some(key) = &self.options.draft {
            (key.write)(self.draft.as_ref());
        }
        if let Some(callback) = &mut self.options.on_draft_change {
            callback(self.draft.as_ref(), event);
        }
    }
}

impl Drop for Move {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn bound_move_uses_the_owners_live_group_offset_and_clear() {
        let draft = Rc::new(RefCell::new(None));
        let read = draft.clone();
        let write = draft.clone();
        let mut movement = create_move(
            Positions::from([
                ("a".into(), Point::default()),
                ("b".into(), Point::default()),
            ]),
            MoveOptions {
                draft: Some(super::super::DraftKey {
                    read: Rc::new(move || read.borrow().clone()),
                    write: Rc::new(move |next| *write.borrow_mut() = next.cloned()),
                }),
                ..MoveOptions::default()
            },
        );
        let pointer = |x| Pointer::mouse(Point { x, y: 0. }, Default::default());
        assert!(movement.pointer_down(pointer(0.), "a"));
        movement.pointer_move(pointer(8.));
        draft.borrow_mut().as_mut().unwrap().keys = vec!["b".into()];
        movement.pointer_move(pointer(12.));
        assert!(!movement.dragging("a"));
        assert_eq!(movement.style("b"), Some(Point { x: 12., y: 0. }));
        draft.borrow_mut().as_mut().unwrap().dx = 22.;
        assert!(movement.pointer_up(pointer(12.)));
        assert_eq!(movement.positions()["b"].x, 22.);
        assert!(draft.borrow().is_none());

        assert!(movement.pointer_down(pointer(0.), "a"));
        movement.pointer_move(pointer(8.));
        *draft.borrow_mut() = None;
        movement.pointer_move(pointer(12.));
        assert!(!movement.pointer_up(pointer(12.)));
        assert_eq!(movement.positions()["a"], Point::default());
    }
}
