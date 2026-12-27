use std::{collections::VecDeque, time::Duration};
use web_time::Instant;

use gpui::{App, Bounds, KeyDownEvent, Pixels, Point, Window};

type TransferWriter = dyn Fn(Option<&TransferDraft>);
type ReorderWriter = dyn Fn(Option<ReorderDraft<'_>>);
type TransferFormatter = dyn Fn(&TransferMessage) -> String;
type ReorderFormatter = dyn Fn(&ReorderMessage) -> String;

/// Input that picked up an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderInput {
    /// A keyboard pickup.
    Keyboard,
    /// A pointer pickup after the drag threshold.
    Pointer,
}

/// Navigation commands while a keyboard pickup is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderKey {
    /// Move one position toward the start.
    Previous,
    /// Move one position toward the end.
    Next,
    /// Move to the first position.
    Home,
    /// Move to the last position.
    End,
}

/// Keyed lists in their navigation order. Item keys identify a single item across all lists.
pub type TransferLists = Vec<(String, Vec<String>)>;

/// A movement announcement's phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MovePhase {
    /// The item or group was picked up.
    Grab,
    /// The draft changed.
    Move,
    /// The pickup ended at its destination.
    Drop,
    /// The pickup returned to the committed position.
    Cancel,
}

/// Why a new order was proposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderReason {
    /// A pointer release.
    #[doc(alias = "drag")]
    Drag,
    /// A keyboard drop.
    #[doc(alias = "move-key")]
    MoveKey,
    /// A direct move requested by the caller.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Transfer operations share the three input reasons with reordering.
pub type TransferReason = ReorderReason;

/// Data available to a localized or accessible announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReorderMessage {
    /// Lifecycle phase.
    pub r#type: MovePhase,
    /// Picked-up item, even when a group moved.
    pub key: String,
    /// Display name for the picked-up item.
    pub label: String,
    /// Number of moving items.
    pub count: usize,
    /// One-based position of the picked-up item.
    pub position: usize,
    /// Number of items in its list.
    pub total: usize,
}

/// Data available to a transfer announcement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferMessage {
    /// Lifecycle phase.
    pub r#type: MovePhase,
    /// Picked-up item, even when a group moved.
    pub key: String,
    /// Display name for the picked-up item.
    pub label: String,
    /// Number of moving items.
    pub count: usize,
    /// One-based position of the picked-up item.
    pub position: usize,
    /// Number of items in its list.
    pub total: usize,

    /// Display name of its current list.
    pub list: String,
}

impl TransferMessage {
    fn item(&self) -> ReorderMessage {
        ReorderMessage {
            r#type: self.r#type,
            key: self.key.clone(),
            label: self.label.clone(),
            count: self.count,
            position: self.position,
            total: self.total,
        }
    }
}

/// Default English text for a reorder announcement.
#[must_use]
#[doc(alias = "reorderMessage")]
pub fn reorder_message(message: &ReorderMessage) -> String {
    movement_message(message, None)
}

/// Default English text for a transfer announcement.
#[must_use]
#[doc(alias = "transferMessage")]
pub fn transfer_message(message: &TransferMessage) -> String {
    movement_message(&message.item(), Some(&message.list))
}

fn movement_message(message: &ReorderMessage, list: Option<&str>) -> String {
    let ReorderMessage {
        r#type: phase,
        label,
        count,
        position,
        total,
        ..
    } = message;
    let at = match list {
        Some(list) => format!("{list}, position {position} of {total}"),
        None => format!("position {position} of {total}"),
    };
    let label = if *count > 1 {
        format!("{count} items")
    } else {
        label.clone()
    };
    match phase {
        MovePhase::Grab => format!("Picked up {label}, {at}."),
        MovePhase::Move => format!("{label}, {at}."),
        MovePhase::Drop if list.is_some() => format!("Dropped {label} in {at}."),
        MovePhase::Drop => format!("Dropped {label} at {at}."),
        MovePhase::Cancel => format!("Moved {label} back to {at}."),
    }
}

/// An item's original list when a block is committed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferOrigin {
    /// Item included in the proposal.
    pub key: String,
    /// Its committed list before the move.
    pub from: String,
}

/// Details sent with a transfer proposal before it changes committed state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferChange {
    /// Input that triggered the proposal.
    pub reason: ReorderReason,
    /// Picked-up item.
    pub key: String,
    /// Source list of that item.
    pub from: String,
    /// Destination list.
    pub to: String,
    /// Zero-based destination position of the picked-up item.
    pub index: usize,
    /// Original list of each moved item, in committed order.
    pub moved: Vec<TransferOrigin>,
}

type Group = dyn Fn(&str) -> Vec<String>;
type Disabled = dyn Fn(&str) -> bool;
type Accepts = dyn Fn(&str, &str) -> bool;
type AcceptsIn = dyn Fn(&TransferLists, &str, &str) -> bool;
type MoveStep = dyn FnMut(&mut dyn FnMut());
type Label = dyn Fn(&str) -> Option<String>;
type TransferSet = dyn FnMut(&TransferLists, &TransferChange) -> bool;
type ReorderSet = dyn FnMut(&[String], ReorderReason) -> bool;

/// Callbacks for a transfer session.
#[derive(Default)]
pub struct TransferOptions {
    /// Reads authoritative lists from the owning store.
    pub key: Option<Box<dyn Fn() -> TransferLists>>,
    /// Publishes live drafts to the owning store.
    pub draft: Option<Box<TransferWriter>>,
    /// Navigation order for cross-list moves.
    pub order: Option<Box<dyn Fn() -> Vec<String>>>,
    /// Localizes announcements.
    pub message: Option<Box<TransferFormatter>>,
    /// Edge-scroll configuration. Pass false to disable.
    #[doc(alias = "createAutoScroll")]
    pub create_auto_scroll: super::DragScroll,
    /// Synchronous update batch around each draft operation.
    pub step: Option<Box<MoveStep>>,
    /// Wait for the owner to confirm drop proposals via `Transfer::replace_lists`.
    pub controlled: bool,
    /// Items to gather with the pickup, in addition to the picked-up item.
    pub group: Option<Box<Group>>,
    /// Rejects pickup and group membership for disabled items.
    pub disabled: Option<Box<Disabled>>,
    /// Rejects moving an item into a different list.
    pub accepts: Option<Box<Accepts>>,
    /// Overrides item names in announcements.
    pub label: Option<Box<Label>>,
    /// Overrides list names in announcements.
    #[doc(alias = "listLabel")]
    pub list_label: Option<Box<Label>>,
    /// Approves a changed order before it becomes committed.
    pub set: Option<Box<TransferSet>>,
    /// Receives announcements for each successful step.
    pub announce: Option<Box<dyn FnMut(TransferMessage)>>,
}

impl std::fmt::Debug for TransferOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransferOptions")
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

/// What the lists display during an active pickup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferDraft {
    /// Picked-up item.
    pub key: String,
    /// Moving block, in list order.
    pub keys: Vec<String>,
    /// Source list at pickup.
    pub from: String,
    /// Draft list contents.
    pub lists: TransferLists,
    /// Input that began the pickup.
    pub pointer: bool,
}

/// A draft-based reorder and transfer controller for keyed lists.
pub struct Transfer {
    session: super::binding::DragSession,
    items: super::Targets<String>,
    containers: super::Targets<String>,
    announcement: Option<String>,
    lists: TransferLists,
    draft: Option<TransferDraft>,
    pending: VecDeque<TransferLists>,
    deadline: Option<Instant>,
    draft_moved: bool,
    keyboard_pickup: bool,
    step: Option<Box<MoveStep>>,
    accepts_in: Option<Box<AcceptsIn>>,
    options: TransferOptions,
}

impl std::fmt::Debug for Transfer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transfer")
            .field("lists", &self.lists)
            .field("draft", &self.draft)
            .field("pending", &self.pending)
            .field("deadline", &self.deadline)
            .field("draft_moved", &self.draft_moved)
            .field("keyboard_pickup", &self.keyboard_pickup)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// Creates a controller with the supplied committed lists.
#[must_use]
#[doc(alias = "createTransfer")]
pub fn create_transfer(lists: TransferLists, mut options: TransferOptions) -> Transfer {
    let lists = options.key.as_ref().map_or(lists, |read| read());
    Transfer {
        session: Default::default(),
        items: Default::default(),
        containers: Default::default(),
        announcement: None,
        lists,
        draft: None,
        pending: VecDeque::new(),
        deadline: None,
        draft_moved: false,
        keyboard_pickup: false,
        step: options.step.take(),
        accepts_in: None,
        options,
    }
}

