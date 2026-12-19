use gpui::KeyDownEvent;
use std::{collections::BTreeMap, time::Duration};

/// Direction of a history recall.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoryDirection {
    /// Recall an older entry.
    Up,
    /// Recall a newer entry or restore the typing draft.
    Down,
}

/// A history cursor that preserves temporary edits and the current typing draft.
#[derive(Debug)]
pub struct InputHistory<T> {
    entries: Vec<T>,
    at: usize,
    edits: BTreeMap<usize, T>,
}

impl<T> Default for InputHistory<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            at: 0,
            edits: BTreeMap::new(),
        }
    }
}

impl<T: Clone + PartialEq> InputHistory<T> {
    /// Forgets temporary edits and starts at the typing draft.
    pub fn reset(&mut self, entries: &[T]) {
        self.entries = entries.to_vec();
        self.at = entries.len();
        self.edits.clear();
    }

    /// Updates the entries while following existing entries and their edits by key.
    pub fn follow<K: Ord>(&mut self, entries: &[T], key: impl Fn(&T) -> K) {
        if self.entries == entries {
            return;
        }
        let shown = self.entries.get(self.at).map(&key);
        let typing = self.edits.remove(&self.entries.len());
        let edits: BTreeMap<_, _> = std::mem::take(&mut self.edits)
            .into_iter()
            .map(|(index, value)| (key(&self.entries[index]), value))
            .collect();
        self.entries = entries.to_vec();
        self.at = entries.len();
        for (index, entry) in entries.iter().enumerate() {
            let id = key(entry);
            if self.at == entries.len() && shown.as_ref() == Some(&id) {
                self.at = index;
            }
            if let Some(edit) = edits.get(&id) {
                self.edits.insert(index, edit.clone());
            }
        }
        if let Some(typing) = typing {
            self.edits.insert(entries.len(), typing);
        }
    }

    /// Updates unkeyed entries. Changes restart recall at the typing draft.
    pub fn sync(&mut self, entries: &[T]) {
        if self.entries != entries {
            self.reset(entries);
        }
    }

    /// Handles an unmodified GPUI history arrow if the editor yields it.
    /// The editor supplies its visual caret edge, composition, menu, and read-only
    /// policy through `allows_recall`. A successful write should place the caret at the end.
    pub fn keydown(
        &mut self,
        event: &KeyDownEvent,
        current: T,
        allows_recall: impl FnOnce(HistoryDirection) -> bool,
        write: impl FnOnce(&T, &KeyDownEvent) -> bool,
    ) -> bool {
        let direction = match event.keystroke.key.as_str() {
            "up" => HistoryDirection::Up,
            "down" => HistoryDirection::Down,
            _ => return false,
        };
        !event.keystroke.modifiers.modified()
            && allows_recall(direction)
            && self.step(direction, current, |value| write(value, event))
    }

    /// Steps after the renderer has checked caret position, modifiers, IME,
    /// read-only state, and any menu that owns the arrows. A veto keeps the cursor.
    pub fn step(
        &mut self,
        direction: HistoryDirection,
        current: T,
        write: impl FnOnce(&T) -> bool,
    ) -> bool {
        let next = match direction {
            HistoryDirection::Up => self.at.checked_sub(1),
            HistoryDirection::Down => (self.at < self.entries.len()).then_some(self.at + 1),
        };
        let Some(next) = next else { return false };
        self.edits.insert(self.at, current);
        let Some(value) = self.edits.get(&next).or_else(|| self.entries.get(next)) else {
            return false;
        };
        if !write(value) {
            return false;
        }
        self.at = next;
        true
    }
}

/// Settings for a grouped undo stack.
#[derive(Clone, Copy, Debug)]
pub struct UndoStackOptions {
    /// Maximum number of edits that can be undone.
    pub limit: usize,
    /// Maximum pause between edits in a group.
    #[doc(alias = "groupDelay")]
    pub group_delay: Duration,
}

impl Default for UndoStackOptions {
    fn default() -> Self {
        Self {
            limit: 100,
            group_delay: Duration::from_millis(500),
        }
    }
}

/// A grouped undo and redo stack for arbitrary snapshots.
#[derive(Debug)]
pub struct UndoStack<S, G = String> {
    entries: Vec<S>,
    index: usize,
    open: Option<(G, Duration)>,
}

impl<S, G: PartialEq> UndoStack<S, G> {
    /// Starts at the supplied state.
    pub fn new(initial: S) -> Self {
        Self {
            entries: vec![initial],
            index: 0,
            open: None,
        }
    }

