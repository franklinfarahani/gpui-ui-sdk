use super::{Store, Subscription};
use gpui::{App, KeyDownEvent, Task};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, time::Duration};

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
pub struct UndoStack<S> {
    entries: Vec<S>,
    index: usize,
    open: Option<(String, Duration)>,
    options: UndoOptions,
}

impl<S: std::fmt::Debug> std::fmt::Debug for UndoStack<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UndoStack")
            .field("entries", &self.entries)
            .field("index", &self.index)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// Fixed settings or a getter read before each record.
pub enum UndoOptions {
    /// Settings that stay fixed for the lifetime of the stack.
    Fixed(UndoStackOptions),
    /// Reads the current settings. Returning `None` uses the defaults.
    Get(Box<dyn Fn() -> Option<UndoStackOptions>>),
}

impl std::fmt::Debug for UndoOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fixed(options) => f.debug_tuple("Fixed").field(options).finish(),
            Self::Get(_) => f.debug_tuple("Get").finish_non_exhaustive(),
        }
    }
}

impl From<UndoStackOptions> for UndoOptions {
    fn from(options: UndoStackOptions) -> Self {
        Self::Fixed(options)
    }
}

impl<F: Fn() -> Option<UndoStackOptions> + 'static> From<F> for UndoOptions {
    fn from(get: F) -> Self {
        Self::Get(Box::new(get))
    }
}

/// Starts an undo stack at the supplied state. Pass [`UndoStackOptions::default`]
/// to use the upstream defaults.
#[must_use]
#[doc(alias = "createUndoStack")]
pub fn create_undo_stack<S>(initial: S, options: impl Into<UndoOptions>) -> UndoStack<S> {
    UndoStack {
        entries: vec![initial],
        index: 0,
        open: None,
        options: options.into(),
    }
}

impl<S> UndoStack<S> {
    /// Records an edit, joining the previous entry when its group and time allow.
    /// Explicit times are durations on a shared clock. Omit the time to use
    /// the system clock.
    pub fn record(&mut self, state: S, group: Option<&str>, time: Option<Duration>) {
        let time = time.unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
        });
        let group = group.filter(|group| !group.is_empty());
        let options = match &self.options {
            UndoOptions::Fixed(options) => *options,
            UndoOptions::Get(get) => get().unwrap_or_default(),
        };

        self.entries.truncate(self.index + 1);
        let joins = self.open.as_ref().is_some_and(|(old, before)| {
            group == Some(old.as_str())
                && (time < *before || time.saturating_sub(*before) < options.group_delay)
        });
        if joins {
            self.entries[self.index] = state;
        } else {
            self.entries.push(state);
            if self.entries.len() > options.limit.saturating_add(1) {
                self.entries.remove(0);
            }
            self.index = self.entries.len() - 1;
        }
        self.open = group.map(|group| (group.to_owned(), time));
    }

    /// Closes the current edit group.
    pub fn seal(&mut self) {
        self.open = None;
    }

    /// Whether an earlier snapshot exists.
    #[must_use]
    #[doc(alias = "canUndo")]
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Whether a later snapshot exists.
    #[must_use]
    #[doc(alias = "canRedo")]
    pub fn can_redo(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Moves to the previous snapshot.
    pub fn undo(&mut self) -> Option<&S> {
        self.seal();
        self.index = self.index.checked_sub(1)?;
        self.entries.get(self.index)
    }

    /// Moves to the next snapshot.
    pub fn redo(&mut self) -> Option<&S> {
        self.seal();
        let snapshot = self.entries.get(self.index + 1)?;
        self.index += 1;
        Some(snapshot)
    }

    /// Rewrites every snapshot while preserving the cursor.
    pub fn map(&mut self, mut update: impl FnMut(&S) -> S) {
        for state in &mut self.entries {
            *state = update(state);
        }
    }

    /// Starts again from an external state.
    pub fn reset(&mut self, state: S) {
        self.entries.clear();
        self.entries.push(state);
        self.index = 0;
        self.seal();
    }
}

/// How long a settled draft may wait for controlled state.
pub const LATE_VALUE_WAIT: Duration = Duration::from_secs(1);

struct DraftWait {
    _subscription: Subscription,
    _timer: Task<()>,
    clear: Box<dyn FnOnce()>,
}

fn finish_draft(wait: &RefCell<Option<DraftWait>>, clear: bool) {
    let wait = wait.borrow_mut().take();
    if let Some(wait) = wait {
        let DraftWait {
            _subscription,
            _timer,
            clear: clear_draft,
        } = wait;
        drop(_subscription);
        drop(_timer);
        if clear {
            clear_draft();
        }
    }
}

/// Clears a draft when the projected store value changes or after one second.
/// If the value already changed, clears immediately. Calling the returned
/// function stops the wait without clearing the draft.
#[doc(alias = "settleDraft")]
pub fn settle_draft<S, K, V>(
    store: &Store<S, K>,
    value: impl Fn(&S) -> V + 'static,
    before: V,
    clear: impl FnOnce() + 'static,
    cx: &mut App,
) -> Box<dyn FnOnce()>
where
    S: Clone + PartialEq + 'static,
    K: Clone + PartialEq + 'static,
    V: PartialEq + 'static,
{
    if value(&store.held()) != before {
        clear();
        return Box::new(|| {});
    }

    let wait = Rc::new(RefCell::new(None));
    let notify = Rc::downgrade(&wait);
    // As in settleDraft, subscribe before part listeners. A projection
    // subscriber would leave the old draft visible to those listeners.
    let observed = store.clone();
    let subscription = store.subscribe(move |_| {
        if value(&observed.held()) != before
            && let Some(wait) = notify.upgrade()
        {
            finish_draft(&wait, true);
        }
    });
    let timer = cx.background_executor().timer(LATE_VALUE_WAIT);
    let deadline = wait.clone();
    let task = cx.spawn(async move |_| {
        timer.await;
        finish_draft(&deadline, true);
    });
    *wait.borrow_mut() = Some(DraftWait {
        _subscription: subscription,
        _timer: task,
        clear: Box::new(clear),
    });
    Box::new(move || finish_draft(&wait, false))
}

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