fn locate(lists: &TransferLists, key: &str) -> Option<(usize, usize)> {
    lists.iter().enumerate().find_map(|(list, (_, keys))| {
        keys.iter()
            .position(|item| item == key)
            .map(|index| (list, index))
    })
}

fn transferred(lists: &TransferLists, keys: &[String], list: usize, index: usize) -> TransferLists {
    let mut next = lists.clone();
    for (_, items) in &mut next {
        items.retain(|item| !keys.contains(item));
    }
    let into = &mut next[list].1;
    let index = index.min(into.len());
    into.splice(index..index, keys.iter().cloned());
    next
}

impl Transfer {
    /// Adds a destination rule that can inspect the lists being moved or rebased.
    /// Items already in the destination can still be reordered there.
    #[must_use]
    pub fn with_accepts_in(
        mut self,
        accepts: impl Fn(&TransferLists, &str, &str) -> bool + 'static,
    ) -> Self {
        self.accepts_in = Some(Box::new(accepts));
        self
    }

    fn in_step<T>(&mut self, operation: impl FnOnce(&mut Self) -> T) -> T {
        let Some(mut step) = self.step.take() else {
            return operation(self);
        };
        let mut operation = Some(operation);
        let mut result = None;
        step(&mut || {
            if let Some(operation) = operation.take() {
                result = Some(operation(self));
            }
        });
        self.step = Some(step);
        result.expect("movement step must invoke its operation")
    }

    /// The authoritative lists.
    #[must_use]
    pub fn committed(&self) -> &TransferLists {
        &self.lists
    }

    /// The active draft, if an item has been picked up.
    #[must_use]
    pub fn draft(&self) -> Option<&TransferDraft> {
        self.draft.as_ref()
    }

    /// Lists to render, including an active draft.
    #[must_use]
    pub fn lists(&self) -> &TransferLists {
        self.draft
            .as_ref()
            .map_or_else(|| self.latest(), |draft| &draft.lists)
    }

    fn latest(&self) -> &TransferLists {
        if self.deadline.is_some_and(|at| at <= Instant::now()) {
            return &self.lists;
        }
        self.pending.back().unwrap_or(&self.lists)
    }

