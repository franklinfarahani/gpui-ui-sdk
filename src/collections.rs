//! Framework-independent collection models for tree views and command palettes.

use crate::controls::CheckState;
use crate::lists::TreeCheckStrategy;
use std::collections::{HashMap, HashSet};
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
    positions: Vec<usize>,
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
        let mut positions = Vec::with_capacity(unique.len());
        let mut children = vec![Vec::new(); unique.len()];
        let mut roots = Vec::new();
        for (index, node) in unique.iter_mut().enumerate() {
            let parent = node
                .parent
                .as_ref()
                .and_then(|key| indices.get(key))
                .copied();
            let siblings = if let Some(parent) = parent {
                &mut children[parent]
            } else {
                node.parent = None;
                &mut roots
            };
            siblings.push(index);
            positions.push(siblings.len());
            parents.push(parent);
        }
        let tree = Self {
            nodes: unique,
            indices,
            parents,
            positions,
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
        Some((self.positions[index], siblings.len()))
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
    pub(crate) fn checked_states(
        &self,
        value: &[K],
        strategy: TreeCheckStrategy,
    ) -> HashMap<K, CheckState> {
        let order = self.walk(&self.roots, |_| true);
        let mut checked = self.selections(value);
        let states = if strategy == TreeCheckStrategy::Independent {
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
    #[cfg(test)]
    pub(crate) fn toggle_checked(
        &self,
        value: &[K],
        key: &K,
        strategy: TreeCheckStrategy,
    ) -> Vec<K> {
        self.toggle_checked_where(value, key, strategy, |key| {
            self.node(key).is_some_and(|node| !node.disabled)
        })
    }

    pub(crate) fn toggle_checked_where(
        &self,
        value: &[K],
        key: &K,
        strategy: TreeCheckStrategy,
        checkable: impl Fn(&K) -> bool,
    ) -> Vec<K> {
        if !checkable(key) {
            return value.to_vec();
        }
        if strategy == TreeCheckStrategy::Independent {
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

        let affected = self.indices.get(key).map_or_else(Vec::new, |&index| {
            if self.children[index].is_empty() {
                vec![index]
            } else {
                self.walk(&self.children[index], |child| {
                    checkable(&self.nodes[child].key)
                })
                .into_iter()
                .filter(|&child| {
                    self.children[child].is_empty() && checkable(&self.nodes[child].key)
                })
                .collect()
            }
        });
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
                        TreeCheckStrategy::Leaf => self.children[index].is_empty(),
                        TreeCheckStrategy::Trunk => self.parents[index]
                            .is_none_or(|parent| states[parent] != CheckState::Checked),
                        _ => true,
                    }
            })
            .map(|index| self.nodes[index].key.clone())
            .collect()
    }

    pub(crate) fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn ordered_nodes(
        &self,
        root: Option<&K>,
        enter: impl Fn(&K) -> bool,
    ) -> impl Iterator<Item = &TreeNode<K, T>> {
        let indices = match root {
            None => self.roots.as_slice(),
            Some(key) => self
                .indices
                .get(key)
                .map_or(&[][..], |&index| &self.children[index]),
        };
        self.walk(indices, |index| enter(&self.nodes[index].key))
            .into_iter()
            .map(|index| &self.nodes[index])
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

/// Filters and ranks a page of commands. Keywords receive 95% of their
/// raw score. Equal scores, including empty-query matches, keep input order.
pub fn rank_commands<'a, K>(commands: &'a [Command<K>], query: &str) -> Vec<CommandMatch<'a, K>> {
    let needle = crate::text::normalize(query);
    let mut matches: Vec<_> = commands
        .iter()
        .filter_map(|command| {
            let label = crate::text::score_folded(&crate::text::normalize(&command.label), &needle);
            let score = command.keywords.iter().fold(label, |best, keyword| {
                best.max(
                    crate::text::score_folded(&crate::text::normalize(keyword), &needle) * 0.95,
                )
            });
            (score > 0.0).then_some(CommandMatch { command, score })
        })
        .collect();
    matches.sort_by(|left, right| right.score.total_cmp(&left.score));
    matches
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "collections")))]
mod tests {
    use super::*;
    use crate::text::fuzzy_score;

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
        use TreeCheckStrategy::*;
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
}
