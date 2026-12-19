//! Framework-independent collection models for tree views, command palettes,
//! and undoable edits.

use crate::controls::CheckState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

/// A tree node with a typed key and application payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode<K, T> {
    /// Unique identity within the tree.
    pub key: K,
    /// Parent identity, or none for a root.
    pub parent: Option<K>,
    /// Identifies branches whose children may be loaded later.
    pub branch: bool,
    /// Prevents checking and changing expansion through keyboard navigation.
    pub disabled: bool,
    /// Application-owned data.
    pub data: T,
}

/// A tree could not be constructed because its parent links form a cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeCycle;

impl std::fmt::Display for TreeCycle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("tree parent links contain a cycle")
    }
}

impl std::error::Error for TreeCycle {}

/// Tree topology and expansion state, with siblings in input order.
#[derive(Debug, Clone)]
pub struct Tree<K, T> {
    nodes: Vec<TreeNode<K, T>>,
    indices: HashMap<K, usize>,
    parents: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    roots: Vec<usize>,
    expanded: HashSet<usize>,
}

/// A logical horizontal navigation direction. Swap directions for RTL input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeDirection {
    /// Close the current branch or move to its parent.
    Left,
    /// Open the current branch or move to its first focusable child.
    Right,
}

/// The outcome of a horizontal navigation action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeNavigation<K> {
    /// The focused branch opened.
    Expanded,
    /// The focused branch closed.
    Collapsed,
    /// Focus should move to this node.
    Focus(K),
    /// Neither expansion nor focus changed.
    Unchanged,
}

/// How checked identities are reported and whether checking cascades.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CheckStrategy {
    /// Report checked nodes with no known children.
    #[default]
    Leaf,
    /// Report every fully checked node.
    Branch,
    /// Report outermost fully checked nodes.
    Trunk,
    /// Each node has its own check state.
    Independent,
}

impl<K: Clone + Eq + Hash, T> Tree<K, T> {
    /// Builds a collapsed forest. The first node with each key wins and
    /// missing parents are treated as roots. Cycles are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`TreeCycle`] when a node is its own ancestor.
    pub fn new(nodes: impl IntoIterator<Item = TreeNode<K, T>>) -> Result<Self, TreeCycle> {
        let mut indices = HashMap::new();
        let mut unique = Vec::new();
        for node in nodes {
            if let std::collections::hash_map::Entry::Vacant(entry) =
                indices.entry(node.key.clone())
            {
                entry.insert(unique.len());
                unique.push(node);
            }
        }
        let mut parents = Vec::with_capacity(unique.len());
        let mut children = vec![Vec::new(); unique.len()];
        let mut roots = Vec::new();
        for (index, node) in unique.iter_mut().enumerate() {
            let parent = node
                .parent
                .as_ref()
                .and_then(|key| indices.get(key))
                .copied();
            if let Some(parent) = parent {
                children[parent].push(index);
            } else {
                node.parent = None;
                roots.push(index);
            }
            parents.push(parent);
        }
        let tree = Self {
            nodes: unique,
            indices,
            parents,
            children,
            roots,
            expanded: HashSet::new(),
        };
        if tree.walk(&tree.roots, |_| true).len() != tree.nodes.len() {
            return Err(TreeCycle);
        }
        Ok(tree)
    }

    /// Looks up a node by key.
    pub fn node(&self, key: &K) -> Option<&TreeNode<K, T>> {
        self.indices.get(key).map(|&index| &self.nodes[index])
    }

    /// Returns the node's parent, when present.
    pub fn parent(&self, key: &K) -> Option<&TreeNode<K, T>> {
        let index = *self.indices.get(key)?;
        self.parents[index].map(|parent| &self.nodes[parent])
    }

    /// Iterates over direct children, or roots when no key is supplied.
    pub fn children(&self, key: Option<&K>) -> impl Iterator<Item = &TreeNode<K, T>> {
        let indices = match key {
            None => self.roots.as_slice(),
            Some(key) => self
                .indices
                .get(key)
                .map_or(&[][..], |&index| &self.children[index]),
        };
        indices.iter().map(|&index| &self.nodes[index])
    }

    /// Returns the node's one-based depth, if it exists.
    pub fn level(&self, key: &K) -> Option<usize> {
        let mut parent = self.parents[*self.indices.get(key)?];
        let mut level = 1;
        while let Some(index) = parent {
            level += 1;
            parent = self.parents[index];
        }
        Some(level)
    }

