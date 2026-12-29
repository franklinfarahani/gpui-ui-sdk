//! Rectangle selection from `foundation/selection/lasso.ts`.

use crate::direct_manipulation::{
    Announce, AnnouncementPriority, Change, ChangeHandler, Input, KeyFilter, PartBounds, Pointer,
    Rect, say,
};
use crate::drag_and_drop::{Gesture, can_start_or_recover_lost_release};
use crate::kernel::{Primitive, PrimitiveContext, SlotName, elements};
use crate::layout::Point;
use gpui::Keystroke;
use std::{collections::HashSet, rc::Rc};

/// Rectangle drawn relative to the surface and the selection it would commit.
#[derive(Clone, Debug, PartialEq)]
pub struct LassoDraft {
    /// Surface-relative left edge.
    pub left: f64,
    /// Surface-relative top edge.
    pub top: f64,
    /// Surface-relative right edge.
    pub right: f64,
    /// Surface-relative bottom edge.
    pub bottom: f64,
    /// Selected keys in selection and part traversal order.
    pub keys: Vec<String>,
}

impl LassoDraft {
    pub(crate) fn rect(&self) -> Rect {
        Rect {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

/// Reads and writes the rectangle state field for a primitive.
#[derive(Clone)]
pub struct LassoDraftKey {
    /// Reads the current draft.
    pub get: Rc<dyn Fn() -> Option<LassoDraft>>,
    /// Writes the live draft or clears it on gesture end.
    pub set: Rc<dyn Fn(Option<LassoDraft>)>,
}

impl std::fmt::Debug for LassoDraftKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LassoDraftKey").finish_non_exhaustive()
    }
}

/// Reason reported with a lasso selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LassoReason {
    /// A selection rectangle was released.
    Lasso,
}

/// Lasso selection policy and output callbacks.
#[derive(Default)]
pub struct LassoOptions {
    /// The slot whose connected parts are selected. Omit to supply external measurements.
    pub slot: Option<SlotName>,
    /// Optional access to the primitive's typed live draft field.
    pub draft: Option<LassoDraftKey>,
    /// Reads the current selection when Shift starts a new rectangle.
    pub selected: Option<Box<dyn Fn() -> Vec<String>>>,
    /// Receives the new selection and returns whether it was accepted.
    pub set: Option<ChangeHandler<Vec<String>, LassoReason>>,
    /// Determines which parts can be selected. Defaults to all.
    pub selectable: Option<KeyFilter>,
    /// Formats the announcement after a selection is accepted.
    pub message: Option<Box<dyn Fn(usize) -> String>>,
    /// Receives selection announcements.
    pub announce: Option<Announce>,
}

impl std::fmt::Debug for LassoOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LassoOptions").finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct LassoGesture {
    input: Gesture,
    origin: Point,
    base: Vec<String>,
    items: Vec<PartBounds>,
}

/// Rectangle selection behavior. Dropping an active lasso cancels its draft.
#[derive(Debug)]
pub struct Lasso {
    options: LassoOptions,
    gesture: Option<LassoGesture>,
    draft: Option<LassoDraft>,
    selection: Vec<String>,
}

impl Drop for Lasso {
    fn drop(&mut self) {
        if self.gesture.is_some() {
            self.cancel();
        }
    }
}

/// Creates a rectangle selection model with the given current selection.
#[must_use]
#[doc(alias = "createLasso")]
pub fn create_lasso(selection: Vec<String>, options: LassoOptions) -> Lasso {
    Lasso {
        options,
        gesture: None,
        draft: None,
        selection,
    }
}

