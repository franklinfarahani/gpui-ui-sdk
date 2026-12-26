//! Framework-independent collection models for tree views and command palettes.

use crate::forms::CheckedState;
use crate::lists::{TreeCheckStrategy, TreeCollectionNode, TreeCycle};
use gpui::SharedString;
use std::collections::HashMap;

/// Tree topology with siblings in input order.
#[derive(Debug, Clone)]
pub(crate) struct Tree {
    nodes: Vec<TreeCollectionNode>,
    indices: HashMap<SharedString, usize>,
    parents: Vec<Option<usize>>,
    positions: Vec<usize>,
    children: Vec<Vec<usize>>,
    roots: Vec<usize>,
}

impl Tree {
    /// Builds a forest. The first node with each key wins and
    /// missing parents are treated as roots. Cycles are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`TreeCycle`] when a node is its own ancestor.
    pub(crate) fn new(
        nodes: impl IntoIterator<Item = TreeCollectionNode>,
    ) -> Result<Self, TreeCycle> {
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
        };
        if tree.walk(&tree.roots, |_| true).len() != tree.nodes.len() {
            return Err(TreeCycle);
        }
        Ok(tree)
    }

    /// Looks up a node by key.
    pub(crate) fn node(&self, key: &SharedString) -> Option<&TreeCollectionNode> {
        self.indices.get(key).map(|&index| &self.nodes[index])
    }

    /// Returns the node's parent, when present.
    pub(crate) fn parent(&self, key: &SharedString) -> Option<&TreeCollectionNode> {
        let index = *self.indices.get(key)?;
        self.parents[index].map(|parent| &self.nodes[parent])
    }

    /// Iterates over direct children, or roots when no key is supplied.
    pub(crate) fn children(
        &self,
        key: Option<&SharedString>,
    ) -> impl Iterator<Item = &TreeCollectionNode> {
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
    pub(crate) fn level(&self, key: &SharedString) -> Option<usize> {
        let mut parent = self.parents[*self.indices.get(key)?];
        let mut level = 1;
        while let Some(index) = parent {
            level += 1;
            parent = self.parents[index];
        }
        Some(level)
    }

    /// Returns the one-based position and count among the node's siblings.
    pub(crate) fn position(&self, key: &SharedString) -> Option<(usize, usize)> {
        let &index = self.indices.get(key)?;
        let siblings = self.parents[index].map_or(&self.roots, |parent| &self.children[parent]);
        Some((self.positions[index], siblings.len()))
    }

    /// Reports whether the node has children or was explicitly marked a branch.
    pub(crate) fn is_branch(&self, key: &SharedString) -> bool {
        self.indices
            .get(key)
            .is_some_and(|&index| self.nodes[index].branch || !self.children[index].is_empty())
    }

    /// Resolves the checkbox state of all nodes from a checked value.
    /// Under cascading strategies a supplied branch represents its entire subtree.
    pub(crate) fn checked_states(
        &self,
        value: &[SharedString],
        strategy: TreeCheckStrategy,
    ) -> HashMap<SharedString, CheckedState> {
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
    /// Uncheckable nodes shield their descendants from an ancestor's toggle.
    /// Cascading output follows tree order. Independent output keeps value order.
    pub(crate) fn toggle_checked_where(
        &self,
        value: &[SharedString],
        key: &SharedString,
        strategy: TreeCheckStrategy,
        checkable: impl Fn(&SharedString) -> bool,
    ) -> Vec<SharedString> {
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
                states[index] == CheckedState::Checked
                    && match strategy {
                        TreeCheckStrategy::Leaf => self.children[index].is_empty(),
                        TreeCheckStrategy::Trunk => self.parents[index]
                            .is_none_or(|parent| states[parent] != CheckedState::Checked),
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
        root: Option<&SharedString>,
        enter: impl Fn(&SharedString) -> bool,
    ) -> impl Iterator<Item = &TreeCollectionNode> {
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

    fn selections(&self, value: &[SharedString]) -> Vec<bool> {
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

    fn states(&self, order: &[usize], checked: &[bool]) -> Vec<CheckedState> {
        let mut states = vec![CheckedState::Unchecked; self.nodes.len()];
        for &index in order.iter().rev() {
            let children = &self.children[index];
            states[index] = if children.is_empty() {
                Self::binary_state(checked[index])
            } else {
                let first = states[children[0]];
                if children.iter().all(|&child| states[child] == first) {
                    first
                } else {
                    CheckedState::Indeterminate
                }
            };
        }
        states
    }

    fn binary_state(checked: bool) -> CheckedState {
        if checked {
            CheckedState::Checked
        } else {
            CheckedState::Unchecked
        }
    }
}

/// A searchable command on the current palette page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Command<K> {
    /// Application command identity.
    pub(crate) key: K,
    /// Display label and primary search text.
    pub(crate) label: String,
    /// Secondary search terms.
    pub(crate) keywords: Vec<String>,
}

/// A matching command and its score in the range (0, 1].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CommandMatch<'a, K> {
    /// Original command, borrowed from the caller's list.
    pub(crate) command: &'a Command<K>,
    /// Match quality.
    score: f64,
}

/// Filters and ranks a page of commands. Keywords receive 95% of their
/// raw score. Equal scores, including empty-query matches, keep input order.
pub(crate) fn rank_commands<'a, K>(
    commands: &'a [Command<K>],
    query: &str,
) -> Vec<CommandMatch<'a, K>> {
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