    /// Records an edit, joining the previous entry when its group and time allow.
    /// `time` is elapsed time from the caller's monotonic clock.
    pub fn record(
        &mut self,
        state: S,
        group: Option<G>,
        time: Duration,
        options: UndoStackOptions,
    ) {
        self.entries.truncate(self.index + 1);
        let joins = self.open.as_ref().is_some_and(|(old, before)| {
            group.as_ref() == Some(old)
                && time
                    .checked_sub(*before)
                    .is_some_and(|pause| pause < options.group_delay)
        });
        if joins {
            self.entries[self.index] = state;
        } else {
            self.entries.push(state);
        }
        let excess = self
            .entries
            .len()
            .saturating_sub(options.limit.saturating_add(1));
        self.entries.drain(..excess);
        self.index = self.entries.len() - 1;
        self.open = group.filter(|_| self.index > 0).map(|group| (group, time));
    }

    /// Closes the current edit group.
    pub fn seal(&mut self) {
        self.open = None;
    }

    /// Whether an earlier snapshot exists.
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Whether a later snapshot exists.
    pub fn can_redo(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Moves to the previous snapshot.
    pub fn undo(&mut self) -> Option<&S> {
        self.undo_if(|_| true)
    }

    /// Moves to the previous snapshot only after its restore is accepted.
    pub fn undo_if(&mut self, restore: impl FnOnce(&S) -> bool) -> Option<&S> {
        self.seal();
        let target = self.index.checked_sub(1)?;
        self.restore(target, restore)
    }

    /// Moves to the next snapshot.
    pub fn redo(&mut self) -> Option<&S> {
        self.redo_if(|_| true)
    }

    /// Moves to the next snapshot only after its restore is accepted.
    pub fn redo_if(&mut self, restore: impl FnOnce(&S) -> bool) -> Option<&S> {
        self.restore(self.index + 1, restore)
    }

    fn restore(&mut self, target: usize, restore: impl FnOnce(&S) -> bool) -> Option<&S> {
        self.seal();
        let snapshot = self.entries.get(target)?;
        if !restore(snapshot) {
            return None;
        }
        self.index = target;
        Some(snapshot)
    }

    /// Rewrites every snapshot while preserving the cursor.
    pub fn map(&mut self, mut update: impl FnMut(&mut S)) {
        self.entries.iter_mut().for_each(&mut update);
    }

    /// Starts again from an external state.
    pub fn reset(&mut self, state: S) {
        *self = Self::new(state);
    }
}

/// How long a settled draft may wait for controlled state.
pub const LATE_VALUE_WAIT: Duration = Duration::from_secs(1);

/// A preview kept on screen while a controlled value catches up. The caller drives
/// observations from store notifications and calls `observe` again at the deadline.
#[derive(Debug)]
pub struct DraftSettlement<T> {
    resting: Option<Resting<T>>,
}

#[derive(Debug)]
struct Resting<T> {
    shown: T,
    stale: T,
    earlier: Vec<T>,
    since: Duration,
}

impl<T> Default for DraftSettlement<T> {
    fn default() -> Self {
        Self { resting: None }
    }
}

impl<T: Clone + PartialEq> DraftSettlement<T> {
    /// Places a draft at rest and checks whether the write already arrived.
    pub fn settle(&mut self, shown: T, before: T, held: &T, now: Duration) {
        if &shown == held {
            self.clear();
            return;
        }
        let mut earlier = Vec::new();
        if let Some(previous) = self.resting.take() {
            earlier = previous.earlier;
            earlier.push(previous.shown);
        }
        self.resting = Some(Resting {
            shown,
            stale: before,
            earlier,
            since: now,
        });
        self.observe(held, now);
    }

    /// Processes a controlled reply or a timeout. Returns whether the draft cleared.
    pub fn observe(&mut self, held: &T, now: Duration) -> bool {
        let Some(resting) = &mut self.resting else {
            return false;
        };
        if *held == resting.shown {
            self.clear();
            return true;
        }
        if *held != resting.stale {
            if let Some(index) = resting.earlier.iter().position(|earlier| earlier == held) {
                resting.earlier.drain(..=index);
                resting.stale = held.clone();
                resting.since = now;
                return false;
            }
        } else if now.saturating_sub(resting.since) < LATE_VALUE_WAIT {
            return false;
        }
        self.resting = None;
        true
    }

    /// Resolves the state displayed over an outstanding controlled reply.
    pub fn latest<'a>(&'a self, held: &'a T) -> &'a T {
        self.resting
            .as_ref()
            .filter(|resting| {
                resting.shown != *held && (resting.stale == *held || resting.earlier.contains(held))
            })
            .map_or(held, |resting| &resting.shown)
    }

    /// The value of the resting preview, if any.
    pub fn resting(&self) -> Option<&T> {
        self.resting.as_ref().map(|resting| &resting.shown)
    }

    /// The next time at which the renderer should check for expiration.
    pub fn deadline(&self) -> Option<Duration> {
        self.resting
            .as_ref()
            .map(|resting| resting.since.saturating_add(LATE_VALUE_WAIT))
    }

    /// Stops waiting and discards the resting preview.
    pub fn clear(&mut self) {
        self.resting = None;
    }
}