    /// Schedule a refresh for this instant if the owner has not acknowledged the drop.
    #[must_use]
    pub fn pending_deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Discard timed-out proposals and rebase any pickup on the authoritative order.
    pub fn expire_pending(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|at| at <= now) {
            self.reject_pending();
            true
        } else {
            false
        }
    }

    /// Rolls back drop proposals that the owner has not confirmed.
    pub fn reject_pending(&mut self) {
        if !self.pending.is_empty() {
            let committed = self.lists.clone();
            self.apply_lists(committed, true);
        }
    }

    /// Whether the item is in the moving block.
    #[must_use]
    pub fn moving(&self, key: &str) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|d| d.keys.iter().any(|item| item == key))
    }

    /// Whether the item is currently being dragged by the pointer.
    #[must_use]
    pub fn dragging(&self, key: &str) -> bool {
        self.moving(key) && self.draft.as_ref().is_some_and(|d| d.pointer)
    }

    /// Latest localized text for a native live region.
    #[must_use]
    pub fn announcement(&self) -> Option<&str> {
        self.announcement.as_deref()
    }
    fn publish(&self) {
        if let Some(write) = &self.options.draft {
            write(self.draft.as_ref());
        }
    }
    fn follow(&mut self) {
        self.expire_pending(Instant::now());
        if let Some(read) = &self.options.key {
            let current = read();
            if current != self.lists || self.pending.contains(&current) {
                self.replace_lists(current);
            }
        }
    }
    fn disabled(&self, key: &str) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(key))
    }

    fn takes(&self, lists: &TransferLists, list: usize, key: &str) -> bool {
        let (name, items) = &lists[list];
        items.iter().any(|item| item == key)
            || (self
                .options
                .accepts
                .as_ref()
                .is_none_or(|accepts| accepts(key, name))
                && self
                    .accepts_in
                    .as_ref()
                    .is_none_or(|accepts| accepts(lists, key, name)))
    }

    fn announce(&mut self, phase: MovePhase, key: &str, count: usize) {
        self.announce_in(phase, key, count, None);
    }

    fn announce_in(
        &mut self,
        phase: MovePhase,
        key: &str,
        count: usize,
        order: Option<TransferLists>,
    ) {
        let lists = order.as_ref().unwrap_or_else(|| self.lists());
        let Some((list, index)) = locate(lists, key) else {
            return;
        };
        let (name, entries) = &lists[list];
        let message = TransferMessage {
            r#type: phase,
            key: key.into(),
            count,
            position: index + 1,
            total: entries.len(),
            label: self
                .options
                .label
                .as_ref()
                .and_then(|label| label(key))
                .unwrap_or_else(|| key.into()),
            list: self
                .options
                .list_label
                .as_ref()
                .and_then(|label| label(name))
                .unwrap_or_else(|| name.clone()),
        };
        self.announcement = Some(
            self.options
                .message
                .as_ref()
                .map_or_else(|| transfer_message(&message), |format| format(&message)),
        );
        if let Some(announce) = self.options.announce.as_mut() {
            announce(message);
        }
    }

    /// Picks up and gathers the enabled members of the supplied item's group.
    pub fn grab(&mut self, key: &str, input: ReorderInput) -> bool {
        self.follow();
        if self.draft.is_some() || self.disabled(key) {
            return false;
        }
        let latest = self.latest();
        let Some((list, index)) = locate(latest, key) else {
            return false;
        };
        let group = self
            .options
            .group
            .as_ref()
            .map_or_else(Vec::new, |group| group(key));
        let keys: Vec<String> = latest
            .iter()
            .flat_map(|(_, items)| items)
            .filter(|item| {
                item.as_str() == key
                    || (group.contains(item)
                        && !self.disabled(item)
                        && self.takes(latest, list, item))
            })
            .cloned()
            .collect();
        let index = latest[list].1[..index]
            .iter()
            .filter(|item| !keys.contains(item))
            .count();
        let lists = transferred(latest, &keys, list, index);
        let count = keys.len();
        let draft = TransferDraft {
            key: key.into(),
            keys,
            from: latest[list].0.clone(),
            lists,
            pointer: input == ReorderInput::Pointer,
        };
        self.in_step(|this| {
            this.draft = Some(draft);
            this.draft_moved = false;
            this.keyboard_pickup = false;
            this.publish();
            this.announce(MovePhase::Grab, key, count);
        });
        true
    }

    /// Replaces authoritative lists, preserving the active draft's insertion
    /// relative to surviving items. The pickup ends if its target is removed.
    pub fn replace_lists(&mut self, lists: TransferLists) {
        self.expire_pending(Instant::now());
        let active = self.draft.is_some();
        self.apply_lists(lists, false);
        if active {
            self.publish();
        }
    }

    fn apply_lists(&mut self, lists: TransferLists, reject_pending: bool) {
        let old = self.pending.back().unwrap_or(&self.lists).clone();
        if reject_pending {
            self.pending.clear();
        } else if let Some(acknowledged) = self.pending.iter().position(|pending| *pending == lists)
        {
            self.pending.drain(..=acknowledged);
            if !self.pending.is_empty() {
                self.deadline = Some(Instant::now() + Duration::from_secs(1));
            }
        } else if self.lists != lists {
            self.pending.clear();
        }
        if self.pending.is_empty() {
            self.deadline = None;
        }
        self.lists = lists;
        if *self.latest() == old {
            return;
        }
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let lists = self.latest();
        let Some((source, at)) = locate(lists, &draft.key) else {
            return;
        };
        let (old_destination, block_at) =
            locate(&draft.lists, &draft.keys[0]).expect("draft contains its block");
        draft.from = lists[source].0.clone();
        draft.keys = lists
            .iter()
            .flat_map(|(_, entries)| entries)
            .filter(|key| draft.keys.contains(key))
            .cloned()
            .collect();
        let (target, index) = if self.draft_moved {
            let name = &draft.lists[old_destination].0;
            let Some(target) = lists.iter().position(|(list, _)| list == name) else {
                return;
            };
            if !draft.keys.iter().all(|key| self.takes(lists, target, key)) {
                return;
            }
            let index = draft.lists[old_destination].1[..block_at]
                .iter()
                .filter(|key| lists[target].1.contains(key))
                .count();
            (target, index)
        } else {
            let index = lists[source].1[..at]
                .iter()
                .filter(|key| !draft.keys.contains(key))
                .count();
            (source, index)
        };
        draft.lists = transferred(lists, &draft.keys, target, index);
        self.draft = Some(draft);
    }

    /// Moves the block to an insertion index among the other items in a list.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the draft stays active until the
    /// move applies.
    #[doc(alias = "moveTo")]
    pub fn move_to(&mut self, list: &str, index: usize) -> bool {
        self.follow();
        self.move_synced(list, index)
    }

    fn move_synced(&mut self, list: &str, index: usize) -> bool {
        let Some(draft) = self.draft.as_ref() else {
            return false;
        };
        let Some(target) = draft.lists.iter().position(|(name, _)| name == list) else {
            return false;
        };
        if !draft
            .keys
            .iter()
            .all(|key| self.takes(&draft.lists, target, key))
        {
            return false;
        }
        let next = transferred(&draft.lists, &draft.keys, target, index);
        if next == draft.lists {
            return false;
        }
        let (key, count) = (draft.key.clone(), draft.keys.len());
        self.in_step(|this| {
            this.draft.as_mut().expect("draft is active").lists = next;
            this.draft_moved = true;
            this.publish();
            this.announce(MovePhase::Move, &key, count);
        });
        true
    }

    /// Moves within the active block's list using a keyboard navigation command.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a draft always contains its block.
    pub fn key(&mut self, key: ReorderKey) -> bool {
        self.follow();
        let Some(draft) = self.draft.as_ref().filter(|d| !d.pointer) else {
            return false;
        };
        let (list, index) = locate(&draft.lists, &draft.keys[0]).expect("draft contains its block");
        let (name, items) = &draft.lists[list];
        let next = match key {
            ReorderKey::Previous => index.saturating_sub(1),
            ReorderKey::Next => index + 1,
            ReorderKey::Home => 0,
            ReorderKey::End => items.len(),
        };
        self.move_synced(&name.clone(), next)
    }

    /// Moves the keyboard draft to the next eligible list in the given direction.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a draft always contains its block.
    pub fn across(&mut self, forward: bool) -> bool {
        self.follow();
        let Some(draft) = self.draft.as_ref().filter(|d| !d.pointer) else {
            return false;
        };
        let (list, index) = locate(&draft.lists, &draft.keys[0]).expect("draft contains its block");
        let mut names: Vec<_> = self.options.order.as_ref().map_or_else(
            || draft.lists.iter().map(|entry| entry.0.clone()).collect(),
            |order| order(),
        );
        if !forward {
            names.reverse();
        }
        let Some(at) = names.iter().position(|name| name == &draft.lists[list].0) else {
            return false;
        };
        names.drain(..=at);
        names.into_iter().any(|name| self.move_synced(&name, index))
    }

    /// Updates a pointer pickup using registered list and row bounds. The list
    /// nearest the pointer wins, with binding order breaking ties.
    pub fn pointer_position(
        &mut self,
        pointer: Point<Pixels>,
        lists: impl IntoIterator<Item = (impl AsRef<str>, Bounds<Pixels>)>,
        row: impl Fn(&str) -> Option<Bounds<Pixels>>,
    ) -> bool {
        self.follow();
        let Some(draft) = self.draft.as_ref().filter(|d| d.pointer) else {
            return false;
        };
        let target = lists
            .into_iter()
            .filter(|(name, _)| draft.lists.iter().any(|(list, _)| list == name.as_ref()))
            .min_by(|(_, a), (_, b)| distance(*a, pointer).total_cmp(&distance(*b, pointer)));
        let Some((name, _)) = target else {
            return false;
        };
        let name = name.as_ref();
        let Some((_, rows)) = draft.lists.iter().find(|(list, _)| list == name) else {
            return false;
        };
        let index = rows
            .iter()
            .filter(|key| !draft.keys.contains(key))
            .filter(|key| {
                let middle = row(key).map_or(Pixels::ZERO, |rect| rect.center().y);
                pointer.y > middle
            })
            .count();
        self.move_synced(name, index)
    }

    /// Commits the draft once if changed and approved, or clears a rejected draft.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the draft stays active until it
    /// commits.
    pub fn drop(&mut self) -> bool {
        self.follow();
        if self.draft.is_none() {
            return false;
        }
        self.in_step(|this| {
            let draft = this.draft.take().expect("draft is active");
            let reason = if draft.pointer {
                ReorderReason::Drag
            } else {
                ReorderReason::MoveKey
            };
            this.publish();
            this.commit(draft.lists, &draft.key, &draft.keys, reason)
        })
    }

    /// Cancels an active pickup and announces its committed position.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: the draft stays active until it
    /// cancels.
    pub fn cancel(&mut self) -> bool {
        if self.draft.is_none() {
            return false;
        }
        self.in_step(|this| {
            let draft = this.draft.take().expect("draft is active");
            this.publish();
            this.announce(MovePhase::Cancel, &draft.key, draft.keys.len());
        });
        true
    }

    /// Moves one item immediately, using the same veto callback as a drop.
    /// Focus follows the bound item after an accepted change.
    pub fn r#move(
        &mut self,
        key: &str,
        list: &str,
        index: usize,
        window: &Window,
        cx: &mut App,
    ) -> bool {
        self.follow();
        let lists = self.latest();
        if locate(lists, key).is_none() {
            return false;
        }
        let Some(target) = lists.iter().position(|(name, _)| name == list) else {
            return false;
        };
        if !self.takes(lists, target, key) {
            return false;
        }
        let keys = [key.into()];
        let next = transferred(lists, &keys, target, index);
        let focus = self.items.move_focus(&keys[0], window, cx);
        let done = self.commit(next, key, &keys, ReorderReason::Imperative);
        if done && let Some(target) = focus {
            crate::focus::keep_focus(target, window, cx);
        }
        done
    }

    fn commit(
        &mut self,
        next: TransferLists,
        key: &str,
        keys: &[String],
        reason: ReorderReason,
    ) -> bool {
        let latest = self.latest();
        if next == *latest {
            if reason != ReorderReason::Imperative {
                self.announce(MovePhase::Drop, key, keys.len());
            }
            return false;
        }
        let (from, _) = locate(latest, key).expect("move has a source");
        let (to, index) = locate(&next, key).expect("move has a destination");
        let origins = if reason == ReorderReason::Imperative {
            latest
        } else {
            &self.lists
        };
        let moved = origins
            .iter()
            .flat_map(|(from, items)| {
                items
                    .iter()
                    .filter(|item| keys.contains(item))
                    .map(move |key| TransferOrigin {
                        key: key.clone(),
                        from: from.clone(),
                    })
            })
            .collect();
        let change = TransferChange {
            reason,
            key: key.into(),
            from: latest[from].0.clone(),
            to: next[to].0.clone(),
            index,
            moved,
        };
        if self
            .options
            .set
            .as_mut()
            .is_some_and(|set| !set(&next, &change))
        {
            if reason != ReorderReason::Imperative {
                self.announce(MovePhase::Cancel, key, keys.len());
            }
            return false;
        }
        if self.options.controlled {
            if reason == ReorderReason::Imperative {
                self.announce_in(MovePhase::Drop, key, keys.len(), Some(next));
                return true;
            }
            self.pending.push_back(next);
            self.deadline = Some(Instant::now() + Duration::from_secs(1));
        } else if reason == ReorderReason::Imperative && self.draft.is_some() {
            self.replace_lists(next.clone());
            self.announce_in(MovePhase::Drop, key, keys.len(), Some(next));
            return true;
        } else {
            self.replace_lists(next);
        }
        self.announce(MovePhase::Drop, key, keys.len());
        true
    }
}

fn distance(rect: Bounds<Pixels>, point: Point<Pixels>) -> f32 {
    let x = (rect.left() - point.x)
        .max(point.x - rect.right())
        .max(Pixels::ZERO);
    let y = (rect.top() - point.y)
        .max(point.y - rect.bottom())
        .max(Pixels::ZERO);
    f32::from(x).hypot(f32::from(y))
}

/// How to propagate a key after processing a pickup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveKeyResult {
    /// No pickup handled the key.
    Unhandled,
    /// The movement controller owns the key.
    Handled,
    /// A pickup ended and normal Tab navigation should run.
    ContinueTab,
}

