use std::collections::HashSet;
use std::hash::Hash;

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
    Drag,
    /// Keyboard drop.
    MoveKey,
    /// Direct move.
    Imperative,
}

/// The new position of a moved subtree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeReordered<K> {
    /// Key of the subtree root.
    pub key: K,
    /// New parent key, if any.
    pub parent: Option<K>,
    /// Zero-based position among the new siblings.
    pub index: usize,
    /// Input that committed the change.
    pub reason: TreeReorderReason,
}

#[derive(Debug)]
struct Draft<K> {
    key: K,
    rows: Vec<TreeReorderRow<K>>,
    members: HashSet<K>,
    pointer: bool,
    aim: usize,
}

/// Reorders whole subtrees with a provisional draft and a validated commit.
#[derive(Debug)]
pub struct TreeReorder<K> {
    rows: Vec<TreeReorderRow<K>>,
    draft: Option<Draft<K>>,
    max_depth: Option<usize>,
}

/// Creates a reorder model from a validated depth-first sequence.
///
/// # Errors
///
/// Returns [`InvalidTreeRows`] when a key repeats or a row is more than one
/// level deeper than the row before it.
pub fn create_tree_reorder<K: Clone + Eq + Hash>(
    rows: Vec<TreeReorderRow<K>>,
    max_depth: Option<usize>,
) -> Result<TreeReorder<K>, InvalidTreeRows> {
    let mut keys = HashSet::new();
    let mut next_max = 0;
    for row in &rows {
        if row.depth > next_max || !keys.insert(&row.key) {
            return Err(InvalidTreeRows);
        }
        next_max = row.depth + 1;
    }
    Ok(TreeReorder {
        rows,
        draft: None,
        max_depth,
    })
}