    /// Returns the one-based position and count among the node's siblings.
    pub fn position(&self, key: &K) -> Option<(usize, usize)> {
        let &index = self.indices.get(key)?;
        let siblings = self.parents[index].map_or(&self.roots, |parent| &self.children[parent]);
        let position = siblings.iter().position(|&sibling| sibling == index)?;
        Some((position + 1, siblings.len()))
    }

    /// Reports whether the node has children or was explicitly marked a branch.
    pub fn is_branch(&self, key: &K) -> bool {
        self.indices
            .get(key)
            .is_some_and(|&index| self.nodes[index].branch || !self.children[index].is_empty())
    }

    /// Reports whether the branch is expanded, even when an ancestor is closed.
    pub fn is_expanded(&self, key: &K) -> bool {
        self.indices
            .get(key)
            .is_some_and(|index| self.expanded.contains(index))
    }

    /// Sets expansion for a known branch. Returns whether it changed.
    pub fn set_expanded(&mut self, key: &K, expanded: bool) -> bool {
        if !self.is_branch(key) {
            return false;
        }
        let index = self.indices[key];
        if expanded {
            self.expanded.insert(index)
        } else {
            self.expanded.remove(&index)
        }
    }

    /// Returns only visible nodes, in depth-first display order.
    #[must_use]
    pub fn visible(&self) -> Vec<&TreeNode<K, T>> {
        self.walk(&self.roots, |index| self.expanded.contains(&index))
            .into_iter()
            .map(|index| &self.nodes[index])
            .collect()
    }

    /// Handles a horizontal arrow from a visible node. Disabled nodes cannot
    /// open or close. The focus policy controls whether disabled children can receive focus.
    pub fn navigate(
        &mut self,
        key: &K,
        direction: TreeDirection,
        focusable_when_disabled: bool,
    ) -> TreeNavigation<K> {
        let Some(&index) = self.indices.get(key) else {
            return TreeNavigation::Unchanged;
        };
        let mut ancestor = self.parents[index];
        while let Some(parent) = ancestor {
            if !self.expanded.contains(&parent) {
                return TreeNavigation::Unchanged;
            }
            ancestor = self.parents[parent];
        }
        let disabled = self.nodes[index].disabled;
        let target = match direction {
            TreeDirection::Right if self.expanded.contains(&index) => self.children[index]
                .iter()
                .copied()
                .find(|&child| focusable_when_disabled || !self.nodes[child].disabled),
            TreeDirection::Right if !disabled && self.set_expanded(key, true) => {
                return TreeNavigation::Expanded;
            }
            TreeDirection::Right => None,
            TreeDirection::Left if !disabled && self.set_expanded(key, false) => {
                return TreeNavigation::Collapsed;
            }
            TreeDirection::Left => {
                let mut parent = self.parents[index];
                while let Some(ancestor) = parent {
                    if focusable_when_disabled || !self.nodes[ancestor].disabled {
                        break;
                    }
                    parent = self.parents[ancestor];
                }
                parent
            }
        };
        target.map_or(TreeNavigation::Unchanged, |target| {
            TreeNavigation::Focus(self.nodes[target].key.clone())
        })
    }

    /// Resolves the checkbox state of all nodes from a checked value.
    /// Under cascading strategies a supplied branch represents its entire subtree.
    pub fn checked_states(&self, value: &[K], strategy: CheckStrategy) -> HashMap<K, CheckState> {
        let order = self.walk(&self.roots, |_| true);
        let mut checked = self.selections(value);
        let states = if strategy == CheckStrategy::Independent {
            checked.into_iter().map(Self::binary_state).collect()
        } else {
            self.cascade(&order, &mut checked);
            self.states(&order, &checked)
        };
        self.nodes
            .iter()
            .zip(states)
            .map(|(node, state)| (node.key.clone(), state))
            .collect()
    }

