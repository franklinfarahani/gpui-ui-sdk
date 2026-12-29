use std::collections::HashSet;
use std::hash::Hash;

type DraftWriter<K> = dyn Fn(Option<&TreeReorderDraft<K>>);
type Setter<K> = dyn Fn(&[TreeReorderRow<K>], &TreeReordered<K>) -> bool;
type Disabled<K> = dyn Fn(&K) -> bool;
type Label<K> = dyn Fn(&K) -> Option<String>;
type Message<K> = dyn Fn(&TreeReorderMessage<K>) -> String;

/// A row in depth-first order, with root depth zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeReorderRow<K> {
    /// Stable row identity.
    pub key: K,
    /// Distance from the root level.
    pub depth: usize,
}

/// The input contained duplicate keys or skipped a nesting level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidTreeRows;

impl std::fmt::Display for InvalidTreeRows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("tree rows must have unique keys and consecutive levels")
    }
}

impl std::error::Error for InvalidTreeRows {}

/// How a reorder was committed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeReorderReason {
    /// Pointer drop.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard drop.
    #[doc(alias = "move-key")]
    MoveKey,
    /// Direct move.
    #[doc(alias = "imperative")]
    Imperative,
}

/// The new position of a moved subtree.
#[derive(Clone, Debug)]
pub struct TreeReordered<K> {
    /// The last pointer sample or activating event, absent for imperative moves.
    pub event: Option<InputEvent>,
    /// Key of the subtree root.
    pub key: K,
    /// New parent key, if any.
    pub parent: Option<K>,
    /// Zero-based position among the new siblings.
    pub index: usize,
    /// Input that committed the change.
    pub reason: TreeReorderReason,
}

use super::{DragScroll, MoveKeyResult, MovePhase};
use crate::kernel::{InputEvent, PartHandle, Subscription};
use std::{cell::RefCell, rc::Rc};

/// A destination relative to its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePlace<K = String> {
    /// Root rows have no parent.
    pub parent: Option<K>,
    /// Zero-based sibling position.
    pub index: usize,
}

/// A provisional subtree move.
#[derive(Debug, Clone)]
pub struct TreeReorderDraft<K = String> {
    /// Root of the moving subtree.
    pub key: K,
    /// Current depth-first outline.
    pub rows: Vec<TreeReorderRow<K>>,
    /// Keys of the moving subtree in depth-first order.
    pub keys: Vec<K>,
    /// True during pointer pickup.
    pub pointer: bool,
    aim: usize,
    moved: bool,
}

/// Localizable announcement for a subtree movement.
#[derive(Debug, Clone)]
pub struct TreeReorderMessage<K = String> {
    /// Lifecycle phase.
    pub r#type: MovePhase,
    /// Moving row.
    pub key: K,
    /// Accessible name.
    pub label: String,
    /// Parent name when nested.
    pub parent: Option<String>,
    /// One-based nesting level.
    pub level: usize,
    /// One-based sibling index.
    pub position: usize,
    /// Sibling count including this row.
    pub total: usize,
}

/// Default English subtree announcement.
#[must_use]
#[doc(alias = "treeReorderMessage")]
pub fn tree_reorder_message<K>(message: &TreeReorderMessage<K>) -> String {
    let parent = message
        .parent
        .as_ref()
        .map_or_else(String::new, |name| format!(" in {name}"));
    let at = format!(
        "level {}{parent}, position {} of {}",
        message.level, message.position, message.total
    );
    let label = &message.label;
    match message.r#type {
        MovePhase::Grab => format!("Picked up {label}, {at}."),
        MovePhase::Move => format!("{label}, {at}."),
        MovePhase::Drop => format!("Dropped {label} at {at}."),
        MovePhase::Cancel => format!("Moved {label} back to {at}."),
    }
}

/// Typed store access and presentation for tree reordering.
pub struct TreeReorderOptions<K = String> {
    /// Reads authoritative rows.
    pub key: Option<Box<dyn Fn() -> Vec<TreeReorderRow<K>>>>,
    /// Receives the pickup and any pending drop. Pending rows have no
    /// moving keys until the owner replies or the drop expires.
    pub draft: Option<Box<DraftWriter<K>>>,
    /// Approves a new outline.
    pub set: Option<Box<Setter<K>>>,
    /// Pixels per nesting level. Defaults to 24.
    pub indent: Option<Box<dyn Fn() -> f32>>,
    /// Greatest depth of a descendant.
    #[doc(alias = "maxDepth")]
    pub max_depth: Option<Box<dyn Fn() -> usize>>,
    /// Rejects pickups for disabled rows.
    pub disabled: Option<Box<Disabled<K>>>,
    /// Supplies accessible names.
    pub label: Option<Box<Label<K>>>,
    /// Formats movement announcements.
    pub message: Option<Box<Message<K>>>,
    /// Float the grabbed row above the tree.
    pub preview: bool,
    /// Edge scrolling while floating a preview.
    #[doc(alias = "createAutoScroll")]
    pub create_auto_scroll: DragScroll,
}
impl<K> std::fmt::Debug for TreeReorderOptions<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TreeReorderOptions")
            .field("has_max_depth", &self.max_depth.is_some())
            .field("preview", &self.preview)
            .finish_non_exhaustive()
    }
}
impl<K> Default for TreeReorderOptions<K> {
    fn default() -> Self {
        Self {
            key: None,
            draft: None,
            set: None,
            indent: None,
            max_depth: None,
            disabled: None,
            label: None,
            message: None,
            preview: false,
            create_auto_scroll: Default::default(),
        }
    }
}

#[derive(Debug)]
struct PendingRows<K> {
    key: K,
    pointer: bool,
    authoritative: Vec<TreeReorderRow<K>>,
    earlier: Vec<Vec<TreeReorderRow<K>>>,
    deadline: web_time::Instant,
    timer: Option<gpui::Task<()>>,
}

struct TreeHost<K> {
    owner: std::rc::Weak<RefCell<TreeReorder<K>>>,
    window: gpui::AsyncWindowContext,
}

impl<K> std::fmt::Debug for TreeHost<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TreeHost")
    }
}

/// Reorders whole subtrees with a provisional draft and a validated commit.
#[derive(Debug)]
pub struct TreeReorder<K> {
    session: super::binding::DragSession,
    rows: Vec<TreeReorderRow<K>>,
    draft: Option<TreeReorderDraft<K>>,
    keyboard_pickup: bool,
    options: TreeReorderOptions<K>,
    items: super::Targets<K>,
    announcement: Option<String>,
    pending: Option<PendingRows<K>>,
    host: Option<TreeHost<K>>,
}

/// Creates a reorder model from a validated depth-first sequence.
///
/// # Errors
///
/// Returns [`InvalidTreeRows`] when a key repeats or a row is more than one
/// level deeper than the row before it.
#[doc(alias = "createTreeReorder")]
pub fn create_tree_reorder<K: Clone + Eq + Hash + ToString + 'static>(
    rows: Vec<TreeReorderRow<K>>,
    options: TreeReorderOptions<K>,
) -> Result<TreeReorder<K>, InvalidTreeRows> {
    let rows = options.key.as_ref().map_or(rows, |read| read());
    validate_rows(&rows)?;
    Ok(TreeReorder {
        session: Default::default(),
        rows,
        draft: None,
        keyboard_pickup: false,
        options,
        items: Default::default(),
        announcement: None,
        pending: None,
        host: None,
    })
}

fn validate_rows<K: Eq + Hash>(rows: &[TreeReorderRow<K>]) -> Result<(), InvalidTreeRows> {
    let mut keys = HashSet::new();
    let mut next_max = 0;
    for row in rows {
        if row.depth > next_max || !keys.insert(&row.key) {
            return Err(InvalidTreeRows);
        }
        next_max = row.depth + 1;
    }
    Ok(())
}

/// Index after the last descendant, or the length for an absent row.
#[must_use]
#[doc(alias = "subtreeEnd")]
pub fn subtree_end<K>(rows: &[TreeReorderRow<K>], at: usize) -> usize {
    let Some(row) = rows.get(at) else {
        return rows.len();
    };
    let depth = row.depth;
    at + 1
        + rows[at + 1..]
            .iter()
            .take_while(|row| row.depth > depth)
            .count()
}