fn subtree_end<K>(rows: &[TreeReorderRow<K>], at: usize) -> usize {
    let depth = rows[at].depth;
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

impl<K: Clone + Eq + Hash> TreeReorder<K> {
    /// Returns the draft rows during a move and the committed rows otherwise.
    pub fn rows(&self) -> &[TreeReorderRow<K>] {
        self.draft.as_ref().map_or(&self.rows, |draft| &draft.rows)
    }

    pub(super) fn position(&self, key: &K) -> Option<(usize, usize, usize)> {
        let rows = self.rows();
        let at = rows.iter().position(|r| &r.key == key)?;
        let depth = rows[at].depth;
        let (_, order) = placement(rows, at);
        let following = rows[at..]
            .iter()
            .take_while(|r| r.depth >= depth)
            .filter(|r| r.depth == depth)
            .count();
        Some((order, order + following, depth))
    }

    /// Returns the key of the grabbed subtree root.
    pub fn grabbed(&self) -> Option<&K> {
        self.draft.as_ref().map(|draft| &draft.key)
    }

    /// Reports whether a row belongs to the grabbed subtree.
    pub fn moving(&self, key: &K) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|draft| draft.members.contains(key))
    }

    /// Reports whether a pointer drag is moving this row.
    pub fn dragging(&self, key: &K) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.pointer) && self.moving(key)
    }

    /// Starts a move for a known row, including all descendants.
    pub fn grab(&mut self, key: &K, pointer: bool) -> bool {
        if self.draft.is_some() {
            return false;
        }
        let Some(at) = Self::index(&self.rows, key) else {
            return false;
        };
        self.draft = Some(Draft {
            key: key.clone(),
            rows: self.rows.clone(),
            members: self.rows[at..subtree_end(&self.rows, at)]
                .iter()
                .map(|row| row.key.clone())
                .collect(),
            pointer,
            aim: self.rows[at].depth,
        });
        true
    }

    /// Places the grabbed subtree before a row, or at the end, at the nearest valid depth.
    pub fn place(&mut self, before: Option<&K>, depth: usize) -> bool {
        let Some(draft) = &mut self.draft else {
            return false;
        };
        let Some(next) = Self::project(&draft.rows, &draft.key, before, depth, self.max_depth)
        else {
            return false;
        };
        draft.rows = next;
        true
    }

    pub(super) fn place_visible(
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
            .find(|row| shown.contains(&row.key) && !draft.members.contains(&row.key))
            .map_or(0, |row| row.depth + 1);
        if draft.rows.get(to).is_some_and(|row| row.depth > max) {
            return false;
        }
        self.place(before, depth.min(max))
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
    pub fn set_rows(&mut self, rows: Vec<TreeReorderRow<K>>) -> Result<(), InvalidTreeRows> {
        let next = create_tree_reorder(rows, self.max_depth)?;
        let mut previous = std::mem::replace(self, next);
        let Some(draft) = previous.draft.take() else {
            return Ok(());
        };
        if !self.grab(&draft.key, draft.pointer) || draft.rows == previous.rows {
            return Ok(());
        }
        let at = Self::index(&draft.rows, &draft.key).expect("grabbed row exists");
        let old_depth = draft.rows[at].depth;
        let (parent, index) = placement(&draft.rows, at);
        let new_parent = parent
            .map(|at| &draft.rows[at].key)
            .map(|key| Self::index(&self.rows, key).filter(|_| !self.moving(key)));
        let parent_at = match new_parent {
            Some(Some(at)) => Some(at),
            None => None,
            Some(None) => return Ok(()),
        };
        let start = parent_at.map_or(0, |at| at + 1);
        let end = parent_at.map_or(self.rows.len(), |at| subtree_end(&self.rows, at));
        let depth = parent_at.map_or(0, |at| self.rows[at].depth + 1);
        let siblings: Vec<_> = (start..end)
            .filter(|&at| self.rows[at].depth == depth && !self.moving(&self.rows[at].key))
            .collect();
        let slot = siblings
            .iter()
            .enumerate()
            .filter_map(|(slot, &at)| {
                let before = Self::index(&draft.rows, &self.rows[at].key)?;
                if draft.rows[before].depth != old_depth {
                    return None;
                }
                let (old_parent, old_index) = placement(&draft.rows, before);
                (old_parent == parent).then_some((old_index, slot))
            })
            .min_by_key(|(old_index, _)| old_index.abs_diff(index))
            .map_or(index.min(siblings.len()), |(old_index, slot)| {
                slot + usize::from(old_index < index)
            });
        let before = siblings.get(slot).map_or(end, |&at| at);
        // The old subtree may already occupy the intended slot.
        let before = (before..self.rows.len())
            .map(|at| &self.rows[at].key)
            .find(|key| !self.moving(key))
            .cloned();
        self.place(before.as_ref(), depth);
        if let Some(rebased) = &mut self.draft {
            rebased.aim = depth;
        }
        Ok(())
    }

    /// Discards a pending move and restores the committed rows.
    pub fn cancel(&mut self) -> bool {
        self.draft.take().is_some()
    }

    /// Commits the draft if its position changed and the validator accepts it.
    pub fn drop_move(
        &mut self,
        validate: impl FnOnce(&[TreeReorderRow<K>], &TreeReordered<K>) -> bool,
    ) -> Option<TreeReordered<K>> {
        let draft = self.draft.take()?;
        let reason = if draft.pointer {
            TreeReorderReason::Drag
        } else {
            TreeReorderReason::MoveKey
        };
        self.commit(draft.rows, draft.key, reason, validate)
    }

    /// Moves a subtree directly, clamping the requested depth to its valid range.
    pub fn move_before(
        &mut self,
        key: &K,
        before: Option<&K>,
        depth: usize,
        validate: impl FnOnce(&[TreeReorderRow<K>], &TreeReordered<K>) -> bool,
    ) -> Option<TreeReordered<K>> {
        if self.draft.is_some() {
            return None;
        }
        let next = Self::project(&self.rows, key, before, depth, self.max_depth)?;
        self.commit(next, key.clone(), TreeReorderReason::Imperative, validate)
    }

    fn commit(
        &mut self,
        rows: Vec<TreeReorderRow<K>>,
        key: K,
        reason: TreeReorderReason,
        validate: impl FnOnce(&[TreeReorderRow<K>], &TreeReordered<K>) -> bool,
    ) -> Option<TreeReordered<K>> {
        if self.rows == rows {
            return None;
        }
        let at = Self::index(&rows, &key)?;
        let (parent, index) = placement(&rows, at);
        let change = TreeReordered {
            key,
            parent: parent.map(|i| rows[i].key.clone()),
            index,
            reason,
        };
        if !validate(&rows, &change) {
            return None;
        }
        self.rows = rows;
        Some(change)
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

    pub(super) fn keyboard_step(&mut self, key: &str, shown: &HashSet<K>, rtl: bool) -> bool {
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tree_view")))]
mod tests {
    use super::*;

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
        let mut tree = create_tree_reorder(original.clone(), None).unwrap();
        assert!(tree.grab(&'a', false));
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
        let mut tree = create_tree_reorder(original, None).unwrap();
        assert!(tree.grab(&'i', false));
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
        let mut tree = create_tree_reorder(notes(), None).unwrap();
        let shown = HashSet::from(['i', 'p', 'z']);
        assert!(tree.grab(&'i', false));
        assert!(tree.keyboard_step("down", &shown, false));
        assert!(tree.keyboard_step("right", &shown, false));
        assert!(!tree.keyboard_step("right", &shown, false));
        assert_eq!(
            tree.rows(),
            outline(&[('p', 0), ('s', 1), ('c', 2), ('a', 1), ('i', 1), ('z', 0)])
        );
    }

    #[test]
    fn reorder_caps_depth_and_skips_slots_that_cannot_fit_a_subtree() {
        let mut tree = create_tree_reorder(notes(), Some(1)).unwrap();
        let shown = notes().into_iter().map(|row| row.key).collect();
        assert!(tree.grab(&'z', false));
        assert!(tree.keyboard_step("right", &shown, false));
        assert!(!tree.keyboard_step("right", &shown, false));
        assert_eq!(tree.rows()[5].depth, 1);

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
        let mut tree = create_tree_reorder(original, Some(2)).unwrap();
        assert!(
            tree.move_before(&'x', Some(&'s'), 0, |_, _| panic!("invalid move"))
                .is_none()
        );
        assert!(tree.grab(&'x', false));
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

    #[test]
    fn imperative_move_commits_with_its_new_parent_and_sibling_index() {
        let mut tree = create_tree_reorder(notes(), None).unwrap();
        let change = tree.move_before(&'z', Some(&'s'), 1, |_, _| true).unwrap();
        assert_eq!(
            change,
            TreeReordered {
                key: 'z',
                parent: Some('p'),
                index: 0,
                reason: TreeReorderReason::Imperative,
            }
        );
        assert!(tree.move_before(&'p', Some(&'c'), 0, |_, _| true).is_none());
    }

    #[test]
    fn moved_row_rebases_before_its_neighbors_among_owner_rows() {
        let mut tree = create_tree_reorder(notes(), None).unwrap();
        assert!(tree.grab(&'a', false));
        assert!(tree.place(Some(&'i'), 0));
        tree.set_rows(outline(&[
            ('i', 0),
            ('p', 0),
            ('s', 1),
            ('a', 1),
            ('z', 0),
            ('t', 0),
        ]))
        .unwrap();
        let wanted = outline(&[('a', 0), ('i', 0), ('p', 0), ('s', 1), ('z', 0), ('t', 0)]);
        assert!(tree.drop_move(|rows, _| rows == wanted).is_some());
        assert_eq!(tree.rows(), wanted);
    }

    #[test]
    fn tree_reorder_rebases_under_a_moved_owner_parent() {
        let mut tree = create_tree_reorder(
            outline(&[('i', 0), ('w', 1), ('p', 0), ('b', 1), ('s', 1), ('n', 0)]),
            None,
        )
        .unwrap();
        assert!(tree.grab(&'b', false));
        assert!(tree.place(Some(&'n'), 1));
        tree.set_rows(outline(&[
            ('p', 0),
            ('b', 1),
            ('s', 1),
            ('i', 0),
            ('w', 1),
            ('n', 0),
        ]))
        .unwrap();
        assert_eq!(
            tree.rows(),
            outline(&[('p', 0), ('s', 1), ('b', 1), ('i', 0), ('w', 1), ('n', 0)])
        );
        let change = tree.drop_move(|_, _| true).unwrap();
        assert_eq!(
            (change.key, change.parent, change.index),
            ('b', Some('p'), 1)
        );
    }

    #[test]
    fn tree_reorder_rebases_when_the_previous_sibling_is_removed() {
        let mut tree =
            create_tree_reorder(outline(&[('a', 0), ('b', 0), ('c', 0), ('d', 0)]), None).unwrap();
        assert!(tree.grab(&'d', false));
        assert!(tree.place(Some(&'c'), 0));
        tree.set_rows(outline(&[('a', 0), ('c', 0), ('d', 0)]))
            .unwrap();
        assert_eq!(tree.rows(), outline(&[('a', 0), ('d', 0), ('c', 0)]));
    }

    #[test]
    fn tree_reorder_owner_removal_ends_the_move() {
        let mut tree = create_tree_reorder(rows(), None).unwrap();
        assert!(tree.grab(&'b', false));
        assert!(tree.place(Some(&'a'), 0));
        let next = outline(&[('a', 0), ('d', 0), ('e', 0)]);
        tree.set_rows(next.clone()).unwrap();
        assert!(tree.grabbed().is_none());
        assert!(
            tree.drop_move(|_, _| panic!("deleted row cannot be dropped"))
                .is_none()
        );
        assert_eq!(tree.rows(), next);
    }

    #[test]
    fn tree_reorder_unmoved_draft_keeps_owner_rows() {
        let mut tree = create_tree_reorder(rows(), None).unwrap();
        assert!(tree.grab(&'b', false));
        let next = outline(&[('a', 0), ('b', 1), ('c', 2), ('e', 0)]);
        tree.set_rows(next.clone()).unwrap();
        assert_eq!(tree.rows(), next);
        assert!(
            tree.drop_move(|_, _| panic!("unmoved row cannot emit a change"))
                .is_none()
        );
    }

    #[test]
    fn moving_a_subtree_preserves_descendants_and_validates_commit() {
        let mut reorder = create_tree_reorder(rows(), Some(2)).unwrap();
        assert!(reorder.grab(&'b', false));
        assert!(reorder.moving(&'c'));
        assert!(!reorder.place(Some(&'c'), 0));
        assert!(reorder.place(None, 8));
        assert_eq!(reorder.rows()[3].depth, 1);
        assert!(reorder.drop_move(|_, _| false).is_none());
        assert_eq!(reorder.rows(), rows());
        let change = reorder.move_before(&'b', None, 8, |_, _| true).unwrap();
        assert_eq!(change.parent, Some('e'));
        assert_eq!(change.index, 0);
        assert_eq!(reorder.rows()[4], TreeReorderRow { key: 'c', depth: 2 });
    }

    #[test]
    fn rejects_duplicates_and_invalid_depth_jumps() {
        let mut input = rows();
        input[1].depth = 2;
        assert!(create_tree_reorder(input, None).is_err());
        let mut input = rows();
        input[1].key = 'a';
        assert!(create_tree_reorder(input, None).is_err());
    }
}