    /// Toggles a node and returns the checked value for the selected strategy.
    /// Disabled nodes shield their descendants from an ancestor's toggle.
    /// Cascading output follows tree order. Independent output keeps value order.
    pub fn toggle_checked(&self, value: &[K], key: &K, strategy: CheckStrategy) -> Vec<K> {
        let Some(&index) = self.indices.get(key) else {
            return value.to_vec();
        };
        if self.nodes[index].disabled {
            return value.to_vec();
        }
        if strategy == CheckStrategy::Independent {
            return if value.contains(key) {
                value
                    .iter()
                    .filter(|other| *other != key)
                    .cloned()
                    .collect()
            } else {
                value
                    .iter()
                    .cloned()
                    .chain(std::iter::once(key.clone()))
                    .collect()
            };
        }
        let order = self.walk(&self.roots, |_| true);
        let mut checked = self.selections(value);
        self.cascade(&order, &mut checked);

        let affected = if self.children[index].is_empty() {
            vec![index]
        } else {
            self.walk(&self.children[index], |child| !self.nodes[child].disabled)
                .into_iter()
                .filter(|&child| self.children[child].is_empty() && !self.nodes[child].disabled)
                .collect()
        };
        let check = affected.iter().any(|&leaf| !checked[leaf]);
        for leaf in affected {
            checked[leaf] = check;
        }

        let states = self.states(&order, &checked);
        order
            .into_iter()
            .filter(|&index| {
                states[index] == CheckState::Checked
                    && match strategy {
                        CheckStrategy::Leaf => self.children[index].is_empty(),
                        CheckStrategy::Trunk => self.parents[index]
                            .is_none_or(|parent| states[parent] != CheckState::Checked),
                        _ => true,
                    }
            })
            .map(|index| self.nodes[index].key.clone())
            .collect()
    }

    fn walk(&self, roots: &[usize], enter: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut stack: Vec<_> = roots.iter().rev().copied().collect();
        let mut order = Vec::new();
        while let Some(index) = stack.pop() {
            order.push(index);
            if enter(index) {
                stack.extend(self.children[index].iter().rev().copied());
            }
        }
        order
    }

    fn selections(&self, value: &[K]) -> Vec<bool> {
        let mut checked = vec![false; self.nodes.len()];
        for index in value.iter().filter_map(|key| self.indices.get(key)) {
            checked[*index] = true;
        }
        checked
    }

    fn cascade(&self, order: &[usize], checked: &mut [bool]) {
        for &index in order {
            if checked[index] {
                for &child in &self.children[index] {
                    checked[child] = true;
                }
            }
        }
    }

    fn states(&self, order: &[usize], checked: &[bool]) -> Vec<CheckState> {
        let mut states = vec![CheckState::Unchecked; self.nodes.len()];
        for &index in order.iter().rev() {
            let children = &self.children[index];
            states[index] = if children.is_empty() {
                Self::binary_state(checked[index])
            } else {
                let first = states[children[0]];
                if children.iter().all(|&child| states[child] == first) {
                    first
                } else {
                    CheckState::Mixed
                }
            };
        }
        states
    }

    fn binary_state(checked: bool) -> CheckState {
        if checked {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        }
    }
}

/// A searchable command on the current palette page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command<K> {
    /// Application command identity.
    pub key: K,
    /// Display label and primary search text.
    pub label: String,
    /// Secondary search terms.
    pub keywords: Vec<String>,
}

/// A matching command and its score in the range (0, 1].
#[derive(Debug, Clone, PartialEq)]
pub struct CommandMatch<'a, K> {
    /// Original command, borrowed from the caller's list.
    pub command: &'a Command<K>,
    /// Match quality.
    pub score: f64,
}

/// Scores exact, prefix, word-start, substring, and subsequence matches in
/// that order. Empty queries score 1. Matching uses Unicode lowercase and
/// common Latin accent folding. Locale-specific collation is outside this scorer.
#[must_use]
pub fn fuzzy_score(text: &str, query: &str) -> f64 {
    score_folded(&fold(text), &fold(query))
}

/// Filters and ranks a page of commands. Keywords receive 95% of their
/// raw score. Equal scores, including empty-query matches, keep input order.
pub fn rank_commands<'a, K>(commands: &'a [Command<K>], query: &str) -> Vec<CommandMatch<'a, K>> {
    let needle = fold(query);
    let mut matches: Vec<_> = commands
        .iter()
        .filter_map(|command| {
            let label = score_folded(&fold(&command.label), &needle);
            let score = command.keywords.iter().fold(label, |best, keyword| {
                best.max(score_folded(&fold(keyword), &needle) * 0.95)
            });
            (score > 0.0).then_some(CommandMatch { command, score })
        })
        .collect();
    matches.sort_by(|left, right| right.score.total_cmp(&left.score));
    matches
}

fn fold(text: &str) -> String {
    crate::fold(text.trim())
}

fn starts_word(text: &str, index: usize) -> bool {
    index == 0 || b" -_/.:,()[]@#".contains(&text.as_bytes()[index - 1])
}