impl MoveKeyResult {
    /// Applies the result to GPUI key dispatch, allowing ordinary Tab navigation.
    pub fn apply(self, window: &mut Window, cx: &mut App) {
        if self == Self::Handled {
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

impl Transfer {
    /// Handles GPUI keystrokes for a transfer list, including RTL list navigation.
    pub fn keydown(&mut self, event: &KeyDownEvent, item: &str, rtl: bool) -> MoveKeyResult {
        self.key_down_for(event, item, rtl, None)
    }

    fn key_down_for(
        &mut self,
        event: &KeyDownEvent,
        item: &str,
        rtl: bool,
        order: Option<(ReorderOrientation, usize)>,
    ) -> MoveKeyResult {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let modified =
            stroke.modifiers.alt || stroke.modifiers.control || stroke.modifiers.platform;
        if self.draft.is_none() {
            return if !modified
                && !event.is_held
                && matches!(key, "space" | "enter")
                && self.grab(item, ReorderInput::Keyboard)
            {
                self.keyboard_pickup = true;
                MoveKeyResult::Handled
            } else {
                MoveKeyResult::Unhandled
            };
        }
        if self.dragging(&self.draft.as_ref().expect("draft is active").key) {
            return MoveKeyResult::Handled;
        }
        match key {
            "tab" => {
                self.cancel();
                return MoveKeyResult::ContinueTab;
            }
            "escape" => {
                self.cancel();
            }
            "space" | "enter" if !event.is_held => {
                self.drop();
            }
            "home" | "end" if order.is_none() || !modified => {
                self.key(if key == "home" {
                    ReorderKey::Home
                } else {
                    ReorderKey::End
                });
            }
            "up" | "down" if order.is_none() => {
                self.key(if key == "up" {
                    ReorderKey::Previous
                } else {
                    ReorderKey::Next
                });
            }
            "left" | "right" if order.is_none() && !modified => {
                self.across((key == "right") != rtl);
            }
            _ if !modified => {
                if let Some((orientation, columns)) = order {
                    let step = match key {
                        "left" | "right" if orientation != ReorderOrientation::Vertical => {
                            if (key == "right") != rtl { 1 } else { -1 }
                        }
                        "up" | "down" if orientation != ReorderOrientation::Horizontal => {
                            let amount = if orientation == ReorderOrientation::Grid {
                                columns.max(1) as isize
                            } else {
                                1
                            };
                            if key == "down" { amount } else { -amount }
                        }
                        _ => 0,
                    };
                    self.follow();
                    let Some(draft) = self.draft.as_ref() else {
                        return MoveKeyResult::Handled;
                    };
                    let (_, at) =
                        locate(&draft.lists, &draft.keys[0]).expect("draft contains its block");
                    let end = draft.lists[0].1.len() - draft.keys.len();
                    if step != 0
                        && let Some(next) = at.checked_add_signed(step)
                        && next <= end
                    {
                        self.move_synced("", next);
                    }
                }
            }
            _ => {}
        }
        MoveKeyResult::Handled
    }

    /// Cancels a pickup started by a keystroke when focus leaves its handle.
    pub fn focus_left(&mut self) -> bool {
        self.keyboard_pickup && self.cancel()
    }
    /// Cancels a keystroke pickup if focus left the given item.
    pub fn focus_left_from(&mut self, item: &str) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.key == item) && self.focus_left()
    }
}

/// Geometry for a reorderable list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReorderOrientation {
    /// Items run top to bottom.
    #[default]
    #[doc(alias = "vertical")]
    Vertical,
    /// Items run along a horizontal line.
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Items wrap in rows.
    #[doc(alias = "grid")]
    Grid,
}

/// Counts the first row from item tops in render order. The minimum is one.
#[must_use]
pub fn reorder_grid_columns(tops: &[Pixels]) -> usize {
    let Some(&first) = tops.first() else {
        return 1;
    };
    tops.iter()
        .take_while(|&&top| f32::from(top - first).abs() < 1.)
        .count()
        .max(1)
}

/// Callbacks and geometry for a single-list reorder controller.
#[derive(Default)]
pub struct ReorderOptions {
    /// The slot used when registering measured parts.
    pub slot: crate::kernel::SlotName,
    /// Reads the authoritative order from the owning store.
    pub key: Option<Box<dyn Fn() -> Vec<String>>>,
    /// Publishes the current draft to the owning store.
    pub draft: Option<Box<ReorderWriter>>,
    /// Float a preview instead of drawing the source in place.
    pub preview: bool,
    /// Edge scrolling while dragging a preview.
    #[doc(alias = "createAutoScroll")]
    pub create_auto_scroll: super::DragScroll,
    /// Localizes announcements.
    pub message: Option<Box<ReorderFormatter>>,
    /// Synchronous update batch around draft operations.
    pub step: Option<Box<MoveStep>>,
    /// Wait for the owner to confirm drop proposals via `Reorder::replace_order`.
    pub controlled: bool,
    /// Layout controls arrows and pointer hit testing.
    pub orientation: ReorderOrientation,
    /// Keys that should move with the picked-up item.
    pub group: Option<Box<Group>>,
    /// Rejects pickup for disabled items.
    pub disabled: Option<Box<Disabled>>,
    /// Overrides the item name in announcements.
    pub label: Option<Box<Label>>,
    /// Approves a proposed order.
    pub set: Option<Box<ReorderSet>>,
    /// Receives announcements for each successful step.
    pub announce: Option<Box<dyn FnMut(ReorderMessage)>>,
}

impl std::fmt::Debug for ReorderOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReorderOptions")
            .field("controlled", &self.controlled)
            .field("orientation", &self.orientation)
            .finish_non_exhaustive()
    }
}

/// What the list displays during an active pickup.
#[derive(Clone, Copy, Debug)]
pub struct ReorderDraft<'a> {
    /// Picked-up item.
    pub key: &'a str,
    /// Moving block in list order.
    pub keys: &'a [String],
    /// Draft ordering of all items.
    pub order: &'a [String],
    /// Input that began the pickup.
    pub pointer: bool,
}

/// A keyed single-list reorder controller with group pickups and announcements.
#[derive(Debug)]
pub struct Reorder {
    slot: crate::kernel::SlotName,
    preview: bool,
    transfer: Transfer,
    orientation: ReorderOrientation,
}

/// Constructs a reorder controller with the supplied committed order.
#[must_use]
#[doc(alias = "createReorder")]
pub fn create_reorder(order: Vec<String>, options: ReorderOptions) -> Reorder {
    let ReorderOptions {
        slot,
        key,
        draft,
        preview,
        create_auto_scroll,
        step,
        message,
        controlled,
        orientation,
        group,
        disabled,
        label,
        set,
        announce,
    } = options;
    Reorder {
        slot,
        preview,
        transfer: create_transfer(
            vec![(String::new(), order)],
            TransferOptions {
                step,
                create_auto_scroll,
                key: key.map(|read| {
                    Box::new(move || vec![(String::new(), read())])
                        as Box<dyn Fn() -> TransferLists>
                }),
                draft: draft.map(|write| {
                    Box::new(move |value: Option<&TransferDraft>| {
                        write(value.map(|d| ReorderDraft {
                            key: &d.key,
                            keys: &d.keys,
                            order: &d.lists[0].1,
                            pointer: d.pointer,
                        }))
                    }) as Box<TransferWriter>
                }),
                message: Some(Box::new(move |m| {
                    message
                        .as_ref()
                        .map_or_else(|| reorder_message(&m.item()), |format| format(&m.item()))
                })),
                controlled,
                group,
                disabled,
                label,
                set: set.map(|mut set| {
                    Box::new(move |lists: &TransferLists, change: &TransferChange| {
                        set(&lists[0].1, change.reason)
                    }) as Box<TransferSet>
                }),
                announce: announce.map(|mut announce| {
                    Box::new(move |message: TransferMessage| announce(message.item()))
                        as Box<dyn FnMut(TransferMessage)>
                }),
                ..Default::default()
            },
        ),
        orientation,
    }
}

impl Reorder {
    /// Latest localized announcement for the native live region.
    #[must_use]
    pub fn announcement(&self) -> Option<&str> {
        self.transfer.announcement()
    }

    /// The deadline for the most recent unacknowledged drop.
    #[must_use]
    pub fn pending_deadline(&self) -> Option<Instant> {
        self.transfer.pending_deadline()
    }

    /// Roll back any unacknowledged drop that has reached its deadline.
    pub fn expire_pending(&mut self, now: Instant) -> bool {
        self.transfer.expire_pending(now)
    }

    /// The authoritative order.
    #[must_use]
    pub fn committed(&self) -> &[String] {
        &self.transfer.committed()[0].1
    }

    /// The order to render.
    #[must_use]
    pub fn order(&self) -> &[String] {
        &self.transfer.lists()[0].1
    }