fn placement<K>(rows: &[TreeReorderRow<K>], at: usize) -> (Option<usize>, usize) {
    let depth = rows[at].depth;
    let mut siblings = 0;
    for (index, row) in rows[..at].iter().enumerate().rev() {
        if row.depth < depth {
            return (Some(index), siblings);
        }
        siblings += usize::from(row.depth == depth);
    }
    (None, siblings)
}

fn depth_range(above: Option<usize>, below: Option<usize>, limit: usize) -> (usize, usize) {
    (
        below.unwrap_or(0),
        above.map_or(0, |depth| depth + 1).min(limit),
    )
}

impl<K: Clone + Eq + Hash + ToString + 'static> TreeReorder<K> {
    fn wait_for_owner(
        host: Option<&TreeHost<K>>,
        now: web_time::Instant,
    ) -> (web_time::Instant, Option<gpui::Task<()>>) {
        let wait = std::time::Duration::from_secs(1);
        let deadline = now + wait;
        // Replacing or acknowledging a proposal drops its timer. The timer
        // cannot keep the controller alive after the view releases it.
        let timer = host.map(|host| {
            let owner = host.owner.clone();
            let delay = host.window.background_executor().timer(wait);
            host.window.spawn(async move |cx| {
                delay.await;
                let Some(owner) = owner.upgrade() else { return };
                let mut tree = owner.borrow_mut();
                if tree
                    .pending
                    .as_ref()
                    .is_some_and(|p| p.deadline == deadline)
                {
                    tree.follow_at(deadline);
                    drop(tree);
                    let _ = cx.update(|window, _| window.refresh());
                }
            })
        });
        (deadline, timer)
    }

    fn follow(&mut self) {
        self.follow_at(web_time::Instant::now());
    }

    fn follow_at(&mut self, now: web_time::Instant) {
        if let Some(read) = &self.options.key {
            let rows = read();
            if let Some(pending) = &mut self.pending {
                if rows == self.rows {
                    self.pending = None;
                    if self.draft.is_none() {
                        self.publish();
                    }
                    return;
                }
                if pending.authoritative != rows
                    && let Some(index) = pending.earlier.iter().position(|value| value == &rows)
                {
                    pending.earlier.drain(..=index);
                    pending.authoritative = rows;
                    (pending.deadline, pending.timer) =
                        Self::wait_for_owner(self.host.as_ref(), now);
                    return;
                }
                if pending.authoritative == rows && now < pending.deadline {
                    return;
                }
            }
            if rows != self.rows && self.set_rows(rows).is_err() {
                if self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| now >= pending.deadline)
                    && let Some(pending) = self.pending.take()
                {
                    self.rebase(pending.authoritative);
                    if self.draft.is_none() {
                        self.publish();
                    }
                }
                self.cancel();
            }
        }
    }
    fn publish(&self) {
        let Some(write) = &self.options.draft else {
            return;
        };
        if let Some(held) = &self.draft {
            write(Some(held));
        } else if let Some(pending) = &self.pending {
            write(Some(&TreeReorderDraft {
                key: pending.key.clone(),
                rows: self.rows.clone(),
                keys: Vec::new(),
                pointer: pending.pointer,
                aim: 0,
                moved: false,
            }));
        } else {
            write(None);
        }
    }

    fn report(&mut self, phase: MovePhase, key: &K) {
        self.report_in(phase, key, None);
    }

    fn report_in(&mut self, phase: MovePhase, key: &K, proposed: Option<&[TreeReorderRow<K>]>) {
        self.publish();
        // A direct move may have rebased another row's pickup. Announce
        // the committed position even while the draft is still visible.
        let rows = proposed.unwrap_or_else(|| {
            if phase == MovePhase::Drop {
                self.rows.as_slice()
            } else {
                self.displayed()
            }
        });
        let Some(at) = Self::index(rows, key) else {
            return;
        };
        let depth = rows[at].depth;
        let (parent, index) = placement(rows, at);
        let following = rows[at..]
            .iter()
            .take_while(|r| r.depth >= depth)
            .filter(|r| r.depth == depth)
            .count();
        let name = |k: &K| {
            self.options
                .label
                .as_ref()
                .and_then(|read| read(k))
                .or_else(|| self.items.label(k))
                .unwrap_or_else(|| k.to_string())
        };
        let msg = TreeReorderMessage {
            r#type: phase,
            key: key.clone(),
            label: name(key),
            parent: parent.map(|p| name(&rows[p].key)),
            level: depth + 1,
            position: index + 1,
            total: index + following,
        };
        self.announcement = Some(
            self.options
                .message
                .as_ref()
                .map_or_else(|| tree_reorder_message(&msg), |format| format(&msg)),
        );
    }
    /// Latest localized native announcement.
    pub fn announcement(&self) -> Option<&str> {
        self.announcement.as_deref()
    }
    /// Register a visible tree row and cancel keyboard moves when focus leaves it.
    /// Keep the returned guard for the lifetime of the row.
    pub fn bind(
        owner: &Rc<RefCell<Self>>,
        key: K,
        part: Rc<PartHandle>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> Subscription {
        let registration = owner.borrow().items.bind_item(key.clone(), part.clone());
        let weak = Rc::downgrade(owner);
        owner.borrow_mut().host = Some(TreeHost {
            owner: weak.clone(),
            window: window.to_async(cx),
        });
        let blur = window.on_focus_out(part.focus(), cx, move |_, window, _| {
            if let Some(owner) = weak.upgrade() {
                let mut tree = owner.borrow_mut();
                if tree.keyboard_root() == Some(&key) {
                    tree.cancel();
                    window.refresh();
                }
            }
        });
        Subscription::new(move || drop((registration, blur)))
    }
    /// Commit the current draft through the configured setter.
    pub fn drop(&mut self, event: Option<InputEvent>) -> bool {
        self.finish_drop(TreeReorderReason::MoveKey, event)
    }

    fn finish_drop(&mut self, reason: TreeReorderReason, event: Option<InputEvent>) -> bool {
        self.follow();
        let Some(draft) = self.draft.take() else {
            return false;
        };
        let unchanged = self.rows == draft.rows;
        let changed = self.commit(draft.rows, draft.key.clone(), reason, event);
        if !changed {
            self.report(
                if unchanged {
                    MovePhase::Drop
                } else {
                    MovePhase::Cancel
                },
                &draft.key,
            );
        }
        changed
    }
    /// Move a subtree without a pickup, keeping focus within the bound row.
    pub fn r#move(
        &mut self,
        key: &K,
        before: Option<&K>,
        depth: usize,
        window: &gpui::Window,
        cx: &mut gpui::App,
    ) -> bool {
        let focus = self.items.move_focus(key, window, cx);
        self.follow();
        let Some(next) = Self::project(
            &self.rows,
            key,
            before,
            depth,
            self.options.max_depth.as_ref().map(|read| read()),
        ) else {
            return false;
        };
        if !self.commit(next, key.clone(), TreeReorderReason::Imperative, None) {
            return false;
        }
        if let Some(target) = focus {
            crate::focus::keep_focus(target, window, cx);
        }
        true
    }
    /// Handle a pickup key on a registered tree row.
    pub fn keydown(&mut self, event: &gpui::KeyDownEvent, key: &K, rtl: bool) -> MoveKeyResult {
        self.follow();
        let stroke = &event.keystroke;
        let modified =
            stroke.modifiers.alt || stroke.modifiers.control || stroke.modifiers.platform;
        let activate = matches!(stroke.key.as_str(), "space" | "enter");
        if self.draft.is_none() {
            return if activate && !modified && self.grab(key) {
                self.keyboard_pickup = true;
                MoveKeyResult::Handled
            } else {
                MoveKeyResult::Unhandled
            };
        }
        if self.draft.as_ref().is_some_and(|draft| draft.pointer) {
            return MoveKeyResult::Handled;
        }
        match stroke.key.as_str() {
            "tab" => {
                self.cancel();
                return MoveKeyResult::ContinueTab;
            }
            "escape" => {
                self.cancel();
            }
            "space" | "enter" => {
                self.drop(Some(InputEvent::Key(event.clone())));
            }
            _ if !modified => {
                let shown = self
                    .items
                    .measured()
                    .into_iter()
                    .map(|(key, _)| key)
                    .collect();
                self.keyboard_step(&stroke.key, &shown, rtl);
            }
            _ => {}
        }
        MoveKeyResult::Handled
    }
    /// Start tracking a press using current row bounds and the host direction.
    pub fn pointerdown(
        owner: &Rc<RefCell<Self>>,
        event: &gpui::MouseDownEvent,
        key: &K,
        rtl: bool,
    ) -> Option<super::DragBinding> {
        owner.borrow_mut().follow();
        super::binding::begin_move(
            owner,
            |tree| {
                (
                    &tree.session,
                    tree.draft.as_ref().map(|draft| draft.pointer),
                )
            },
            |tree| {
                let part = tree.items.get(key)?;
                let depth = tree.rows[Self::index(&tree.rows, key)?].depth;
                let start = event.position;
                let key = key.clone();
                let scroll_key = key.clone();
                super::binding::begin(
                    owner,
                    event,
                    &part,
                    tree.options.preview,
                    if tree.options.preview {
                        &tree.options.create_auto_scroll
                    } else {
                        &DragScroll::Disabled
                    },
                    move |tree| {
                        tree.items
                            .scrollports(tree.items.get(&scroll_key).as_deref())
                    },
                    move |tree| {
                        if !tree.start_grab(&key, true) {
                            return None;
                        }
                        tree.draft.as_ref().map(|draft| draft.keys.len())
                    },
                    move |tree, point, delta| {
                        tree.follow();
                        let measured = tree.items.measured();
                        let shown = measured.iter().map(|(key, _)| key.clone()).collect();
                        let before = tree
                            .displayed()
                            .iter()
                            .filter(|r| !tree.moving(&r.key))
                            .find(|r| {
                                measured.iter().any(|(k, b)| {
                                    *k == r.key && point.y + delta.offset.y <= b.center().y
                                })
                            })
                            .map(|r| r.key.clone());
                        let indent = tree.options.indent.as_ref().map_or(24., |f| f());
                        let x = f32::from(point.x - start.x) * if rtl { -1. } else { 1. };
                        let aim = (depth as f32 + (x / indent + 0.5).floor()).max(0.) as usize;
                        tree.place_visible(before.as_ref(), aim, &shown);
                    },
                    |tree, event, _| {
                        if let Some(event) = event {
                            tree.finish_drop(TreeReorderReason::Drag, Some(event));
                        } else {
                            tree.cancel();
                        }
                    },
                )
            },
        )
    }
    /// Returns the draft rows during a move and the committed rows otherwise.
    /// Reads the controlled owner before projecting the current subtree.
    pub fn rows(&mut self) -> &[TreeReorderRow<K>] {
        self.follow();
        self.displayed()
    }

    fn displayed(&self) -> &[TreeReorderRow<K>] {
        self.draft.as_ref().map_or(&self.rows, |draft| &draft.rows)
    }

    /// Returns the key of the grabbed subtree root.
    pub(crate) fn grabbed(&self) -> Option<&K> {
        self.draft.as_ref().map(|draft| &draft.key)
    }

    pub(crate) fn keyboard_root(&self) -> Option<&K> {
        self.grabbed().filter(|_| self.keyboard_pickup)
    }

    /// Reports whether a row belongs to the grabbed subtree.
    pub fn moving(&self, key: &K) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|draft| draft.keys.contains(key))
    }

    /// Reports whether a pointer drag is moving this row.
    pub fn dragging(&self, key: &K) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.pointer) && self.moving(key)
    }

    /// Starts a move for a known row, including all descendants.
    pub fn grab(&mut self, key: &K) -> bool {
        self.start_grab(key, false)
    }

    fn start_grab(&mut self, key: &K, pointer: bool) -> bool {
        self.follow();
        let Some(at) = Self::index(&self.rows, key) else {
            return false;
        };
        if self.draft.is_some() || self.options.disabled.as_ref().is_some_and(|f| f(key)) {
            return false;
        }
        self.draft = Some(TreeReorderDraft {
            key: key.clone(),
            rows: self.rows.clone(),
            keys: self.subtree_keys(at),
            pointer,
            aim: self.rows[at].depth,
            moved: false,
        });
        self.keyboard_pickup = false;
        self.report(MovePhase::Grab, key);
        true
    }

    fn subtree_keys(&self, at: usize) -> Vec<K> {
        self.rows[at..subtree_end(&self.rows, at)]
            .iter()
            .map(|row| row.key.clone())
            .collect()
    }

    /// Place the subtree between visible rows, excluding the grabbed block.
    pub fn place(&mut self, slot: usize, depth: usize) -> bool {
        self.follow();
        let shown: HashSet<_> = self
            .items
            .measured()
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        let before = self
            .displayed()
            .iter()
            .filter(|r| !self.moving(&r.key) && shown.contains(&r.key))
            .nth(slot)
            .map(|r| r.key.clone());
        self.place_visible(before.as_ref(), depth, &shown)
    }

    /// Places the grabbed subtree before a row, or at the end, at the nearest valid depth.
    fn place_before(&mut self, before: Option<&K>, depth: usize) -> bool {
        let Some(draft) = &mut self.draft else {
            return false;
        };
        let Some(next) = Self::project(
            &draft.rows,
            &draft.key,
            before,
            depth,
            self.options.max_depth.as_ref().map(|read| read()),
        ) else {
            return false;
        };
        draft.rows = next;
        draft.moved = true;
        let key = draft.key.clone();
        self.report(MovePhase::Move, &key);
        true
    }

    pub(crate) fn place_visible(
        &mut self,
        before: Option<&K>,
        depth: usize,
        shown: &HashSet<K>,
    ) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        let to = match before {
            Some(key) => match Self::index(&draft.rows, key) {
                Some(at) => at,
                None => return false,
            },
            None => draft.rows.len(),
        };
        let max = draft.rows[..to]
            .iter()
            .rev()
            .find(|row| shown.contains(&row.key) && !draft.keys.contains(&row.key))
            .map_or(0, |row| row.depth + 1);
        if draft.rows.get(to).is_some_and(|row| row.depth > max) {
            return false;
        }
        self.place_before(before, depth.min(max))
    }

    /// Replaces the committed rows and rebases a provisional move by sibling identity.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTreeRows`] when `rows` isn't a valid depth-first
    /// sequence, as [`create_tree_reorder`] checks.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: a draft always contains its grabbed row.
    fn set_rows(&mut self, rows: Vec<TreeReorderRow<K>>) -> Result<(), InvalidTreeRows> {
        validate_rows(&rows)?;
        let active = self.draft.is_some() || self.pending.is_some();
        self.pending = None;
        self.rebase(rows);
        if active {
            self.publish();
        }
        Ok(())
    }

    fn rebase(&mut self, rows: Vec<TreeReorderRow<K>>) {
        self.rows = rows;
        let Some(mut draft) = self.draft.take() else {
            return;
        };
        let Some(at) = Self::index(&self.rows, &draft.key) else {
            return;
        };
        let keys = self.subtree_keys(at);
        let projected = if draft.moved {
            let end = at + keys.len();
            let rest = [&self.rows[..at], &self.rows[end..]].concat();
            let (before, depth) = Self::anchor(&draft, &rest);
            Self::project(
                &self.rows,
                &draft.key,
                before,
                depth,
                self.options.max_depth.as_ref().map(|read| read()),
            )
        } else {
            None
        };
        draft.keys = keys;
        draft.rows = projected.unwrap_or_else(|| self.rows.clone());
        self.draft = Some(draft);
    }

    // Find the old position among the owner's rows outside the new subtree.
    fn anchor<'a>(
        draft: &TreeReorderDraft<K>,
        rest: &'a [TreeReorderRow<K>],
    ) -> (Option<&'a K>, usize) {
        let rows = &draft.rows;
        let at = Self::index(rows, &draft.key).expect("grabbed row exists");
        let depth = rows[at].depth;
        let parent = placement(rows, at).0.map(|i| &rows[i].key);
        let sibling = |row: &TreeReorderRow<K>| {
            if row.depth != depth {
                return None;
            }
            let i = Self::index(rest, &row.key)?;
            (placement(rest, i).0.map(|p| &rest[p].key) == parent).then_some(i)
        };
        let before = |i| rest.get(i).map(|row: &TreeReorderRow<K>| &row.key);
        // A surviving preceding sibling takes priority over any following one.
        if let Some(i) = rows[..at]
            .iter()
            .rev()
            .take_while(|r| r.depth >= depth)
            .find_map(sibling)
        {
            return (before(subtree_end(rest, i)), rest[i].depth);
        }
        if let Some(i) = rows[at + 1..]
            .iter()
            .take_while(|r| r.depth >= depth)
            .find_map(sibling)
        {
            return (before(i), rest[i].depth);
        }
        let Some(parent) = parent else {
            return (before(0), 0);
        };
        if let Some(i) = Self::index(rest, parent) {
            return (before(i + 1), rest[i].depth + 1);
        }
        // With no parent, keep the next surviving row outside both blocks.
        let next = rows[subtree_end(rows, at)..]
            .iter()
            .find_map(|row| Self::index(rest, &row.key));
        (next.and_then(before), depth)
    }

    /// Discards a pending move and restores the committed rows.
    pub fn cancel(&mut self) -> bool {
        let Some(draft) = self.draft.take() else {
            return false;
        };
        self.report(MovePhase::Cancel, &draft.key);
        true
    }

    fn commit(
        &mut self,
        rows: Vec<TreeReorderRow<K>>,
        key: K,
        reason: TreeReorderReason,
        event: Option<InputEvent>,
    ) -> bool {
        if self.rows == rows {
            return false;
        }
        let Some(at) = Self::index(&rows, &key) else {
            return false;
        };
        let (parent, index) = placement(&rows, at);
        let place = TreePlace {
            parent: parent.map(|i| rows[i].key.clone()),
            index,
        };
        let change = TreeReordered {
            event,
            key: key.clone(),
            parent: place.parent,
            index: place.index,
            reason,
        };
        if self
            .options
            .set
            .as_ref()
            .is_some_and(|set| !set(&rows, &change))
        {
            self.follow();
            return false;
        }
        let owner = self.options.key.as_ref().map(|read| read());
        let authoritative = self
            .pending
            .as_ref()
            .map_or(&self.rows, |pending| &pending.authoritative);
        if let Some(owner) = owner.filter(|owner| owner != &rows) {
            if owner != *authoritative && validate_rows(&owner).is_ok() {
                self.pending = None;
                self.rebase(owner);
                self.report_in(MovePhase::Drop, &key, Some(&rows));
                return true;
            }
            // Only a drop keeps its projection while the owner saves.
            if reason == TreeReorderReason::Imperative {
                self.report_in(MovePhase::Drop, &key, Some(&rows));
                return true;
            }
            let pointer = reason == TreeReorderReason::Drag;
            let (deadline, timer) =
                Self::wait_for_owner(self.host.as_ref(), web_time::Instant::now());
            if let Some(pending) = &mut self.pending {
                pending.timer = timer;
                pending.key = key.clone();
                pending.pointer = pointer;
                pending.earlier.push(self.rows.clone());
                pending.deadline = deadline;
            } else {
                self.pending = Some(PendingRows {
                    key: key.clone(),
                    pointer,
                    authoritative: self.rows.clone(),
                    earlier: Vec::new(),
                    deadline,
                    timer,
                });
            }
        } else {
            self.pending = None;
        }
        self.rebase(rows);
        self.report(MovePhase::Drop, &key);
        true
    }

    fn index(rows: &[TreeReorderRow<K>], key: &K) -> Option<usize> {
        rows.iter().position(|row| &row.key == key)
    }

    fn project(
        rows: &[TreeReorderRow<K>],
        key: &K,
        before: Option<&K>,
        depth: usize,
        max_depth: Option<usize>,
    ) -> Option<Vec<TreeReorderRow<K>>> {
        let from = Self::index(rows, key)?;
        let end = subtree_end(rows, from);
        let block = &rows[from..end];
        let original_depth = rows[from].depth;
        let mut rest = [&rows[..from], &rows[end..]].concat();
        let to = match before {
            Some(before) => Self::index(&rest, before)?,
            None => rest.len(),
        };
        let limit = if let Some(limit) = max_depth {
            let height = block.iter().map(|row| row.depth - original_depth).max()?;
            limit.checked_sub(height)?
        } else {
            usize::MAX
        };
        let (min, max) = depth_range(
            to.checked_sub(1).map(|above| rest[above].depth),
            rest.get(to).map(|row| row.depth),
            limit,
        );
        if min > max {
            return None;
        }
        let depth = depth.clamp(min, max);
        if from == to && depth == original_depth {
            return None;
        }
        rest.splice(
            to..to,
            block.iter().map(|row| TreeReorderRow {
                key: row.key.clone(),
                depth: row.depth - original_depth + depth,
            }),
        );
        Some(rest)
    }

    pub(crate) fn keyboard_step(&mut self, key: &str, shown: &HashSet<K>, rtl: bool) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        let grabbed = Self::index(&draft.rows, &draft.key).expect("grabbed row exists");
        let depth = draft.rows[grabbed].depth;
        let aim = draft.aim;
        let end = subtree_end(&draft.rows, grabbed);
        let others: Vec<_> = draft
            .rows
            .iter()
            .enumerate()
            .filter(|(i, row)| !(*i >= grabbed && *i < end) && shown.contains(&row.key))
            .map(|(_, row)| row.key.clone())
            .collect();
        let slot = draft.rows[..grabbed]
            .iter()
            .filter(|row| shown.contains(&row.key))
            .count();
        match key {
            "up" => (0..slot)
                .rev()
                .any(|to| self.place_visible(others.get(to), aim, shown)),
            "down" => {
                (slot + 1..=others.len()).any(|to| self.place_visible(others.get(to), aim, shown))
            }
            "home" => self.place_visible(others.first(), aim, shown),
            "end" => self.place_visible(None, aim, shown),
            "left" | "right" => {
                let inward = (key == "right") != rtl;
                let next = if inward {
                    depth + 1
                } else {
                    depth.saturating_sub(1)
                };
                if !self.place_visible(others.get(slot), next, shown) {
                    return false;
                }
                if let Some(draft) = &mut self.draft {
                    let at = Self::index(&draft.rows, &draft.key).expect("grabbed row exists");
                    draft.aim = draft.rows[at].depth;
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod tests {
    use super::*;

    fn key(name: &'static str, is_held: bool) -> gpui::KeyDownEvent {
        gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse(name).unwrap(),
            is_held,
            prefer_character_input: false,
        }
    }

    #[test]
    fn repeated_activation_can_pick_up_and_drop_a_subtree() {
        let (mut tree, changes) = recording_tree(rows());
        let space = key("space", true);
        assert_eq!(tree.keydown(&space, &'b', false), MoveKeyResult::Handled);
        assert!(tree.moving(&'b'));
        assert!(tree.place_before(None, 0));
        let projected = tree.rows().to_vec();
        assert_eq!(tree.keydown(&space, &'b', false), MoveKeyResult::Handled);
        assert!(!tree.moving(&'b'));
        assert_eq!(tree.rows(), projected);
        let changes = changes.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].reason, TreeReorderReason::MoveKey);
    }

    #[test]
    fn tree_pointer_draft_claims_keyboard_without_mutation() {
        let (mut tree, changes) = recording_tree(rows());
        assert!(tree.start_grab(&'b', true));
        assert!(tree.place_before(None, 0));
        let projected = tree.rows().to_vec();
        for row in ['b', 'e'] {
            for name in ["tab", "escape", "space", "up"] {
                assert_eq!(
                    tree.keydown(&key(name, false), &row, false),
                    MoveKeyResult::Handled
                );
                assert!(tree.dragging(&'b'));
                assert_eq!(tree.rows(), projected);
            }
        }
        assert!(changes.borrow().is_empty());
    }

    type RecordedChanges = Rc<RefCell<Vec<TreeReordered<char>>>>;

    fn recording_tree(rows: Vec<TreeReorderRow<char>>) -> (TreeReorder<char>, RecordedChanges) {
        let changes = RecordedChanges::default();
        let record = changes.clone();
        let tree = create_tree_reorder(
            rows,
            TreeReorderOptions {
                set: Some(Box::new(move |_, change| {
                    record.borrow_mut().push(change.clone());
                    true
                })),
                ..Default::default()
            },
        )
        .unwrap();
        (tree, changes)
    }

    fn rows() -> Vec<TreeReorderRow<char>> {
        [('a', 0), ('b', 1), ('c', 2), ('d', 0), ('e', 0)]
            .into_iter()
            .map(|(key, depth)| TreeReorderRow { key, depth })
            .collect()
    }

    fn outline(rows: &[(char, usize)]) -> Vec<TreeReorderRow<char>> {
        rows.iter()
            .map(|&(key, depth)| TreeReorderRow { key, depth })
            .collect()
    }

    fn notes() -> Vec<TreeReorderRow<char>> {
        outline(&[('i', 0), ('p', 0), ('s', 1), ('c', 2), ('a', 1), ('z', 0)])
    }

    #[test]
    fn tree_reads_acknowledged_rows_after_the_deadline_without_another_move() {
        for synchronous in [true, false] {
            let owner = Rc::new(RefCell::new(outline(&[('a', 0), ('b', 0)])));
            let read = owner.clone();
            let write = owner.clone();
            let mut tree = create_tree_reorder(
                vec![],
                TreeReorderOptions {
                    key: Some(Box::new(move || read.borrow().clone())),
                    set: Some(Box::new(move |next, _| {
                        if synchronous {
                            write.replace(next.to_vec());
                        }
                        true
                    })),
                    ..Default::default()
                },
            )
            .unwrap();
            let published = Rc::new(RefCell::new(None));
            let output = published.clone();
            tree.options.draft = Some(Box::new(move |draft| {
                output.replace(draft.cloned());
            }));
            assert!(tree.grab(&'a'));
            assert!(tree.place_before(None, 0));
            assert!(tree.drop(None));
            let accepted = outline(&[('b', 0), ('a', 0)]);
            if synchronous {
                assert!(tree.pending.is_none());
            } else {
                let state = published.borrow();
                let draft = state.as_ref().unwrap();
                assert!(draft.keys.is_empty());
                assert_eq!(draft.rows, accepted);
                owner.replace(accepted.clone());
                tree.pending.as_mut().unwrap().deadline = web_time::Instant::now();
            }
            assert_eq!(tree.rows(), accepted);
            assert!(published.borrow().is_none());
        }
    }

    #[gpui::test]
    fn an_imperative_tree_move_waits_for_controlled_rows(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        let initial = outline(&[('a', 0), ('b', 0)]);
        let (mut tree, owner) = controlled_tree(initial.clone(), |_, _| true);
        assert!(cx.update(|window, cx| tree.r#move(&'a', None, 0, window, cx)));
        assert_eq!(tree.rows(), initial);
        let accepted = outline(&[('b', 0), ('a', 0)]);
        owner.replace(accepted.clone());
        assert_eq!(tree.rows(), accepted);
    }

    #[gpui::test]
    fn native_tree_move_can_restore_a_replaced_action_or_its_row(cx: &mut gpui::TestAppContext) {
        use crate::{button::Button, parts::Provide};
        use gpui::{FocusHandle, MouseButton, Window, div, prelude::*, px};

        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Destination {
            Stable,
            Replaced,
            Ancestor,
            Removed,
            Disabled,
            Elsewhere,
            Veto,
        }

        struct View {
            tree: Rc<RefCell<TreeReorder<char>>>,
            row: Rc<PartHandle>,
            _lease: Subscription,
            action: Rc<RefCell<Option<FocusHandle>>>,
            other: FocusHandle,
            destination: Destination,
            clicked: bool,
        }

        impl View {
            fn move_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
                let accepted = self
                    .tree
                    .borrow_mut()
                    .r#move(&'g', Some(&'i'), 0, window, cx);
                assert_eq!(accepted, self.destination != Destination::Veto);
                self.clicked = true;
                match self.destination {
                    Destination::Ancestor => self.row.focus().focus(window, cx),
                    Destination::Elsewhere => self.other.focus(window, cx),
                    _ => {}
                }
                cx.notify();
            }
        }

        impl Render for View {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let destination = self.destination;
                let rows = self.tree.borrow_mut().rows().to_owned();
                div()
                    .child(div().track_focus(&self.other))
                    .children(rows.into_iter().map(|row| {
                        let el = div().id(row.key.to_string()).h(px(38.));
                        if row.key != 'g' {
                            return el.child(row.key.to_string());
                        }
                        let owner = cx.weak_entity();
                        let action = self.action.clone();
                        let replaced = self.clicked
                            && matches!(
                                destination,
                                Destination::Replaced
                                    | Destination::Ancestor
                                    | Destination::Elsewhere
                                    | Destination::Veto
                            );
                        let removed = self.clicked && destination == Destination::Removed;
                        let disabled = self.clicked && destination == Destination::Disabled;
                        let up = Button::new()
                            .id(if replaced { "new-up" } else { "up" })
                            .disabled(disabled)
                            .child("Up")
                            .on_click(move |_, window, cx| {
                                owner
                                    .update(cx, |view, cx| view.move_up(window, cx))
                                    .unwrap();
                            })
                            .render(move |props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                action
                                    .replace(props.focus.as_ref().map(|(focus, _)| focus.clone()));
                                let hit = div()
                                    .absolute()
                                    .size_full()
                                    .debug_selector(|| "move-tree-goals".into());
                                props.apply(div().relative().size(px(30.)).child(hit))
                            });
                        let actions = div()
                            .flex()
                            .child(
                                crate::checkbox::CheckboxGroup::new()
                                    .disabled(replaced)
                                    .child(
                                        crate::checkbox::Checkbox::new()
                                            .value("move")
                                            .aria_label("Include row")
                                            .child("Include"),
                                    ),
                            )
                            .when(!removed, |el| el.child(up));
                        el.track_focus(self.row.focus())
                            .child(self.row.clone().wrap(actions))
                    }))
            }
        }

        for destination in [
            Destination::Disabled,
            Destination::Stable,
            Destination::Replaced,
            Destination::Ancestor,
            Destination::Removed,
            Destination::Elsewhere,
            Destination::Veto,
        ] {
            let original = outline(&[('i', 0), ('w', 1), ('g', 1)]);
            let (view, cx) = cx.add_window_view(|window, cx| {
                let tree = Rc::new(RefCell::new(
                    create_tree_reorder(
                        original.clone(),
                        TreeReorderOptions::<char> {
                            set: Some(Box::new(move |_, _| destination != Destination::Veto)),
                            ..Default::default()
                        },
                    )
                    .unwrap(),
                ));
                let row = crate::kernel::Parts::default().ensure("row", &"g".into(), cx);
                let lease = TreeReorder::bind(&tree, 'g', row.clone(), window, cx);
                View {
                    tree,
                    row,
                    _lease: lease,
                    action: Default::default(),
                    other: cx.focus_handle(),
                    destination,
                    clicked: false,
                }
            });
            cx.update(|window, _| window.activate_window());
            crate::testing::settle(cx);
            let old = cx.update(|window, cx| {
                let handle = view.read(cx).action.borrow().clone().unwrap();
                handle.focus(window, cx);
                handle
            });
            let position = cx.debug_bounds("move-tree-goals").unwrap().center();
            cx.simulate_mouse_down(position, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(position, MouseButton::Left, Default::default());
            crate::testing::settle(cx);
            assert_eq!(
                cx.debug_bounds("move-tree-goals").is_some(),
                destination != Destination::Removed
            );
            cx.update(|window, cx| {
                let view = view.read(cx);
                assert!(view.clicked, "{destination:?}");
                if destination == Destination::Veto {
                    assert_eq!(view.tree.borrow_mut().rows(), original);
                    assert!(!view.action.borrow().as_ref().unwrap().is_focused(window));
                    return;
                }
                assert_eq!(
                    view.tree.borrow_mut().rows(),
                    outline(&[('g', 0), ('i', 0), ('w', 1)])
                );
                assert_eq!(
                    old.is_rendered(window),
                    destination == Destination::Stable,
                    "{destination:?}"
                );
                let current = view.action.borrow();
                let expected = match destination {
                    Destination::Disabled | Destination::Removed => view.row.focus(),
                    Destination::Elsewhere => &view.other,
                    _ => current.as_ref().unwrap(),
                };
                assert!(expected.is_focused(window), "{destination:?}");
            });
        }
    }

    #[gpui::test]
    fn tree_blur_cancels_keyboard_pickup_but_not_a_pointer_drag(cx: &mut gpui::TestAppContext) {
        use gpui::{div, prelude::*};
        struct View(gpui::FocusHandle, gpui::FocusHandle);
        impl Render for View {
            fn render(
                &mut self,
                _: &mut gpui::Window,
                _: &mut gpui::Context<Self>,
            ) -> impl IntoElement {
                div()
                    .child(div().id("row").track_focus(&self.0).child("Row"))
                    .child(div().id("outside").track_focus(&self.1).child("Outside"))
            }
        }
        let tree = Rc::new(RefCell::new(
            create_tree_reorder(rows(), TreeReorderOptions::default()).unwrap(),
        ));
        let part = cx.update(|cx| crate::kernel::Parts::default().ensure("row", &"a".into(), cx));
        let (view, cx) = cx.add_window_view(|_, cx| View(part.focus().clone(), cx.focus_handle()));
        let _guard =
            cx.update(|window, cx| TreeReorder::bind(&tree, 'a', part.clone(), window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        for programmatic in [None, Some(false), Some(true)] {
            cx.update(|window, cx| {
                assert!(window.is_window_active());
                part.focus().focus(window, cx);
                window.draw(cx).clear(cx);
                assert!(part.focus().is_focused(window));
            });
            if let Some(pointer) = programmatic {
                assert!(tree.borrow_mut().start_grab(&'a', pointer));
            } else {
                let event = key("space", false);
                assert_eq!(
                    tree.borrow_mut().keydown(&event, &'a', false),
                    MoveKeyResult::Handled
                );
            }
            assert!(tree.borrow_mut().place_before(None, 0));
            cx.update(|window, cx| {
                view.read(cx).1.clone().focus(window, cx);
                window.draw(cx).clear(cx);
                assert!(view.read(cx).1.is_focused(window));
            });
            assert_eq!(tree.borrow().moving(&'a'), programmatic.is_some());
            if programmatic.is_some() {
                assert!(tree.borrow_mut().cancel());
            } else {
                assert_eq!(tree.borrow_mut().rows(), rows());
            }
        }
    }

    #[test]
    fn tree_owner_acknowledgements_preserve_a_second_pickup_and_veto() {
        let owner = Rc::new(RefCell::new(outline(&[('a', 0), ('b', 1), ('c', 1)])));
        let read = owner.clone();
        let mut tree = create_tree_reorder(
            vec![],
            TreeReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                label: Some(Box::new(|k: &char| {
                    Some(k.to_ascii_uppercase().to_string())
                })),
                disabled: Some(Box::new(|k| *k == 'a')),
                set: Some(Box::new(|_, change| change.parent.is_some())),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!tree.grab(&'a'));
        assert!(tree.grab(&'b'));
        assert!(tree.place_before(None, 1));
        assert!(tree.drop(None));
        assert_eq!(
            tree.announcement(),
            Some("Dropped B at level 2 in A, position 2 of 2.")
        );
        assert!(tree.grab(&'c'));
        assert_eq!(tree.rows()[1].key, 'c');
        *owner.borrow_mut() = tree.rows().to_vec();
        assert!(tree.place_before(None, 0));
        assert!(!tree.drop(None));
        assert_eq!(tree.rows(), *owner.borrow());
        assert_eq!(
            tree.announcement(),
            Some("Moved C back to level 2 in A, position 1 of 2.")
        );
    }

    #[test]
    fn outline_reports_subtree_ends_and_sibling_positions() {
        let rows = notes();
        assert_eq!(subtree_end(&rows, 1), 5);
        assert_eq!(subtree_end(&rows, 0), 1);
        assert_eq!(placement(&rows, 4), (Some(1), 1));
        assert_eq!(placement(&rows, 5), (None, 2));
    }

    #[test]
    fn slot_depth_range_preserves_the_parent_of_the_next_row() {
        assert_eq!(depth_range(Some(1), Some(0), usize::MAX), (0, 2));
        assert_eq!(depth_range(Some(1), Some(2), usize::MAX), (2, 2));
        assert_eq!(depth_range(None, Some(0), usize::MAX), (0, 0));
        assert_eq!(depth_range(Some(3), None, 1), (0, 1));
    }

    #[test]
    fn horizontal_reorder_stops_at_slot_depth_bounds() {
        let original = notes();
        let shown = original.iter().map(|row| row.key).collect();
        let mut tree =
            create_tree_reorder(original.clone(), TreeReorderOptions::default()).unwrap();
        assert!(tree.grab(&'a'));
        assert!(tree.keyboard_step("left", &shown, false));
        assert_eq!(tree.rows()[4].depth, 0);
        assert!(!tree.keyboard_step("left", &shown, false));
        for depth in 1..=3 {
            assert!(tree.keyboard_step("right", &shown, false));
            assert_eq!(tree.rows()[4].depth, depth);
        }
        assert!(!tree.keyboard_step("right", &shown, false));
        assert!(tree.cancel());
        assert_eq!(tree.rows(), original);
    }

    #[test]
    fn vertical_reorder_preserves_aim_and_does_not_adopt_following_children() {
        let original = notes();
        let shown = original.iter().map(|row| row.key).collect();
        let mut tree = create_tree_reorder(original, TreeReorderOptions::default()).unwrap();
        assert!(tree.grab(&'i'));
        assert!(tree.keyboard_step("down", &shown, false));
        assert_eq!(tree.rows()[1], TreeReorderRow { key: 'i', depth: 1 });
        assert!(tree.keyboard_step("down", &shown, false));
        assert_eq!(tree.rows()[2], TreeReorderRow { key: 'i', depth: 2 });
        assert!(!tree.keyboard_step("left", &shown, false));
        for _ in 0..3 {
            assert!(tree.keyboard_step("down", &shown, false));
        }
        assert_eq!(
            tree.rows(),
            outline(&[('p', 0), ('s', 1), ('c', 2), ('a', 1), ('z', 0), ('i', 0)])
        );
    }

    #[test]
    fn collapsed_slots_follow_the_hidden_subtree_and_cap_depth_at_visible_parent() {
        let mut tree = create_tree_reorder(notes(), TreeReorderOptions::default()).unwrap();
        let shown = HashSet::from(['i', 'p', 'z']);
        assert!(tree.grab(&'i'));
        assert!(tree.keyboard_step("down", &shown, false));
        assert!(tree.keyboard_step("right", &shown, false));
        assert!(!tree.keyboard_step("right", &shown, false));
        assert_eq!(
            tree.rows(),
            outline(&[('p', 0), ('s', 1), ('c', 2), ('a', 1), ('i', 1), ('z', 0)])
        );
    }

    #[gpui::test]
    fn reorder_caps_depth_and_skips_slots_that_cannot_fit_a_subtree(cx: &mut gpui::TestAppContext) {
        let depth = Rc::new(std::cell::Cell::new(1));
        let limit = depth.clone();
        let mut tree = create_tree_reorder(
            notes(),
            TreeReorderOptions {
                max_depth: Some(Box::new(move || limit.get())),
                ..Default::default()
            },
        )
        .unwrap();
        let shown = notes().into_iter().map(|row| row.key).collect();
        assert!(tree.grab(&'z'));
        assert!(tree.keyboard_step("right", &shown, false));
        assert!(!tree.keyboard_step("right", &shown, false));
        assert_eq!(tree.rows()[5].depth, 1);
        depth.set(2);
        assert!(tree.keyboard_step("right", &shown, false));
        assert_eq!(tree.rows()[5].depth, 2);

        let original = outline(&[
            ('p', 0),
            ('b', 1),
            ('n', 2),
            ('s', 1),
            ('x', 0),
            ('h', 1),
            ('r', 2),
        ]);
        let shown = original.iter().map(|row| row.key).collect();
        let mut tree = create_tree_reorder(
            original,
            TreeReorderOptions {
                max_depth: Some(Box::new(|| 2)),
                set: Some(Box::new(|_, _| panic!("invalid move"))),
                ..Default::default()
            },
        )
        .unwrap();
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, cx| assert!(!tree.r#move(&'x', Some(&'s'), 0, window, cx)));
        assert!(tree.grab(&'x'));
        assert!(tree.keyboard_step("up", &shown, false));
        assert_eq!(
            tree.rows(),
            outline(&[
                ('x', 0),
                ('h', 1),
                ('r', 2),
                ('p', 0),
                ('b', 1),
                ('n', 2),
                ('s', 1)
            ])
        );
    }

    #[gpui::test]
    fn imperative_tree_move_rebases_a_pickup_and_announces_the_committed_position(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut tree, changes) =
            recording_tree(outline(&[('a', 0), ('b', 0), ('c', 0), ('d', 0)]));
        assert!(tree.grab(&'b'));
        assert!(tree.place_before(Some(&'a'), 0));
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, cx| assert!(tree.r#move(&'c', Some(&'b'), 0, window, cx)));
        assert_eq!(
            tree.announcement(),
            Some("Dropped c at level 1, position 2 of 4.")
        );
        assert!(tree.moving(&'b'));
        assert_eq!(
            tree.rows(),
            outline(&[('b', 0), ('a', 0), ('c', 0), ('d', 0)])
        );
        assert!(tree.cancel());
        assert_eq!(
            tree.rows(),
            outline(&[('a', 0), ('c', 0), ('b', 0), ('d', 0)])
        );
        assert_eq!(changes.borrow().len(), 1);
        assert_eq!(changes.borrow()[0].reason, TreeReorderReason::Imperative);
    }

    #[gpui::test]
    fn imperative_move_commits_with_its_new_parent_and_sibling_index(
        cx: &mut gpui::TestAppContext,
    ) {
        let (mut tree, changes) = recording_tree(notes());
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, cx| {
            assert!(tree.r#move(&'z', Some(&'s'), 1, window, cx));
            assert!(!tree.r#move(&'p', Some(&'c'), 0, window, cx));
        });
        assert!(matches!(
            changes.borrow().as_slice(),
            [TreeReordered {
                event: None,
                key: 'z',
                parent: Some('p'),
                index: 0,
                reason: TreeReorderReason::Imperative,
            }]
        ));
    }

    type OwnerRows = Rc<RefCell<Vec<TreeReorderRow<char>>>>;

    fn controlled_tree(
        initial: Vec<TreeReorderRow<char>>,
        set: impl Fn(&[TreeReorderRow<char>], &TreeReordered<char>) -> bool + 'static,
    ) -> (TreeReorder<char>, OwnerRows) {
        let owner = Rc::new(RefCell::new(initial));
        let read = owner.clone();
        let tree = create_tree_reorder(
            vec![],
            TreeReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                set: Some(Box::new(set)),
                ..Default::default()
            },
        )
        .unwrap();
        (tree, owner)
    }

    #[test]
    fn reading_rows_tracks_idle_changes_and_removed_pickups_without_input() {
        let (mut tree, owner) = controlled_tree(rows(), |_, _| panic!("no drop"));
        let changed = outline(&[('b', 0), ('d', 0)]);
        owner.replace(changed.clone());
        assert_eq!(tree.rows(), changed);
        assert!(tree.grab(&'b'));
        let nested = outline(&[('b', 0), ('z', 1), ('d', 0)]);
        owner.replace(nested.clone());
        assert_eq!(tree.rows(), nested);
        assert!(tree.moving(&'z'));
        owner.replace(outline(&[('d', 0)]));
        assert_eq!(tree.rows(), outline(&[('d', 0)]));
        assert!(tree.grabbed().is_none());
    }

    #[gpui::test]
    fn mounted_tree_expires_only_the_latest_unacknowledged_drop(cx: &mut gpui::TestAppContext) {
        use std::time::Duration;
        let initial = outline(&[('a', 0), ('b', 0), ('c', 0)]);
        let (tree, owner) = controlled_tree(initial.clone(), |_, _| true);
        let tree = Rc::new(RefCell::new(tree));
        let part = cx.update(|cx| crate::kernel::Parts::default().ensure("row", &"a".into(), cx));
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        let _guard = cx.update(|window, cx| TreeReorder::bind(&tree, 'a', part, window, cx));
        let propose = |before| {
            let mut tree = tree.borrow_mut();
            assert_eq!(
                tree.keydown(&key("space", false), &'a', false),
                MoveKeyResult::Handled
            );
            assert!(tree.place_before(before, 0));
            tree.keydown(&key("enter", false), &'a', false);
            assert!(tree.pending.is_some());
        };
        propose(None);
        cx.executor().advance_clock(Duration::from_millis(600));
        propose(Some(&'c'));
        cx.executor().advance_clock(Duration::from_millis(600));
        assert!(tree.borrow().pending.is_some());
        cx.executor().advance_clock(Duration::from_millis(450));
        assert!(tree.borrow().pending.is_none());
        assert_eq!(tree.borrow().rows, initial);

        propose(None);
        let first = tree.borrow().rows.clone();
        propose(Some(&'c'));
        owner.replace(first.clone());
        // The first answer arrives during the second wait. It becomes the
        // rollback value and gives the later proposal its own full wait.
        cx.executor().advance_clock(Duration::from_secs(1));
        assert!(tree.borrow().pending.is_some());
        assert_ne!(tree.borrow().rows, first);
        cx.executor().advance_clock(Duration::from_secs(1));
        assert!(tree.borrow().pending.is_none());
        assert_eq!(tree.borrow().rows, first);
        propose(Some(&'b'));
        owner.replace(tree.borrow().rows.clone());
        cx.executor().advance_clock(Duration::from_secs(1));
        assert!(tree.borrow().pending.is_none());
        assert_eq!(tree.borrow().rows, *owner.borrow());
        propose(None);
        let weak = Rc::downgrade(&tree);
        drop(tree);
        assert!(weak.upgrade().is_none());
        cx.executor().advance_clock(Duration::from_secs(1));
    }

    #[test]
    fn controlled_reads_settle_a_pending_drop_on_the_first_owner_reply() {
        let (mut tree, owner) = controlled_tree(outline(&[('a', 0), ('b', 0)]), |_, _| true);
        assert!(tree.grab(&'a'));
        assert!(tree.place_before(None, 0));
        assert!(tree.drop(None));
        let proposed = outline(&[('b', 0), ('a', 0)]);
        assert_eq!(tree.rows(), proposed);
        owner.replace(proposed.clone());
        assert_eq!(tree.rows(), proposed);
        assert!(tree.pending.is_none());
        let changed = outline(&[('d', 0), ('a', 0)]);
        owner.replace(changed.clone());
        assert_eq!(tree.rows(), changed);
    }

    #[test]
    fn tree_veto_keeps_an_independent_synchronous_owner_write() {
        let (mut tree, owner) = controlled_tree(outline(&[('a', 0), ('b', 0)]), |_, _| true);
        tree.options.set = Some(Box::new(move |rows, _| {
            owner.replace(rows.to_vec());
            false
        }));
        assert!(tree.grab(&'a'));
        assert!(tree.place_before(None, 0));
        assert!(!tree.drop(None));
        assert_eq!(tree.displayed(), outline(&[('b', 0), ('a', 0)]));
        assert!(tree.pending.is_none());
    }

    #[test]
    fn tree_drop_exposes_synchronous_owner_rows_without_another_read() {
        let initial = outline(&[('a', 0), ('b', 0)]);
        let resolved = outline(&[('b', 0), ('c', 0), ('a', 0)]);
        let owner = Rc::new(RefCell::new(initial));
        let read = owner.clone();
        let write = owner.clone();
        let next_owner = resolved.clone();
        let mut tree = create_tree_reorder(
            vec![],
            TreeReorderOptions {
                key: Some(Box::new(move || read.borrow().clone())),
                set: Some(Box::new(move |next, _| {
                    assert_eq!(next, outline(&[('b', 0), ('a', 0)]));
                    write.replace(next_owner.clone());
                    true
                })),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(tree.grab(&'a'));
        assert!(tree.place_before(None, 0));
        assert!(tree.drop(None));
        assert!(tree.pending.is_none());
        assert_eq!(tree.displayed(), resolved);
        assert_eq!(
            tree.announcement(),
            Some("Dropped a at level 1, position 2 of 2.")
        );
    }

    #[test]
    fn invalid_owner_rows_cannot_extend_a_pending_drop_past_expiry() {
        let initial = outline(&[('a', 0), ('b', 0)]);
        let (mut tree, owner) = controlled_tree(initial.clone(), |_, _| true);
        assert!(tree.grab(&'a'));
        assert!(tree.place_before(None, 0));
        assert!(tree.drop(None));
        owner.replace(outline(&[('z', 1)]));
        tree.pending.as_mut().unwrap().deadline = web_time::Instant::now();
        assert_eq!(tree.rows(), initial);
        assert!(tree.pending.is_none());
        assert_eq!(tree.rows(), initial);
    }

    #[test]
    fn only_new_pickups_of_present_rows_consult_disabled() {
        let (mut tree, owner) = controlled_tree(rows(), |_, _| true);
        let calls = Rc::new(RefCell::new(Vec::new()));
        let seen = calls.clone();
        tree.options.disabled = Some(Box::new(move |key| {
            seen.borrow_mut().push(*key);
            *key == 'e' || seen.borrow().len() > 2
        }));
        assert!(!tree.grab(&'x'));
        assert!(calls.borrow().is_empty());
        assert!(!tree.grab(&'e'));
        assert!(tree.grab(&'b'));
        *owner.borrow_mut() = outline(&[('a', 0), ('b', 1), ('z', 2), ('d', 0)]);
        assert_eq!(tree.rows(), *owner.borrow());
        assert_eq!(tree.grabbed(), Some(&'b'));
        assert!(tree.moving(&'z'));
        assert!(!tree.moving(&'c'));
        assert_eq!(*calls.borrow(), ['e', 'b']);
    }

    #[test]
    fn vanished_parent_falls_back_to_next_survivor_outside_both_subtrees() {
        let (mut tree, owner) = controlled_tree(
            outline(&[('a', 0), ('b', 1), ('c', 2), ('d', 0), ('e', 0)]),
            |_, _| true,
        );
        assert!(tree.grab(&'b'));
        assert!(tree.place_before(Some(&'e'), 1));
        *owner.borrow_mut() = outline(&[('b', 0), ('z', 1), ('a', 0), ('c', 0), ('e', 0)]);
        assert!(tree.drop(None));
        assert_eq!(
            tree.rows(),
            outline(&[('a', 0), ('c', 0), ('b', 1), ('z', 2), ('e', 0)])
        );
    }

    #[test]
    fn explicit_return_to_the_start_still_anchors_after_a_preceding_sibling() {
        let (mut tree, owner) = controlled_tree(
            outline(&[('a', 0), ('b', 0), ('c', 0), ('d', 0)]),
            |_, _| true,
        );
        assert!(tree.grab(&'c'));
        assert!(tree.place_before(None, 0));
        assert!(tree.place_before(Some(&'d'), 0));
        *owner.borrow_mut() = outline(&[('c', 0), ('d', 0), ('a', 0), ('z', 1)]);
        assert!(tree.drop(None));
        assert_eq!(
            tree.rows(),
            outline(&[('d', 0), ('a', 0), ('z', 1), ('c', 0)])
        );
    }

    #[test]
    fn rebase_keeps_the_vertical_aim_when_the_owner_changes_depth() {
        let (mut tree, owner) =
            controlled_tree(outline(&[('a', 0), ('b', 1), ('d', 0)]), |_, _| true);
        assert!(tree.grab(&'b'));
        *owner.borrow_mut() = outline(&[('a', 0), ('b', 0), ('d', 0)]);
        assert_eq!(tree.rows(), *owner.borrow());
        assert!(tree.keyboard_step("end", &HashSet::from(['a', 'b', 'd']), false));
        assert_eq!(tree.rows(), outline(&[('a', 0), ('d', 0), ('b', 1)]));
    }

    #[test]
    fn moved_row_rebases_before_its_neighbors_among_owner_rows() {
        let wanted = outline(&[('a', 0), ('i', 0), ('p', 0), ('s', 1), ('z', 0), ('t', 0)]);
        let expected = wanted.clone();
        let (mut tree, owner) = controlled_tree(notes(), move |rows, _| rows == expected);
        assert!(tree.grab(&'a'));
        assert!(tree.place_before(Some(&'i'), 0));
        *owner.borrow_mut() =
            outline(&[('i', 0), ('p', 0), ('s', 1), ('a', 1), ('z', 0), ('t', 0)]);
        assert!(tree.drop(None));
        assert_eq!(tree.rows(), wanted);
    }

    #[test]
    fn tree_reorder_rebases_under_a_moved_owner_parent() {
        let changes = RecordedChanges::default();
        let record = changes.clone();
        let (mut tree, owner) = controlled_tree(
            outline(&[('i', 0), ('w', 1), ('p', 0), ('b', 1), ('s', 1), ('n', 0)]),
            move |_, change| {
                record.borrow_mut().push(change.clone());
                true
            },
        );
        assert!(tree.grab(&'b'));
        assert!(tree.place_before(Some(&'n'), 1));
        *owner.borrow_mut() =
            outline(&[('p', 0), ('b', 1), ('s', 1), ('i', 0), ('w', 1), ('n', 0)]);
        assert!(tree.drop(None));
        assert_eq!(
            tree.rows(),
            outline(&[('p', 0), ('s', 1), ('b', 1), ('i', 0), ('w', 1), ('n', 0)])
        );
        let changes = changes.borrow();
        assert_eq!(changes.len(), 1);
        let change = &changes[0];
        assert_eq!(
            (change.key, change.parent, change.index),
            ('b', Some('p'), 1)
        );
    }

    #[test]
    fn tree_reorder_rebases_when_the_previous_sibling_is_removed() {
        let (mut tree, owner) = controlled_tree(
            outline(&[('a', 0), ('b', 0), ('c', 0), ('d', 0)]),
            |_, _| true,
        );
        assert!(tree.grab(&'d'));
        assert!(tree.place_before(Some(&'c'), 0));
        *owner.borrow_mut() = outline(&[('a', 0), ('c', 0), ('d', 0)]);
        assert!(tree.drop(None));
        assert_eq!(tree.rows(), outline(&[('a', 0), ('d', 0), ('c', 0)]));
    }

    #[test]
    fn tree_reorder_owner_removal_ends_the_move() {
        let (mut tree, owner) =
            controlled_tree(rows(), |_, _| panic!("deleted row cannot be dropped"));
        assert!(tree.grab(&'b'));
        assert!(tree.place_before(Some(&'a'), 0));
        let next = outline(&[('a', 0), ('d', 0), ('e', 0)]);
        *owner.borrow_mut() = next.clone();
        assert!(!tree.drop(None));
        assert!(tree.grabbed().is_none());
        assert_eq!(tree.rows(), next);
    }

    #[test]
    fn tree_reorder_unmoved_draft_keeps_owner_rows() {
        let (mut tree, owner) =
            controlled_tree(rows(), |_, _| panic!("unmoved row cannot emit a change"));
        assert!(tree.grab(&'b'));
        let next = outline(&[('a', 0), ('b', 1), ('c', 2), ('e', 0)]);
        *owner.borrow_mut() = next.clone();
        assert!(!tree.drop(None));
        assert_eq!(tree.rows(), next);
    }

    #[gpui::test]
    fn moving_a_subtree_preserves_descendants_and_validates_commit(cx: &mut gpui::TestAppContext) {
        let mut reorder = create_tree_reorder(
            rows(),
            TreeReorderOptions {
                max_depth: Some(Box::new(|| 2)),
                set: Some(Box::new(|_, change| {
                    assert_eq!(change.parent, Some('e'));
                    assert_eq!(change.index, 0);
                    change.reason == TreeReorderReason::Imperative
                })),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(reorder.grab(&'b'));
        assert!(reorder.moving(&'c'));
        assert!(!reorder.place_before(Some(&'c'), 0));
        assert!(reorder.place_before(None, 8));
        assert_eq!(reorder.rows()[3].depth, 1);
        assert!(!reorder.drop(None));
        assert_eq!(reorder.rows(), rows());
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, cx| assert!(reorder.r#move(&'b', None, 8, window, cx)));
        assert_eq!(reorder.rows()[4], TreeReorderRow { key: 'c', depth: 2 });
    }

    #[test]
    fn rejects_duplicates_and_invalid_depth_jumps() {
        let mut input = rows();
        input[1].depth = 2;
        assert!(create_tree_reorder(input, TreeReorderOptions::default()).is_err());
        let mut input = rows();
        input[1].key = 'a';
        assert!(create_tree_reorder(input, TreeReorderOptions::default()).is_err());
    }
}