fn score_folded(text: &str, needle: &str) -> f64 {
    if needle.is_empty() || text == needle {
        return 1.0;
    }
    if let Some(index) = text.find(needle) {
        let base = if index == 0 {
            0.9
        } else if text
            .char_indices()
            .skip_while(|&(offset, _)| offset < index)
            .any(|(offset, _)| starts_word(text, offset) && text[offset..].starts_with(needle))
        {
            0.75
        } else {
            0.6
        };
        return base
            + 0.09 * needle.encode_utf16().count() as f64 / text.encode_utf16().count() as f64;
    }

    let mut position = 0;
    let mut previous_end = None;
    let mut bonus = 0;
    let mut count = 0;
    for character in needle.chars().filter(|&character| character != ' ') {
        let Some(relative) = text[position..].find(character) else {
            return 0.0;
        };
        let found = position + relative;
        bonus += usize::from(starts_word(text, found)) + usize::from(previous_end == Some(found));
        position = found + character.len_utf8();
        previous_end = Some(position);
        count += 1;
    }
    0.1 + 0.4 * bonus as f64 / (2 * count) as f64
}

/// A bounded history of state snapshots with optional edit grouping.
#[derive(Debug, Clone)]
pub struct UndoHistory<T> {
    entries: VecDeque<T>,
    index: usize,
    limit: usize,
    group_delay: std::time::Duration,
    group: Option<(String, std::time::Duration)>,
}

impl<T> UndoHistory<T> {
    /// Starts history with an initial snapshot. The limit counts undo steps.
    pub fn new(initial: T, limit: usize) -> Self {
        Self {
            entries: VecDeque::from([initial]),
            index: 0,
            limit,
            group_delay: std::time::Duration::from_millis(500),
            group: None,
        }
    }

    /// Sets how long consecutive edits can share an entry.
    pub fn set_group_delay(&mut self, delay: std::time::Duration) {
        self.group_delay = delay;
    }

    /// Returns the snapshot at the history cursor.
    #[must_use]
    pub fn current(&self) -> &T {
        &self.entries[self.index]
    }

    /// Records a standalone snapshot and discards any redo entries.
    pub fn record(&mut self, state: T) {
        self.seal();
        self.push(state);
    }

    /// Records a snapshot at a caller-provided monotonic time. Consecutive
    /// nonempty group names join when the gap is less than the grouping delay.
    pub fn record_grouped(&mut self, state: T, group: &str, time: std::time::Duration) {
        if group.is_empty() {
            self.record(state);
            return;
        }
        let joins = self
            .group
            .as_ref()
            .is_some_and(|(previous_group, previous_time)| {
                previous_group == group
                    && time
                        .checked_sub(*previous_time)
                        .is_some_and(|gap| gap < self.group_delay)
            });
        if joins {
            self.entries[self.index] = state;
        } else {
            self.push(state);
        }
        self.group = Some((group.to_owned(), time));
    }

    /// Ends the current edit group.
    pub fn seal(&mut self) {
        self.group = None;
    }

    /// Reports whether undo can move the cursor.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    /// Reports whether redo can move the cursor.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Ends grouping and moves to the preceding snapshot, if present.
    pub fn undo(&mut self) -> Option<&T> {
        self.seal();
        if !self.can_undo() {
            return None;
        }
        self.index -= 1;
        Some(self.current())
    }

    /// Ends grouping and moves to the following snapshot, if present.
    pub fn redo(&mut self) -> Option<&T> {
        self.seal();
        if !self.can_redo() {
            return None;
        }
        self.index += 1;
        Some(self.current())
    }

    /// Updates all retained snapshots without creating an undo entry.
    pub fn map(&mut self, mut update: impl FnMut(&mut T)) {
        self.entries.iter_mut().for_each(&mut update);
    }

    /// Discards history and makes this the only retained snapshot.
    pub fn reset(&mut self, state: T) {
        self.entries.clear();
        self.entries.push_back(state);
        self.index = 0;
        self.seal();
    }

    fn push(&mut self, state: T) {
        self.entries.truncate(self.index + 1);
        self.entries.push_back(state);
        if self.entries.len() - 1 > self.limit {
            self.entries.pop_front();
        }
        self.index = self.entries.len() - 1;
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "collections")))]
mod tests {
    use super::*;
    use std::time::Duration;

    fn node(key: u8, parent: Option<u8>, branch: bool, disabled: bool) -> TreeNode<u8, String> {
        TreeNode {
            key,
            parent,
            branch,
            disabled,
            data: key.to_string(),
        }
    }