    /// The active draft.
    #[must_use]
    pub fn draft(&self) -> Option<ReorderDraft<'_>> {
        let draft = self.transfer.draft()?;
        Some(ReorderDraft {
            key: &draft.key,
            keys: &draft.keys,
            order: &draft.lists[0].1,
            pointer: draft.pointer,
        })
    }

    /// Whether an item is part of the moving block.
    #[must_use]
    pub fn moving(&self, key: &str) -> bool {
        self.transfer.moving(key)
    }

    /// Whether an item is part of a pointer pickup.
    #[must_use]
    pub fn dragging(&self, key: &str) -> bool {
        self.transfer.dragging(key)
    }

    /// Reconciles an externally updated order with the active draft.
    pub fn replace_order(&mut self, order: Vec<String>) {
        self.transfer.replace_lists(vec![(String::new(), order)]);
    }

    /// Rolls back drop proposals that the owner has not confirmed.
    pub fn reject_pending(&mut self) {
        self.transfer.reject_pending();
    }

    /// Picks up and gathers the enabled members of the item's group.
    pub fn grab(&mut self, key: &str, input: ReorderInput) -> bool {
        self.transfer.grab(key, input)
    }

    /// Moves the block by insertion index among the other items.
    #[doc(alias = "moveTo")]
    pub fn move_to(&mut self, index: usize) -> bool {
        self.transfer.move_to("", index)
    }

    /// Places a pointer draft by counting the other items it passed.
    /// Supply measured bounds in the same order as the rendered items.
    pub fn pointer_position(
        &mut self,
        pointer: Point<Pixels>,
        rtl: bool,
        bounds: impl IntoIterator<Item = (impl AsRef<str>, Bounds<Pixels>)>,
    ) -> bool {
        self.transfer.follow();
        let Some(draft) = self.draft().filter(|d| d.pointer) else {
            return false;
        };
        let mut remaining: std::collections::HashSet<&str> =
            draft.order.iter().map(String::as_str).collect();
        for key in draft.keys {
            remaining.remove(key.as_str());
        }
        let index = pointer_index(
            self.orientation,
            pointer,
            rtl,
            bounds
                .into_iter()
                .filter(|(key, _)| remaining.contains(key.as_ref()))
                .map(|(_, rect)| rect),
        );
        self.transfer.move_synced("", index)
    }

    /// Handles GPUI keystrokes. For a grid, supply the number of items in its first row.
    pub fn keydown(
        &mut self,
        event: &KeyDownEvent,
        item: &str,
        rtl: bool,
        columns: usize,
    ) -> MoveKeyResult {
        self.transfer
            .key_down_for(event, item, rtl, Some((self.orientation, columns)))
    }

    /// Commits a drop if the proposed order changed and was accepted.
    pub fn drop(&mut self) -> bool {
        self.transfer.drop()
    }

    /// Returns the draft to its committed position.
    pub fn cancel(&mut self) -> bool {
        self.transfer.cancel()
    }

    /// Cancels a pickup started by a keystroke when focus leaves its handle.
    pub fn focus_left(&mut self) -> bool {
        self.transfer.focus_left()
    }

    /// Cancels a keystroke pickup if focus left the given item.
    pub fn focus_left_from(&mut self, item: &str) -> bool {
        self.transfer.focus_left_from(item)
    }

    /// Moves an individual item immediately.
    pub fn r#move(&mut self, key: &str, index: usize, window: &Window, cx: &mut App) -> bool {
        self.transfer.r#move(key, "", index, window, cx)
    }
}