impl Lasso {
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "layout")))]
    pub(crate) fn pointer_active(&self) -> bool {
        self.gesture.is_some()
    }

    /// The currently committed selection.
    #[must_use]
    pub fn selection(&self) -> &[String] {
        &self.selection
    }

    /// Syncs the selection with changes made outside the lasso.
    pub fn sync_selection(&mut self, selection: Vec<String>) {
        self.selection = selection;
    }

    /// The rectangle and proposed selection, once the drag passes the threshold.
    #[must_use]
    pub fn draft(&self) -> Option<LassoDraft> {
        self.options
            .draft
            .as_ref()
            .map_or_else(|| self.draft.clone(), |key| (key.get)())
    }

    fn set_draft(&mut self, draft: Option<LassoDraft>) {
        if let Some(key) = &self.options.draft {
            (key.set)(draft);
        } else {
            self.draft = draft;
        }
    }

    fn read_draft<T>(&self, read: impl FnOnce(&LassoDraft) -> T) -> Option<T> {
        match &self.options.draft {
            Some(field) => (field.get)().as_ref().map(read),
            None => self.draft.as_ref().map(read),
        }
    }

    /// Whether a key is included in the proposed selection.
    #[must_use]
    pub fn touches(&self, key: &str) -> bool {
        self.read_draft(|draft| draft.keys.iter().any(|item| item == key))
            .unwrap_or(false)
    }

    /// Visible rectangle geometry for the lasso part.
    #[must_use]
    pub fn style(&self) -> Option<Rect> {
        self.read_draft(LassoDraft::rect)
    }

    /// Starts a gesture using the connected parts of the configured slot.
    pub fn pointerdown<P: Primitive>(
        &mut self,
        context: &PrimitiveContext<P>,
        event: Pointer,
        surface: Rect,
    ) -> bool {
        let Some(slot) = self.options.slot else {
            return false;
        };
        let items = elements(context, slot)
            .into_iter()
            .filter_map(|part| {
                Some(PartBounds {
                    key: part.key().to_string(),
                    rect: part.bounds()?.into(),
                })
            })
            .collect::<Vec<_>>();
        self.pointer_down(event, surface, &items)
    }

    /// Starts tracking a press on empty space and snapshots eligible item bounds.
    /// Route each press once. A repeated primary press of the same kind recovers a lost release.
    pub fn pointer_down(&mut self, event: Pointer, surface: Rect, items: &[PartBounds]) -> bool {
        if !can_start_or_recover_lost_release(
            self.gesture.as_ref().map(|gesture| &gesture.input),
            event,
        ) {
            return false;
        }

        let items = items
            .iter()
            .filter(|item| {
                self.options
                    .selectable
                    .as_ref()
                    .is_none_or(|test| test(&item.key))
            })
            .cloned()
            .collect();
        self.set_draft(None);
        self.gesture = Some(LassoGesture {
            input: Gesture::new(event, false),
            origin: Point {
                x: surface.left,
                y: surface.top,
            },
            base: if event.modifiers.shift {
                self.options
                    .selected
                    .as_ref()
                    .map_or_else(|| self.selection.clone(), |selected| selected())
            } else {
                Vec::new()
            },
            items,
        });
        true
    }

    /// Updates the proposed selection after crossing the drag threshold.
    pub fn pointer_move(&mut self, event: Pointer) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if !gesture.input.update(event) {
            return;
        }
        let start = gesture.input.down.position;
        let end = event.position;
        let rect = Rect {
            left: start.x.min(end.x),
            top: start.y.min(end.y),
            right: start.x.max(end.x),
            bottom: start.y.max(end.y),
        };
        let hit = gesture.items.iter().filter(|item| {
            rect.left < item.rect.right
                && rect.right > item.rect.left
                && rect.top < item.rect.bottom
                && rect.bottom > item.rect.top
        });
        let mut seen = HashSet::new();
        let keys = gesture
            .base
            .iter()
            .chain(hit.map(|item| &item.key))
            .filter(|key| seen.insert(key.as_str()))
            .cloned()
            .collect();
        let origin = gesture.origin;
        self.set_draft(Some(LassoDraft {
            left: rect.left - origin.x,
            right: rect.right - origin.x,
            top: rect.top - origin.y,
            bottom: rect.bottom - origin.y,
            keys,
        }));
    }

    /// Ends the gesture and commits the last draft, if it was accepted.
    pub fn pointer_up(&mut self, event: Pointer) -> bool {
        if self
            .gesture
            .as_ref()
            .is_none_or(|gesture| !gesture.input.matches(event))
        {
            return false;
        }
        self.gesture = None;
        let draft = self.draft();
        self.set_draft(None);
        let Some(draft) = draft else {
            return false;
        };
        let details = Change::new(LassoReason::Lasso, Some(Input::Pointer(event)));
        if !self
            .options
            .set
            .as_mut()
            .map_or(draft.keys != self.selection, |set| {
                set(draft.keys.clone(), details)
            })
        {
            return false;
        }
        self.selection = draft.keys;
        let count = self.selection.len();
        let message = self.options.message.as_ref().map_or_else(
            || {
                format!(
                    "{count} {} selected.",
                    if count == 1 { "item" } else { "items" }
                )
            },
            |message| message(count),
        );
        say(
            &mut self.options.announce,
            message,
            AnnouncementPriority::Polite,
        );
        true
    }

    /// Cancels an active or pending drag without selecting anything.
    pub fn cancel(&mut self) {
        self.gesture = None;
        self.set_draft(None);
    }

    /// Handles Escape once the selection rectangle has started.
    pub fn key_down(&mut self, key: &Keystroke) -> bool {
        if key.key != "escape" || self.gesture.is_none() {
            return false;
        }
        self.cancel();
        true
    }
}