    fn tree() -> Tree<u8, String> {
        Tree::new([
            node(1, None, false, false),
            node(2, Some(1), false, true),
            node(3, Some(2), false, false),
            node(4, Some(1), true, false),
            node(5, Some(99), false, false),
            node(5, Some(1), false, false),
        ])
        .unwrap()
    }

    #[test]
    fn tree_visible_order_and_expansion() {
        let mut tree = tree();
        let keys = |tree: &Tree<u8, String>| {
            tree.visible()
                .into_iter()
                .map(|node| node.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&tree), [1, 5]);
        assert_eq!(tree.level(&3), Some(3));
        assert_eq!(
            tree.children(Some(&1))
                .map(|node| node.key)
                .collect::<Vec<_>>(),
            [2, 4]
        );
        assert_eq!(tree.node(&5).unwrap().parent, None);
        assert!(tree.set_expanded(&2, true));
        assert_eq!(keys(&tree), [1, 5]);
        assert!(tree.set_expanded(&1, true));
        assert_eq!(keys(&tree), [1, 2, 3, 4, 5]);
        assert!(tree.set_expanded(&4, true));
        assert!(!tree.set_expanded(&5, true));
        assert!(tree.set_expanded(&1, false));
        assert!(tree.is_expanded(&2));
        assert_eq!(keys(&tree), [1, 5]);
    }

    #[test]
    fn tree_collection_resolves_late_parents_orphans_and_sibling_positions() {
        let tree = Tree::new([
            node(2, Some(1), false, false),
            node(1, None, false, false),
            node(3, Some(8), true, false),
            node(4, Some(1), false, false),
        ])
        .unwrap();
        assert_eq!(
            tree.children(None).map(|node| node.key).collect::<Vec<_>>(),
            [1, 3]
        );
        assert_eq!(
            tree.children(Some(&1))
                .map(|node| node.key)
                .collect::<Vec<_>>(),
            [2, 4]
        );
        assert_eq!(tree.parent(&2).map(|node| node.key), Some(1));
        assert!(tree.parent(&3).is_none());
        assert_eq!(tree.level(&4), Some(2));
        assert_eq!(tree.position(&4), Some((2, 2)));
        assert_eq!(tree.position(&3), Some((2, 2)));
        assert!(tree.is_branch(&1));
        assert!(tree.is_branch(&3));
        assert!(!tree.is_branch(&4));
    }

    #[test]
    fn tree_navigation_skips_disabled_ancestor_when_it_cannot_take_focus() {
        let mut tree = tree();
        tree.set_expanded(&1, true);
        tree.set_expanded(&2, true);
        assert_eq!(
            tree.navigate(&3, TreeDirection::Left, false),
            TreeNavigation::Focus(1)
        );
        assert_eq!(
            tree.navigate(&3, TreeDirection::Left, true),
            TreeNavigation::Focus(2)
        );
    }

    #[test]
    fn cycles_are_rejected() {
        assert_eq!(
            Tree::new([
                node(1, Some(2), false, false),
                node(2, Some(1), false, false)
            ])
            .unwrap_err(),
            TreeCycle
        );
        assert_eq!(
            Tree::new([node(1, Some(1), false, false)]).unwrap_err(),
            TreeCycle
        );
    }

    #[test]
    fn horizontal_navigation_opens_moves_and_closes() {
        use TreeDirection::{Left, Right};
        use TreeNavigation::*;
        let mut tree = tree();
        assert_eq!(tree.navigate(&4, Right, true), Unchanged);
        assert_eq!(tree.navigate(&1, Right, false), Expanded);
        assert_eq!(tree.navigate(&1, Right, false), Focus(4));
        assert_eq!(tree.navigate(&1, Right, true), Focus(2));
        assert_eq!(tree.navigate(&2, Right, true), Unchanged);
        assert_eq!(tree.navigate(&4, Right, true), Expanded);
        assert_eq!(tree.navigate(&4, Right, true), Unchanged);
        assert_eq!(tree.navigate(&4, Left, true), Collapsed);
        assert_eq!(tree.navigate(&4, Left, true), Focus(1));
        assert_eq!(tree.navigate(&1, Left, true), Collapsed);
        assert_eq!(tree.navigate(&1, Left, true), Unchanged);
    }