fn pointer_index(
    orientation: ReorderOrientation,
    pointer: Point<Pixels>,
    rtl: bool,
    bounds: impl IntoIterator<Item = Bounds<Pixels>>,
) -> usize {
    bounds
        .into_iter()
        .filter(|rect| {
            let mid = rect.center();
            let passed = if rtl {
                pointer.x < mid.x
            } else {
                pointer.x > mid.x
            };
            match orientation {
                ReorderOrientation::Vertical => pointer.y > mid.y,
                ReorderOrientation::Horizontal => passed,
                ReorderOrientation::Grid => {
                    pointer.y > rect.bottom() || (pointer.y >= rect.top() && passed)
                }
            }
        })
        .count()
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod parity;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn press(
        reorder: &mut Reorder,
        item: &str,
        key: &'static str,
        rtl: bool,
        columns: usize,
    ) -> MoveKeyResult {
        reorder.keydown(
            &KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            },
            item,
            rtl,
            columns,
        )
    }

    #[test]
    fn keyboard_steps_use_the_latest_owner_position() {
        let order = Rc::new(RefCell::new(keys(&["a", "b", "c"])));
        let read = order.clone();
        let mut reorder = create_reorder(
            vec![],
            ReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                ..Default::default()
            },
        );
        press(&mut reorder, "b", "space", false, 1);
        order.borrow_mut().insert(0, "x".into());
        press(&mut reorder, "b", "down", false, 1);
        assert_eq!(reorder.order(), ["x", "a", "c", "b"]);

        let lists = Rc::new(RefCell::new(vec![
            ("left".into(), keys(&["a", "b"])),
            ("right".into(), keys(&["c", "d", "e"])),
        ]));
        let read = lists.clone();
        let mut transfer = create_transfer(
            vec![],
            TransferOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                ..Default::default()
            },
        );
        assert!(transfer.grab("b", ReorderInput::Keyboard));
        lists.borrow_mut()[0].1.insert(0, "x".into());
        assert!(transfer.across(true));
        assert_eq!(transfer.lists()[1].1, ["c", "d", "b", "e"]);
    }

    struct KeyboardReorderView {
        reorder: Reorder,
        rows: [(String, gpui::FocusHandle); 2],
        outside: gpui::FocusHandle,
    }

    impl gpui::Render for KeyboardReorderView {
        fn render(
            &mut self,
            _: &mut Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{InteractiveElement as _, ParentElement as _};

            let rows = self.reorder.order().iter().map(|key| {
                let key = key.clone();
                let handle = &self.rows.iter().find(|(row, _)| row == &key).unwrap().1;
                gpui::div()
                    .track_focus(handle)
                    .child(key.clone())
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        use crate::navigation::{Item, NavigationKey, RovingNavigation};

                        let result = this.reorder.keydown(event, &key, false, 1);
                        if result == MoveKeyResult::Unhandled && event.keystroke.key == "down" {
                            let order = this.reorder.order();
                            let items: Vec<_> = order.iter().cloned().map(Item::new).collect();
                            let index = order.iter().position(|item| item == &key).unwrap();
                            if let Some(next) = RovingNavigation::default().navigate(
                                &items,
                                index,
                                NavigationKey::Down,
                            ) {
                                let handle = &this
                                    .rows
                                    .iter()
                                    .find(|(row, _)| row == &order[next])
                                    .unwrap()
                                    .1;
                                handle.focus(window, cx);
                            }
                        }
                        result.apply(window, cx);
                        cx.notify();
                    }))
            });
            gpui::div()
                .children(rows)
                .child(gpui::div().track_focus(&self.outside).child("Outside"))
        }
    }

    #[gpui::test]
    fn native_focus_roves_then_stays_with_moving_item_until_blur(cx: &mut gpui::TestAppContext) {
        let (fixture, cx) = cx.add_window_view(|window, cx| {
            let rows = ["a", "b"].map(|key| (key.to_owned(), cx.focus_handle()));
            for (key, handle) in &rows {
                let key = key.clone();
                cx.on_focus_out(
                    handle,
                    window,
                    move |this: &mut KeyboardReorderView, _, _, cx| {
                        if this.reorder.focus_left_from(&key) {
                            cx.notify();
                        }
                    },
                )
                .detach();
            }
            KeyboardReorderView {
                reorder: create_reorder(keys(&["a", "b"]), ReorderOptions::default()),
                rows,
                outside: cx.focus_handle(),
            }
        });
        cx.update(|window, app| {
            window.activate_window();
            fixture.read(app).rows[0].1.clone().focus(window, app);
            window.draw(app).clear(app);
        });
        cx.simulate_keystrokes("down");
        cx.update(|window, app| window.draw(app).clear(app));
        cx.update(|window, app| assert!(fixture.read(app).rows[1].1.is_focused(window)));
        cx.simulate_keystrokes("enter up right ctrl-down");
        cx.update(|window, app| {
            let view = fixture.read(app);
            assert!(view.rows[1].1.is_focused(window));
            assert_eq!(view.reorder.order(), ["b", "a"]);
            assert!(view.reorder.moving("b"));
            view.outside.clone().focus(window, app);
            window.draw(app).clear(app);
        });
        cx.update(|window, app| {
            let view = fixture.read(app);
            assert!(view.outside.is_focused(window));
            assert_eq!(view.reorder.order(), ["a", "b"]);
            assert!(view.reorder.draft().is_none());
        });
    }

    #[test]
    fn keyboard_pickup_moves_and_drops_once_inside_steps() {
        let phases = Rc::new(RefCell::new(Vec::new()));
        let events = phases.clone();
        let changes = phases.clone();
        let steps = phases.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d"]),
            ReorderOptions {
                set: Some(Box::new(move |order, reason| {
                    assert_eq!(order, ["a", "c", "d", "b"]);
                    assert_eq!(reason, ReorderReason::MoveKey);
                    changes.borrow_mut().push("change");
                    true
                })),
                announce: Some(Box::new(move |message| {
                    events.borrow_mut().push(match message.r#type {
                        MovePhase::Grab => "grab",
                        MovePhase::Move => "move",
                        MovePhase::Drop => "drop",
                        MovePhase::Cancel => "cancel",
                    });
                })),
                step: Some(Box::new(move |run| {
                    steps.borrow_mut().push("before");
                    run();
                    steps.borrow_mut().push("after");
                })),
                ..Default::default()
            },
        );
        assert_eq!(
            press(&mut reorder, "b", "space", false, 1),
            MoveKeyResult::Handled
        );
        assert!(reorder.moving("b"));
        assert!(!reorder.dragging("b"));
        press(&mut reorder, "b", "down", false, 1);
        press(&mut reorder, "b", "down", false, 1);
        assert_eq!(reorder.order(), ["a", "c", "d", "b"]);
        assert_eq!(reorder.committed(), ["a", "b", "c", "d"]);
        press(&mut reorder, "b", "space", false, 1);
        assert!(reorder.draft().is_none());
        assert_eq!(reorder.committed(), ["a", "c", "d", "b"]);
        assert_eq!(
            &*phases.borrow(),
            &[
                "before", "grab", "after", "before", "move", "after", "before", "move", "after",
                "before", "change", "drop", "after",
            ]
        );
    }

    #[test]
    fn keyboard_navigation_respects_axes_boundaries_and_modifiers() {
        let order = keys(&["a", "b", "c", "d", "e", "f"]);
        let mut reorder = create_reorder(order.clone(), ReorderOptions::default());
        assert_eq!(
            press(&mut reorder, "c", "down", false, 1),
            MoveKeyResult::Unhandled
        );
        press(&mut reorder, "c", "space", false, 1);
        press(&mut reorder, "c", "home", false, 1);
        assert_eq!(reorder.order(), ["c", "a", "b", "d", "e", "f"]);
        press(&mut reorder, "c", "up", false, 1);
        assert_eq!(reorder.order(), ["c", "a", "b", "d", "e", "f"]);
        assert_eq!(
            press(&mut reorder, "c", "right", false, 1),
            MoveKeyResult::Handled
        );
        assert_eq!(
            press(&mut reorder, "c", "ctrl-down", false, 1),
            MoveKeyResult::Handled
        );
        assert_eq!(reorder.order(), ["c", "a", "b", "d", "e", "f"]);
        press(&mut reorder, "c", "end", false, 1);
        assert_eq!(reorder.order(), ["a", "b", "d", "e", "f", "c"]);

        let mut horizontal = create_reorder(
            order.clone(),
            ReorderOptions {
                orientation: ReorderOrientation::Horizontal,
                ..Default::default()
            },
        );
        press(&mut horizontal, "a", "space", true, 1);
        press(&mut horizontal, "a", "left", true, 1);
        assert_eq!(horizontal.order(), ["b", "a", "c", "d", "e", "f"]);

        let mut grid = create_reorder(
            order,
            ReorderOptions {
                orientation: ReorderOrientation::Grid,
                ..Default::default()
            },
        );
        press(&mut grid, "a", "space", false, 3);
        press(&mut grid, "a", "down", false, 3);
        assert_eq!(grid.order(), ["b", "c", "d", "a", "e", "f"]);
        press(&mut grid, "a", "down", false, 3);
        assert_eq!(grid.order(), ["b", "c", "d", "a", "e", "f"]);
        press(&mut grid, "a", "right", false, 3);
        assert_eq!(grid.order(), ["b", "c", "d", "e", "a", "f"]);
        press(&mut grid, "a", "up", false, 3);
        assert_eq!(grid.order(), ["b", "a", "c", "d", "e", "f"]);
    }

    #[test]
    fn disabled_pickup_is_live_and_other_items_can_pass() {
        let disabled = Rc::new(std::cell::Cell::new(true));
        let flag = disabled.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c"]),
            ReorderOptions {
                disabled: Some(Box::new(move |key| key == "b" && flag.get())),
                ..Default::default()
            },
        );
        assert_eq!(
            press(&mut reorder, "b", "space", false, 1),
            MoveKeyResult::Unhandled
        );
        assert!(!reorder.moving("b"));
        press(&mut reorder, "a", "space", false, 1);
        press(&mut reorder, "a", "down", false, 1);
        press(&mut reorder, "a", "space", false, 1);
        assert_eq!(reorder.order(), ["b", "a", "c"]);
        disabled.set(false);
        assert_eq!(
            press(&mut reorder, "b", "space", false, 1),
            MoveKeyResult::Handled
        );
        assert!(reorder.moving("b"));
    }

    #[test]
    fn blur_cancels_keyboard_pickup_but_ignores_programmatic_pickup_after_removal() {
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d"]),
            ReorderOptions {
                controlled: true,
                set: Some(Box::new(|_, _| panic!("cancel must not propose a change"))),
                ..Default::default()
            },
        );
        press(&mut reorder, "a", "space", false, 1);
        press(&mut reorder, "a", "down", false, 1);
        assert!(reorder.focus_left());
        assert_eq!(reorder.order(), ["a", "b", "c", "d"]);
        assert!(reorder.draft().is_none());
        press(&mut reorder, "a", "space", false, 1);
        reorder.replace_order(keys(&["b", "c", "d"]));
        assert!(reorder.draft().is_none());
        assert!(reorder.grab("b", ReorderInput::Keyboard));
        assert!(!reorder.focus_left());
        assert!(reorder.moving("b"));
        assert_eq!(
            press(&mut reorder, "b", "tab", false, 1),
            MoveKeyResult::ContinueTab
        );
        assert!(reorder.draft().is_none());
    }

    #[test]
    fn keyboard_cancel_and_refusal_each_restore_order_in_one_step() {
        let order = keys(&["a", "b", "c", "d", "e", "f"]);
        for end in ["escape", "space"] {
            let steps = Rc::new(std::cell::Cell::new(0));
            let count = steps.clone();
            let mut reorder = create_reorder(
                order.clone(),
                ReorderOptions {
                    group: Some(Box::new(|_| keys(&["a", "f"]))),
                    set: Some(Box::new(move |_, _| {
                        assert_eq!(end, "space");
                        false
                    })),
                    step: Some(Box::new(move |run| {
                        count.set(count.get() + 1);
                        run();
                    })),
                    ..Default::default()
                },
            );
            press(&mut reorder, "a", "space", false, 1);
            press(&mut reorder, "a", "down", false, 1);
            assert_ne!(reorder.order(), order);
            press(&mut reorder, "a", end, false, 1);
            assert_eq!(steps.get(), 3);
            assert_eq!(reorder.order(), order);
            assert!(reorder.draft().is_none());
        }
    }

    #[test]
    fn owner_reorder_rebases_unmoved_items_moved_items_and_reversed_groups() {
        type Case<'a> = (
            &'a [&'a str],
            Option<usize>,
            &'a [&'a str],
            &'a [&'a str],
            bool,
        );
        let cases: &[Case<'_>] = &[
            (
                &[],
                None,
                &["b", "a", "c", "d"],
                &["b", "a", "c", "d"],
                false,
            ),
            (
                &[],
                Some(1),
                &["d", "c", "b", "a", "e"],
                &["d", "a", "c", "b", "e"],
                true,
            ),
            (
                &["a", "b"],
                Some(1),
                &["b", "a", "c", "d"],
                &["c", "b", "a", "d"],
                true,
            ),
        ];
        for &(group, index, owner, expected, changed) in cases {
            let group = keys(group);
            let mut reorder = create_reorder(
                keys(&["a", "b", "c", "d"]),
                ReorderOptions {
                    group: Some(Box::new(move |_| group.clone())),
                    ..Default::default()
                },
            );
            assert!(reorder.grab("a", ReorderInput::Keyboard));
            if let Some(index) = index {
                assert!(reorder.move_to(index));
            }
            reorder.replace_order(keys(owner));
            assert_eq!(reorder.order(), expected);
            assert_eq!(reorder.drop(), changed);
            assert_eq!(reorder.committed(), expected);
        }
    }

    #[test]
    fn controlled_acknowledgment_releases_draft_without_an_extra_step() {
        let steps = Rc::new(std::cell::Cell::new(0));
        let count = steps.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d"]),
            ReorderOptions {
                controlled: true,
                step: Some(Box::new(move |run| {
                    count.set(count.get() + 1);
                    run();
                })),
                ..Default::default()
            },
        );
        press(&mut reorder, "a", "space", false, 1);
        press(&mut reorder, "a", "down", false, 1);
        press(&mut reorder, "a", "space", false, 1);
        assert!(reorder.draft().is_none());
        assert_eq!(reorder.order(), ["b", "a", "c", "d"]);
        assert_eq!(steps.get(), 3);

        reorder.replace_order(keys(&["b", "a", "c", "d"]));
        assert_eq!(reorder.committed(), ["b", "a", "c", "d"]);
        assert_eq!(reorder.order(), ["b", "a", "c", "d"]);
        assert!(reorder.pending_deadline().is_none());
        assert_eq!(steps.get(), 3);

        press(&mut reorder, "a", "space", false, 1);
        press(&mut reorder, "a", "up", false, 1);
        press(&mut reorder, "a", "space", false, 1);
        reorder.replace_order(keys(&["a", "b", "c"]));
        assert_eq!(reorder.order(), ["a", "b", "c"]);
        assert!(reorder.draft().is_none());
        assert_eq!(steps.get(), 6);
    }

    #[test]
    fn scroll_relayout_reorders_at_a_stationary_pointer() {
        use gpui::{point, px, size};

        let mut reorder = create_reorder(keys(&["a", "b", "c", "d"]), ReorderOptions::default());
        let rows = |offset| {
            ["a", "b", "c", "d"]
                .into_iter()
                .enumerate()
                .map(move |(index, key)| {
                    (
                        key,
                        Bounds::new(
                            point(px(0.), px(index as f32 * 40. - offset)),
                            size(px(100.), px(40.)),
                        ),
                    )
                })
        };
        assert!(reorder.grab("a", ReorderInput::Pointer));
        let pointer = point(px(10.), px(65.));
        assert!(reorder.pointer_position(pointer, false, rows(0.)));
        assert_eq!(reorder.order(), ["b", "a", "c", "d"]);
        assert!(reorder.pointer_position(pointer, false, rows(40.)));
        assert_eq!(reorder.order(), ["b", "c", "a", "d"]);
        assert!(reorder.drop());
        assert_eq!(reorder.committed(), ["b", "c", "a", "d"]);
    }

    #[test]
    fn controlled_reorder_keeps_active_pickups_across_acknowledgment_and_timeout() {
        let steps = Rc::new(std::cell::Cell::new(0));
        let count = steps.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d"]),
            ReorderOptions {
                controlled: true,
                step: Some(Box::new(move |run| {
                    count.set(count.get() + 1);
                    run();
                })),
                ..Default::default()
            },
        );
        for (item, arrow) in [("a", "down"), ("c", "up")] {
            press(&mut reorder, item, "space", false, 1);
            press(&mut reorder, item, arrow, false, 1);
            press(&mut reorder, item, "space", false, 1);
            assert!(!reorder.moving(item));
        }
        press(&mut reorder, "d", "space", false, 1);
        let before = steps.get();
        reorder.replace_order(keys(&["b", "a", "c", "d"]));
        assert_eq!(steps.get(), before);
        assert!(reorder.moving("d"));
        assert_eq!(reorder.order(), ["b", "c", "a", "d"]);
        press(&mut reorder, "d", "up", false, 1);
        press(&mut reorder, "d", "space", false, 1);
        assert_eq!(reorder.order(), ["b", "c", "d", "a"]);
        press(&mut reorder, "a", "space", false, 1);
        assert!(reorder.expire_pending(reorder.pending_deadline().unwrap()));
        assert!(reorder.moving("a"));
        reorder.replace_order(keys(&["b", "a", "c"]));
        assert_eq!(reorder.order(), ["b", "a", "c"]);
    }

    #[gpui::test]
    fn imperative_reorder_commits_once_and_clamps_to_end(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let changes = reasons.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c"]),
            ReorderOptions {
                set: Some(Box::new(move |order, reason| {
                    changes.borrow_mut().push((order.to_vec(), reason));
                    true
                })),
                ..Default::default()
            },
        );
        assert!(!cx.update(|window, cx| reorder.r#move("a", 0, window, cx)));
        assert!(cx.update(|window, cx| reorder.r#move("c", 0, window, cx)));
        assert_eq!(reorder.committed(), ["c", "a", "b"]);
        assert!(!cx.update(|window, cx| reorder.r#move("c", 0, window, cx)));
        assert_eq!(
            reasons.borrow().as_slice(),
            &[(keys(&["c", "a", "b"]), ReorderReason::Imperative)]
        );
        assert!(cx.update(|window, cx| reorder.r#move("a", 5, window, cx)));
        assert_eq!(reorder.committed(), ["c", "b", "a"]);
    }

    #[test]
    fn grid_column_count_includes_only_items_on_first_row() {
        use gpui::px;

        assert_eq!(reorder_grid_columns(&[0., 0., 0., 40., 40.].map(px)), 3);
        assert_eq!(reorder_grid_columns(&[0., 40., 80.].map(px)), 1);
        assert_eq!(reorder_grid_columns(&[]), 1);
        assert_eq!(reorder_grid_columns(&[5., 5.9, 6., 6.9].map(px)), 2);
    }

    #[test]
    fn transfer_acknowledgment_renews_wait_and_keeps_committed_origins() {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let proposals = changes.clone();
        let mut transfer = create_transfer(
            vec![
                ("left".into(), keys(&["a"])),
                ("right".into(), keys(&["b", "c"])),
            ],
            TransferOptions {
                controlled: true,
                group: Some(Box::new(
                    |key| if key == "c" { keys(&["a"]) } else { vec![] },
                )),
                set: Some(Box::new(move |lists, change| {
                    proposals.borrow_mut().push((lists.clone(), change.clone()));
                    true
                })),
                ..Default::default()
            },
        );
        assert!(transfer.grab("a", ReorderInput::Keyboard));
        assert!(transfer.across(true));
        assert!(transfer.drop());
        assert!(transfer.grab("c", ReorderInput::Keyboard));
        assert!(transfer.across(false));
        assert!(transfer.drop());
        let proposals = changes.borrow();
        assert_eq!(proposals[1].1.from, "right");
        assert_eq!(
            proposals[1].1.moved,
            [
                TransferOrigin {
                    key: "a".into(),
                    from: "left".into()
                },
                TransferOrigin {
                    key: "c".into(),
                    from: "right".into()
                },
            ]
        );
        let before = transfer.pending_deadline().unwrap();
        transfer.replace_lists(proposals[0].0.clone());
        assert!(transfer.pending_deadline().unwrap() > before);
        assert!(!transfer.expire_pending(before));
        assert_eq!(transfer.lists(), &proposals[1].0);
    }

    #[test]
    fn group_gathers_in_list_order_announces_and_rebases() {
        let messages = Rc::new(RefCell::new(Vec::new()));
        let capture = messages.clone();
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d", "e"]),
            ReorderOptions {
                group: Some(Box::new(|_| keys(&["e", "c", "a", "missing"]))),
                disabled: Some(Box::new(|key| key == "e")),
                announce: Some(Box::new(move |message| {
                    capture.borrow_mut().push(reorder_message(&message))
                })),
                ..Default::default()
            },
        );
        assert!(reorder.grab("c", ReorderInput::Keyboard));
        assert_eq!(reorder.draft().unwrap().keys, ["a", "c"]);
        assert_eq!(reorder.order(), ["b", "a", "c", "d", "e"]);
        assert!(reorder.move_to(2));
        reorder.replace_order(keys(&["x", "a", "b", "c", "d", "e"]));
        assert_eq!(reorder.order(), ["x", "b", "a", "c", "d", "e"]);
        assert!(reorder.drop());
        assert_eq!(reorder.committed(), ["x", "b", "a", "c", "d", "e"]);
        assert_eq!(
            &*messages.borrow(),
            &[
                "Picked up 2 items, position 3 of 5.",
                "2 items, position 4 of 5.",
                "Dropped 2 items at position 4 of 6.",
            ]
        );
    }

    #[test]
    fn a_second_keyboard_drop_stays_visible_until_the_final_owner_reply() {
        let mut reorder = create_reorder(
            keys(&["a", "b", "c", "d"]),
            ReorderOptions {
                controlled: true,
                ..Default::default()
            },
        );
        for (item, direction) in [("a", "down"), ("c", "up")] {
            for key in ["space", direction, "space"] {
                press(&mut reorder, item, key, false, 1);
            }
        }
        let second = ["b", "c", "a", "d"];
        assert_eq!(reorder.order(), second);
        reorder.replace_order(keys(&["b", "a", "c", "d"]));
        assert_eq!(reorder.order(), second);
        let deadline = reorder.pending_deadline().unwrap();
        reorder.replace_order(keys(&second));
        assert_eq!(reorder.committed(), second);
        assert_eq!(reorder.order(), second);
        assert!(reorder.draft().is_none());
        assert!(reorder.pending_deadline().is_none());
        assert!(!reorder.expire_pending(deadline));
    }

    #[test]
    fn repeating_a_controlled_target_does_not_replay_an_old_drop() {
        let mut reorder = create_reorder(
            keys(&["a", "b", "c"]),
            ReorderOptions {
                controlled: true,
                ..Default::default()
            },
        );
        for target in [1, 2, 1] {
            assert!(reorder.grab("a", ReorderInput::Pointer));
            assert!(reorder.move_to(target));
            assert!(reorder.drop());
        }
        for reply in [["b", "a", "c"], ["b", "c", "a"], ["b", "a", "c"]] {
            reorder.replace_order(keys(&reply));
            assert_eq!(reorder.order(), ["b", "a", "c"]);
            assert!(reorder.draft().is_none());
        }
        assert!(reorder.pending_deadline().is_none());
    }

    #[test]
    fn controlled_drops_remain_visible_while_acknowledgments_arrive() {
        let mut reorder = create_reorder(
            keys(&["a", "b", "c"]),
            ReorderOptions {
                controlled: true,
                ..Default::default()
            },
        );
        assert!(reorder.grab("a", ReorderInput::Pointer));
        assert!(reorder.move_to(2));
        assert!(reorder.drop());
        assert!(reorder.draft().is_none());
        assert_eq!(reorder.order(), ["b", "c", "a"]);
        assert_eq!(reorder.committed(), ["a", "b", "c"]);
        assert!(reorder.grab("c", ReorderInput::Pointer));
        assert!(reorder.move_to(0));
        assert!(reorder.drop());
        reorder.replace_order(keys(&["b", "c", "a"]));
        assert_eq!(reorder.order(), ["c", "b", "a"]);
        let deadline = reorder.pending_deadline().unwrap();
        assert!(!reorder.expire_pending(deadline - Duration::from_millis(1)));
        assert!(reorder.expire_pending(deadline));
        assert_eq!(reorder.order(), ["b", "c", "a"]);
    }

    #[test]
    fn transfer_skips_ineligible_lists_and_reports_each_origin_on_veto() {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let capture = changes.clone();
        let mut transfer = create_transfer(
            vec![
                ("first".into(), keys(&["a"])),
                ("blocked".into(), keys(&["b"])),
                ("last".into(), keys(&["c"])),
            ],
            TransferOptions {
                group: Some(Box::new(|_| keys(&["c"]))),
                accepts: Some(Box::new(|_, list| list != "blocked")),
                set: Some(Box::new(move |_, details| {
                    capture.borrow_mut().push(details.clone());
                    false
                })),
                ..Default::default()
            },
        );
        assert!(transfer.grab("a", ReorderInput::Keyboard));
        assert!(transfer.across(true));
        assert_eq!(transfer.lists()[2].1, ["a", "c"]);
        assert!(!transfer.drop());
        assert!(transfer.draft().is_none());
        assert_eq!(transfer.lists()[0].1, ["a"]);
        let changes = changes.borrow();
        assert_eq!(changes[0].reason, ReorderReason::MoveKey);
        assert_eq!(changes[0].to, "last");
        assert_eq!(
            changes[0].moved,
            [
                TransferOrigin {
                    key: "a".into(),
                    from: "first".into()
                },
                TransferOrigin {
                    key: "c".into(),
                    from: "last".into()
                },
            ]
        );
    }

    #[test]
    fn transfer_ignores_unregistered_targets_and_uses_destination_row_midpoints() {
        use gpui::{point, px, size};

        let changes = Rc::new(RefCell::new(Vec::new()));
        let proposals = changes.clone();
        let mut transfer = create_transfer(
            vec![
                ("left".into(), keys(&["a"])),
                ("right".into(), keys(&["b", "c"])),
            ],
            TransferOptions {
                set: Some(Box::new(move |_, change| {
                    proposals.borrow_mut().push(change.clone());
                    true
                })),
                ..Default::default()
            },
        );
        let rect = |x, y, h| Bounds::new(point(px(x), px(y)), size(px(100.), px(h)));
        let lists = [
            ("stale", rect(120., 0., 100.)),
            ("left", rect(0., 0., 100.)),
            ("right", rect(120., 0., 100.)),
        ];
        let rows = |key: &str| match key {
            "b" => Some(rect(120., 0., 40.)),
            "c" => Some(rect(120., 40., 40.)),
            _ => None,
        };
        assert!(transfer.grab("a", ReorderInput::Pointer));
        assert!(transfer.pointer_position(point(px(140.), px(60.)), lists, rows));
        assert_eq!(transfer.lists()[1].1, ["b", "a", "c"]);
        assert!(changes.borrow().is_empty());
        assert!(transfer.drop());
        assert_eq!(transfer.committed()[1].1, ["b", "a", "c"]);
        let change = &changes.borrow()[0];
        assert_eq!(
            (
                change.reason,
                change.from.as_str(),
                change.to.as_str(),
                change.index
            ),
            (ReorderReason::Drag, "left", "right", 1)
        );
    }
}

use crate::kernel::{PartHandle, Subscription};
use gpui::MouseDownEvent;
use std::{cell::RefCell, rc::Rc};

impl Transfer {
    /// Register a list until the returned guard drops.
    #[doc(alias = "bindList")]
    pub fn bind_list(&self, list: impl Into<String>, part: Rc<PartHandle>) -> Subscription {
        self.containers.bind(list.into(), part)
    }
    /// Register a measured item for pointer pickup and placement.
    #[doc(alias = "bindItem")]
    pub fn bind_item(&self, key: impl Into<String>, part: Rc<PartHandle>) -> Subscription {
        self.items.bind_item(key.into(), part)
    }
    /// Begin following a press. Mount the returned listener for the gesture.
    pub fn pointerdown(
        owner: &Rc<RefCell<Self>>,
        event: &MouseDownEvent,
        key: &str,
    ) -> Option<super::DragBinding> {
        super::binding::begin_move(
            owner,
            |model| (&model.session, model.draft().map(|draft| draft.pointer)),
            |model| {
                let key = key.to_owned();
                let part = model.items.get(&key)?;
                super::binding::begin(
                    owner,
                    event,
                    &part,
                    true,
                    &model.options.create_auto_scroll,
                    |model| model.containers.scrollports(),
                    move |model| {
                        if !model.grab(&key, ReorderInput::Pointer) {
                            return None;
                        }
                        model.draft().map(|draft| draft.keys.len())
                    },
                    |model, p| {
                        let items = model.items.measured();
                        model.pointer_position(p, model.containers.measured(), |k| {
                            items
                                .iter()
                                .find(|(key, _)| key == k)
                                .map(|(_, bounds)| *bounds)
                        });
                    },
                    |model, cancel, _| {
                        if cancel {
                            model.cancel();
                        } else {
                            model.drop();
                        }
                    },
                )
            },
        )
    }
}
impl Reorder {
    /// Register a part of the configured reorder slot until its lease ends.
    pub fn bind(&self, slot: crate::kernel::SlotName, part: Rc<PartHandle>) -> Subscription {
        if !self.slot.is_empty() && self.slot != slot {
            return Subscription::new(|| {});
        }
        self.transfer.bind_item(part.key().to_string(), part)
    }
    /// Begin following a press on a registered handle.
    pub fn pointerdown(
        owner: &Rc<RefCell<Self>>,
        event: &MouseDownEvent,
        key: &str,
        rtl: bool,
    ) -> Option<super::DragBinding> {
        super::binding::begin_move(
            owner,
            |model| {
                (
                    &model.transfer.session,
                    model.draft().map(|draft| draft.pointer),
                )
            },
            |model| {
                let key = key.to_owned();
                let part = model.transfer.items.get(&key)?;
                super::binding::begin(
                    owner,
                    event,
                    &part,
                    model.preview,
                    &model.transfer.options.create_auto_scroll,
                    |model| model.transfer.items.scrollports(),
                    move |model| {
                        if !model.grab(&key, ReorderInput::Pointer) {
                            return None;
                        }
                        model.draft().map(|draft| draft.keys.len())
                    },
                    move |model, p| {
                        model.pointer_position(p, rtl, model.transfer.items.measured());
                    },
                    |model, cancel, _| {
                        if cancel {
                            model.cancel();
                        } else {
                            model.drop();
                        }
                    },
                )
            },
        )
    }
}
