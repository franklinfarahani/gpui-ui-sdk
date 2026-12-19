use super::*;
use std::collections::HashSet;

/// Rectangle drawn relative to the surface and the selection it would commit.
#[derive(Clone, Debug, PartialEq)]
pub struct LassoDraft {
    /// Surface-relative rectangle.
    pub rect: Rect,
    /// Selected keys in selection and part traversal order.
    pub keys: Vec<String>,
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

/// Rectangle selection behavior.
#[derive(Debug)]
pub struct Lasso {
    options: LassoOptions,
    gesture: Option<LassoGesture>,
    draft: Option<LassoDraft>,
    selection: Vec<String>,
}

/// Creates a rectangle selection model with the given current selection.
#[must_use]
pub fn create_lasso(selection: Vec<String>, options: LassoOptions) -> Lasso {
    Lasso {
        options,
        gesture: None,
        draft: None,
        selection,
    }
}

impl Lasso {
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
    pub fn draft(&self) -> Option<&LassoDraft> {
        self.draft.as_ref()
    }

    /// Whether a key is included in the proposed selection.
    #[must_use]
    pub fn touches(&self, key: &str) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|draft| draft.keys.iter().any(|item| item == key))
    }

    /// Visible rectangle geometry for the lasso part.
    #[must_use]
    pub fn style(&self) -> Option<Rect> {
        self.draft.as_ref().map(|draft| draft.rect)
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
        self.draft = None;
        self.gesture = Some(LassoGesture {
            input: Gesture::new(event, false),
            origin: Point {
                x: surface.left,
                y: surface.top,
            },
            base: if event.modifiers.shift {
                self.selection.clone()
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
        self.draft = Some(LassoDraft {
            rect: Rect {
                left: rect.left - gesture.origin.x,
                right: rect.right - gesture.origin.x,
                top: rect.top - gesture.origin.y,
                bottom: rect.bottom - gesture.origin.y,
            },
            keys,
        });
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
        let Some(draft) = self.draft.take() else {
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
        self.draft = None;
    }

    /// Handles Escape once the selection rectangle has started.
    pub fn key_down(&mut self, key: &Keystroke) -> bool {
        if key.key != "escape" || self.draft.is_none() {
            return false;
        }
        self.cancel();
        true
    }
}