    #[test]
    fn tree_checks_cascade_and_disabled_branches_shield_children() {
        use CheckState::*;
        use CheckStrategy::*;
        let tree = tree();
        let checked = tree.toggle_checked(&[], &1, Leaf);
        assert_eq!(checked, [4]);
        let states = tree.checked_states(&checked, Leaf);
        assert_eq!(states[&1], Mixed);
        assert_eq!(states[&2], Unchecked);
        assert_eq!(states[&3], Unchecked);
        assert_eq!(states[&4], Checked);
        assert!(tree.toggle_checked(&checked, &1, Leaf).is_empty());
        assert_eq!(tree.toggle_checked(&checked, &3, Branch), [1, 2, 3, 4]);
        assert_eq!(tree.toggle_checked(&checked, &3, Trunk), [1]);
        assert_eq!(tree.toggle_checked(&[1], &1, Leaf), [3]);
        assert!(tree.toggle_checked(&[], &2, Leaf).is_empty());
        assert_eq!(tree.toggle_checked(&[5], &1, Independent), [5, 1]);
        assert_eq!(tree.checked_states(&[1], Independent)[&4], Unchecked);
    }

    #[test]
    fn fuzzy_match_quality_and_folding() {
        let scores = [
            "push",
            "Push all",
            "git push",
            "git xpush",
            "publish shell",
            "pull",
        ]
        .map(|label| fuzzy_score(label, "push"));
        assert!(scores.windows(2).all(|pair| pair[0] > pair[1]));
        assert_eq!(scores[5], 0.0);
        assert_eq!(fuzzy_score("  Łódź ", "lodz"), 1.0);
        assert_eq!(fuzzy_score("E\u{301}diter", "editer"), 1.0);
        assert!(fuzzy_score("Git push", "git ps") > 0.0);
        assert!(fuzzy_score("🚀 ship", "🚀s") > 0.0);
        assert!(fuzzy_score("xpush push", "push") > fuzzy_score("xpush xpush", "push"));
    }

    #[test]
    fn ranks_keywords_and_preserves_ties() {
        let commands = [
            Command {
                key: 0,
                label: "Deploy".into(),
                keywords: vec!["push".into()],
            },
            Command {
                key: 1,
                label: "Push".into(),
                keywords: vec![],
            },
            Command {
                key: 2,
                label: "Push".into(),
                keywords: vec![],
            },
            Command {
                key: 3,
                label: "Quit".into(),
                keywords: vec![],
            },
        ];
        let ranked = |query| {
            rank_commands(&commands, query)
                .into_iter()
                .map(|entry| entry.command.key)
                .collect::<Vec<_>>()
        };
        assert_eq!(ranked("PUSH"), [1, 2, 0]);
        assert_eq!(ranked("  "), [0, 1, 2, 3]);
    }

    #[test]
    fn bounded_history_and_redo_invalidation() {
        let mut history = UndoHistory::new(0, 2);
        for state in 1..=3 {
            history.record(state);
        }
        assert_eq!(history.undo(), Some(&2));
        assert_eq!(history.undo(), Some(&1));
        assert_eq!(history.undo(), None);
        assert_eq!(history.redo(), Some(&2));
        history.record(4);
        assert_eq!(history.redo(), None);
        assert_eq!(history.current(), &4);
        history.map(|state| *state *= 10);
        assert_eq!(history.undo(), Some(&20));
        assert_eq!(history.redo(), Some(&40));
        history.reset(9);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert_eq!(history.current(), &9);

        let mut single = UndoHistory::new(0, 0);
        single.record(1);
        assert_eq!(single.current(), &1);
        assert_eq!(single.undo(), None);
    }

    #[test]
    fn grouping_ends_at_delay_seal_or_navigation() {
        let mut history = UndoHistory::new("", 100);
        let ms = Duration::from_millis;
        history.record_grouped("a", "insert", ms(0));
        history.record_grouped("ab", "insert", ms(499));
        history.record_grouped("abc", "insert", ms(999));
        history.seal();
        history.record_grouped("abcd", "insert", ms(1000));
        assert_eq!(history.undo(), Some(&"abc"));
        assert_eq!(history.undo(), Some(&"ab"));
        assert_eq!(history.redo(), Some(&"abc"));
        history.record_grouped("abce", "insert", ms(1001));
        assert!(!history.can_redo());
        assert_eq!(history.undo(), Some(&"abc"));
        assert_eq!(history.undo(), Some(&"ab"));
        assert_eq!(history.undo(), Some(&""));
    }
}
