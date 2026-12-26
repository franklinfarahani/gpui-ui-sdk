//! Tree checking from `packages/core/src/foundation/lists/tree-checked.ts`.
//! Call `tree_checked_states(&tree, &value, TreeCheckStrategy::Leaf)`.
//! Rust represents the boolean-or-indeterminate state as an enum.

use super::TreeCollection;
use crate::forms::CheckedState;
use gpui::SharedString;
use std::collections::HashSet;

/// Controls how checks cascade and which keys a checked value contains.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TreeCheckStrategy {
    /// Checked nodes with no known children.
    #[default]
    #[doc(alias = "leaf")]
    Leaf,
    /// Every fully checked node.
    #[doc(alias = "branch")]
    Branch,
    /// Outermost fully checked nodes.
    #[doc(alias = "trunk")]
    Trunk,
    /// Each node has its own check state.
    #[doc(alias = "independent")]
    Independent,
}

/// A tree node's checkbox state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeCheckedState {
    /// Every leaf is checked, or the node is independently checked.
    Checked,
    /// No leaf is checked, or the node is independently unchecked.
    Unchecked,
    /// Some of the branch is checked.
    Indeterminate,
}

/// Resolves checkbox states in one pass and returns a lookup by key.
#[doc(alias = "treeCheckedStates")]
pub fn tree_checked_states(
    tree: &TreeCollection,
    value: &[SharedString],
    strategy: TreeCheckStrategy,
) -> impl Fn(&SharedString) -> TreeCheckedState + use<> {
    let independent: HashSet<_> = if strategy == TreeCheckStrategy::Independent {
        value.iter().cloned().collect()
    } else {
        HashSet::new()
    };
    let states = tree.tree.checked_states(value, strategy);
    move |key| match states.get(key) {
        Some(CheckedState::Checked) => TreeCheckedState::Checked,
        Some(CheckedState::Indeterminate) => TreeCheckedState::Indeterminate,
        None if independent.contains(key) => TreeCheckedState::Checked,
        _ => TreeCheckedState::Unchecked,
    }
}

/// Toggles a node. The predicate can refuse individual nodes, including
/// branches whose descendants should keep their state.
#[must_use]
#[doc(alias = "toggleTreeChecked")]
pub fn toggle_tree_checked(
    tree: &TreeCollection,
    value: &[SharedString],
    key: &SharedString,
    strategy: TreeCheckStrategy,
    checkable: Option<&dyn Fn(&SharedString) -> bool>,
) -> Vec<SharedString> {
    tree.tree.toggle_checked_where(value, key, strategy, |key| {
        checkable.is_none_or(|checkable| checkable(key))
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::super::{TreeCollectionNode, create_tree_collection};
    use super::*;
    use TreeCheckStrategy::{Branch, Independent, Leaf, Trunk};
    use TreeCheckedState::{Checked, Indeterminate, Unchecked};

    fn keys<const N: usize>(values: [&str; N]) -> [SharedString; N] {
        values.map(|value| value.to_owned().into())
    }

    fn fixture() -> TreeCollection {
        create_tree_collection(
            [
                ("fruit", None),
                ("apple", Some("fruit")),
                ("berries", Some("fruit")),
                ("straw", Some("berries")),
                ("blue", Some("berries")),
                ("lemon", Some("fruit")),
                ("veg", None),
                ("carrot", Some("veg")),
                ("nuts", None),
            ]
            .map(|(key, parent)| TreeCollectionNode {
                key: key.into(),
                parent: parent.map(Into::into),
                branch: key == "nuts",
            }),
        )
        .unwrap()
    }

    #[test]
    fn list_tree_checked_states_handle_branches_leaves_and_independent_checks() {
        let tree = fixture();
        let [fruit, apple, berries, lemon, veg, nuts] =
            keys(["fruit", "apple", "berries", "lemon", "veg", "nuts"]);
        let state = tree_checked_states(&tree, &keys(["straw", "blue", "apple"]), Leaf);
        assert_eq!(state(&berries), Checked);
        assert_eq!(state(&fruit), Indeterminate);
        assert_eq!(state(&lemon), Unchecked);
        assert_eq!(state(&veg), Unchecked);
        let state = tree_checked_states(&tree, std::slice::from_ref(&fruit), Leaf);
        for key in keys(["fruit", "apple", "berries", "straw", "blue", "lemon"]) {
            assert_eq!(state(&key), Checked);
        }
        let state = tree_checked_states(&tree, std::slice::from_ref(&fruit), Independent);
        assert_eq!(state(&fruit), Checked);
        assert_eq!(state(&apple), Unchecked);
        let state = tree_checked_states(&tree, std::slice::from_ref(&nuts), Leaf);
        assert_eq!(state(&nuts), Checked);
    }

    #[test]
    fn list_tree_toggle_reports_checked_values_per_strategy() {
        let tree = fixture();
        let [fruit, apple, berries, lemon] = keys(["fruit", "apple", "berries", "lemon"]);
        assert_eq!(
            toggle_tree_checked(&tree, &[], &berries, Leaf, None),
            keys(["straw", "blue"])
        );
        assert_eq!(
            toggle_tree_checked(&tree, &[], &berries, Branch, None),
            keys(["berries", "straw", "blue"])
        );
        assert_eq!(
            toggle_tree_checked(&tree, &[], &berries, Trunk, None),
            keys(["berries"])
        );
        assert_eq!(
            toggle_tree_checked(&tree, &[apple.clone(), berries], &lemon, Trunk, None),
            keys(["fruit"])
        );
        assert_eq!(
            toggle_tree_checked(&tree, &keys(["apple", "carrot"]), &fruit, Leaf, None),
            keys(["apple", "straw", "blue", "lemon", "carrot"])
        );
        assert!(toggle_tree_checked(&tree, &keys(["fruit"]), &fruit, Leaf, None).is_empty());
        assert_eq!(
            toggle_tree_checked(&tree, &keys(["fruit"]), &apple, Independent, None),
            keys(["fruit", "apple"])
        );
        assert_eq!(
            toggle_tree_checked(&tree, &keys(["fruit", "apple"]), &fruit, Independent, None),
            keys(["apple"])
        );
    }

    #[test]
    fn list_tree_toggle_refused_branches_shield_descendants() {
        let tree = fixture();
        let [fruit, berries] = keys(["fruit", "berries"]);
        let refused = |key: &SharedString| !matches!(key.as_ref(), "berries" | "lemon");
        assert_eq!(
            toggle_tree_checked(&tree, &keys(["lemon"]), &fruit, Leaf, Some(&refused)),
            keys(["apple", "lemon"])
        );
        assert!(toggle_tree_checked(&tree, &[], &berries, Leaf, Some(&refused)).is_empty());

        let refuse_lemon = |key: &SharedString| key.as_ref() != "lemon";
        let value = toggle_tree_checked(&tree, &[], &fruit, Leaf, Some(&refuse_lemon));
        assert_eq!(value, keys(["apple", "straw", "blue"]));
        assert_eq!(
            tree_checked_states(&tree, &value, Leaf)(&fruit),
            Indeterminate
        );
        assert!(toggle_tree_checked(&tree, &value, &fruit, Leaf, Some(&refuse_lemon)).is_empty());
    }
}
