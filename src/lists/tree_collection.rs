//! Tree topology from `packages/core/src/foundation/lists/tree-collection.ts`.
//! Use `create_tree_collection(tree_data_nodes(&items).into_iter().map(|(node, _)| node))`.
//! A Rust result reports cyclic input, and flattened rows borrow the original data.

use crate::collections::Tree;
use gpui::SharedString;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

/// One node, with its parent key and optional branch hint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeCollectionNode {
    /// Unique key.
    pub key: SharedString,
    /// Parent key, absent at the top level.
    pub parent: Option<SharedString>,
    /// Whether the node can have children, even before they load.
    pub branch: bool,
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

/// A node's one-based sibling position and sibling count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreePosition {
    /// One-based index, or zero for an unknown key.
    pub index: usize,
    /// Number of siblings, including this node.
    pub size: usize,
}

/// Tree topology, with siblings in input order.
#[derive(Clone, Debug)]
pub struct TreeCollection {
    pub(super) tree: Tree,
    visible: RefCell<Option<Visible>>,
}

#[derive(Clone, Debug)]
struct Visible {
    expanded: Vec<SharedString>,
    keys: Rc<[SharedString]>,
}

/// Creates a collection. The first occurrence of a key wins.
/// Nodes with missing parents become roots.
///
/// # Errors
///
/// Returns [`TreeCycle`] when the parent links form a cycle.
#[doc(alias = "createTreeCollection")]
pub fn create_tree_collection(
    nodes: impl IntoIterator<Item = TreeCollectionNode>,
) -> Result<TreeCollection, TreeCycle> {
    let tree = Tree::new(nodes)?;
    Ok(TreeCollection {
        tree,
        visible: RefCell::new(None),
    })
}

impl TreeCollection {
    /// Number of nodes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.tree.node_count()
    }

    /// Checks whether the tree knows this key.
    #[must_use]
    pub fn has(&self, key: &SharedString) -> bool {
        self.tree.node(key).is_some()
    }

    /// The parent key, when present.
    #[must_use]
    pub fn parent(&self, key: &SharedString) -> Option<&SharedString> {
        self.tree.parent(key).map(|node| &node.key)
    }

    /// Direct children, or roots when the key is absent.
    #[must_use]
    pub fn children(&self, key: Option<&SharedString>) -> Vec<SharedString> {
        self.tree
            .children(key)
            .map(|node| node.key.clone())
            .collect()
    }

    /// Whether the node has children or has been marked as a branch.
    #[must_use]
    #[doc(alias = "isBranch")]
    pub fn is_branch(&self, key: &SharedString) -> bool {
        self.tree.is_branch(key)
    }

    /// Depth, with roots and unknown keys at level one.
    #[must_use]
    pub fn level(&self, key: &SharedString) -> usize {
        self.tree.level(key).unwrap_or(1)
    }

    /// Place among the node's siblings.
    #[must_use]
    pub fn position(&self, key: &SharedString) -> TreePosition {
        self.tree
            .position(key)
            .map_or_else(TreePosition::default, |(index, size)| TreePosition {
                index,
                size,
            })
    }

    /// Ancestor keys, outermost first.
    #[must_use]
    pub fn ancestors(&self, key: &SharedString) -> Vec<SharedString> {
        let mut keys = Vec::new();
        let mut next = self.parent(key);
        while let Some(parent) = next {
            keys.push(parent.clone());
            next = self.parent(parent);
        }
        keys.reverse();
        keys
    }

    /// All keys below this key in tree order.
    #[must_use]
    pub fn descendants(&self, key: &SharedString) -> Vec<SharedString> {
        self.tree
            .ordered_nodes(Some(key), |_| true)
            .map(|node| node.key.clone())
            .collect()
    }

    /// All keys in tree order.
    #[must_use]
    pub fn keys(&self) -> Vec<SharedString> {
        self.tree
            .ordered_nodes(None, |_| true)
            .map(|node| node.key.clone())
            .collect()
    }

    /// Visible keys with the given branches open. The most recent answer is
    /// shared while the expanded sequence has equal contents.
    #[must_use]
    pub fn visible(&self, expanded: &[SharedString]) -> Rc<[SharedString]> {
        let mut visible = self.visible.borrow_mut();
        if let Some(last) = &*visible
            && last.expanded == expanded
        {
            return last.keys.clone();
        }
        let open: HashSet<_> = expanded.iter().collect();
        let keys: Rc<[_]> = self
            .tree
            .ordered_nodes(None, |key| open.contains(key))
            .map(|node| node.key.clone())
            .collect();
        *visible = Some(Visible {
            expanded: expanded.to_vec(),
            keys: keys.clone(),
        });
        keys
    }
}

/// A value, its label, and optional children.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeItemData {
    /// Unique value.
    pub value: SharedString,
    /// Visible label and typeahead text.
    pub label: SharedString,
    /// An empty list still marks a branch. Absence marks a leaf.
    pub children: Option<Vec<Self>>,
    /// Stops selection, checking and activation. The row can still take focus.
    pub disabled: bool,
    /// Optional link destination.
    pub href: Option<SharedString>,
}

/// Flattens data into collection nodes paired with their original items.
#[must_use]
#[doc(alias = "treeDataNodes")]
pub fn tree_data_nodes(items: &[TreeItemData]) -> Vec<(TreeCollectionNode, &TreeItemData)> {
    fn add<'a>(
        items: &'a [TreeItemData],
        parent: Option<&SharedString>,
        nodes: &mut Vec<(TreeCollectionNode, &'a TreeItemData)>,
    ) {
        for item in items {
            nodes.push((
                TreeCollectionNode {
                    key: item.value.clone(),
                    parent: parent.cloned(),
                    branch: item.children.is_some(),
                },
                item,
            ));
            if let Some(children) = &item.children {
                add(children, Some(&item.value), nodes);
            }
        }
    }
    let mut nodes = Vec::new();
    add(items, None, &mut nodes);
    nodes
}

/// Converts slash-separated paths into folders and files, each in first-seen order.
/// A trailing slash creates a folder, including when it has no children.
#[must_use]
#[doc(alias = "treeFromPaths")]
pub fn tree_from_paths(paths: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<TreeItemData> {
    fn add(items: &mut Vec<TreeItemData>, segments: &[&str], prefix: &str, folder: bool) {
        let Some((segment, rest)) = segments.split_first() else {
            return;
        };
        let value: SharedString = if prefix.is_empty() {
            (*segment).to_owned()
        } else {
            format!("{prefix}/{segment}")
        }
        .into();
        if folder || !rest.is_empty() {
            if !items
                .iter()
                .any(|item| item.value == value && item.children.is_some())
            {
                items.push(TreeItemData {
                    value: value.clone(),
                    label: (*segment).to_owned().into(),
                    children: Some(Vec::new()),
                    ..TreeItemData::default()
                });
            }
            if let Some(children) = items
                .iter_mut()
                .find(|item| item.value == value && item.children.is_some())
                .and_then(|item| item.children.as_mut())
            {
                add(children, rest, &value, folder);
            }
        } else if !items.iter().any(|item| item.value == value) {
            items.push(TreeItemData {
                value,
                label: (*segment).to_owned().into(),
                ..TreeItemData::default()
            });
        }
    }
    fn order(items: &mut [TreeItemData]) {
        items.sort_by_key(|item| item.children.is_none());
        for item in items {
            if let Some(children) = &mut item.children {
                order(children);
            }
        }
    }
    let mut data = Vec::new();
    for path in paths {
        let path = path.as_ref();
        let folder = path.ends_with('/');
        let segments: Vec<_> = path.strip_suffix('/').unwrap_or(path).split('/').collect();
        add(&mut data, &segments, "", folder);
    }
    order(&mut data);
    data
}

/// A visible row for flat or virtualized rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow<'a> {
    /// The original item in the supplied data.
    pub item: &'a TreeItemData,
    /// Parent value, absent for roots.
    pub parent: Option<&'a SharedString>,
    /// One-based depth.
    pub level: usize,
    /// Zero-based visible row index.
    pub index: usize,
}

/// Lists visible data rows in depth-first order.
#[must_use]
#[doc(alias = "visibleTreeRows")]
pub fn visible_tree_rows<'a>(
    items: &'a [TreeItemData],
    expanded: &[SharedString],
) -> Vec<TreeRow<'a>> {
    fn add<'a>(
        items: &'a [TreeItemData],
        parent: Option<&'a SharedString>,
        level: usize,
        open: &HashSet<&SharedString>,
        rows: &mut Vec<TreeRow<'a>>,
    ) {
        for item in items {
            rows.push(TreeRow {
                item,
                parent,
                level,
                index: rows.len(),
            });
            if open.contains(&item.value)
                && let Some(children) = &item.children
            {
                add(children, Some(&item.value), level + 1, open, rows);
            }
        }
    }
    let mut rows = Vec::new();
    add(items, None, 1, &expanded.iter().collect(), &mut rows);
    rows
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;

    fn keys<const N: usize>(values: [&str; N]) -> [SharedString; N] {
        values.map(|value| value.to_owned().into())
    }

    #[test]
    fn list_tree_collection_resolves_topology_and_caches_visibility() {
        let data = tree_from_paths(["src/a.ts", "src/lib/b.ts", "README.md", "docs/"]);
        let nodes = tree_data_nodes(&data);
        let tree = create_tree_collection(nodes.into_iter().map(|(node, _)| node)).unwrap();
        let [src, a, lib, b, docs, readme, unknown] = keys([
            "src",
            "src/a.ts",
            "src/lib",
            "src/lib/b.ts",
            "docs",
            "README.md",
            "?",
        ]);
        assert_eq!(tree.size(), 6);
        assert_eq!(
            tree.children(None),
            [src.clone(), docs.clone(), readme.clone()]
        );
        assert_eq!(tree.children(Some(&src)), [lib.clone(), a.clone()]);
        assert_eq!(tree.parent(&b), Some(&lib));
        assert_eq!(tree.ancestors(&b), [src.clone(), lib.clone()]);
        assert_eq!(tree.descendants(&src), [lib.clone(), b.clone(), a.clone()]);
        assert_eq!(tree.level(&b), 3);
        assert_eq!(tree.position(&lib), TreePosition { index: 1, size: 2 });
        assert!(tree.is_branch(&docs));
        assert!(!tree.is_branch(&readme));
        assert!(!tree.has(&unknown));
        assert!(tree.children(Some(&unknown)).is_empty());
        assert_eq!(tree.position(&unknown), TreePosition::default());
        assert_eq!(tree.level(&unknown), 1);
        assert_eq!(
            tree.keys(),
            [
                src.clone(),
                lib.clone(),
                b.clone(),
                a.clone(),
                docs.clone(),
                readme.clone()
            ]
        );

        assert_eq!(
            &*tree.visible(std::slice::from_ref(&lib)),
            [src.clone(), docs.clone(), readme.clone()]
        );
        let mut expanded = vec![src.clone()];
        let before = tree.visible(&expanded);
        assert_eq!(&*before, [src, lib.clone(), a, docs, readme]);
        assert!(Rc::ptr_eq(&before, &tree.visible(&expanded)));
        expanded.push(lib);
        assert!(tree.visible(&expanded).contains(&b));
    }

    #[test]
    fn list_tree_collection_handles_late_parents_orphans_and_cycles() {
        let [child, parent, orphan, missing] = keys(["child", "parent", "orphan", "missing"]);
        let tree = create_tree_collection([
            TreeCollectionNode {
                key: child.clone(),
                parent: Some(parent.clone()),
                branch: false,
            },
            TreeCollectionNode {
                key: parent.clone(),
                parent: None,
                branch: false,
            },
            TreeCollectionNode {
                key: orphan.clone(),
                parent: Some(missing),
                branch: false,
            },
            TreeCollectionNode {
                key: orphan.clone(),
                parent: Some(parent.clone()),
                branch: true,
            },
        ])
        .unwrap();
        assert_eq!(tree.children(None), [parent.clone(), orphan.clone()]);
        assert_eq!(tree.children(Some(&parent)), std::slice::from_ref(&child));
        assert_eq!(tree.parent(&orphan), None);
        assert!(!tree.is_branch(&orphan));
        assert_eq!(
            create_tree_collection([TreeCollectionNode {
                key: child.clone(),
                parent: Some(child.clone()),
                branch: true,
            }])
            .unwrap_err(),
            TreeCycle
        );
        assert_eq!(
            create_tree_collection([
                TreeCollectionNode {
                    key: child.clone(),
                    parent: Some(parent.clone()),
                    branch: false,
                },
                TreeCollectionNode {
                    key: parent,
                    parent: Some(child),
                    branch: false,
                },
            ])
            .unwrap_err(),
            TreeCycle
        );
    }

    #[test]
    fn list_tree_data_preserves_items_in_flattened_rows() {
        let data = tree_from_paths(["a/a1", "b/", "c"]);
        let rows = visible_tree_rows(&data, &keys(["a"]));
        let shape: Vec<_> = rows
            .iter()
            .map(|row| {
                (
                    row.item.value.as_ref(),
                    row.parent.map(AsRef::<str>::as_ref),
                    row.level,
                    row.index,
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                ("a", None, 1, 0),
                ("a/a1", Some("a"), 2, 1),
                ("b", None, 1, 2),
                ("c", None, 1, 3)
            ]
        );
        assert!(std::ptr::eq(rows[0].item, &data[0]));
        let nodes = tree_data_nodes(&data);
        assert_eq!(
            nodes
                .iter()
                .map(|(node, _)| node.branch)
                .collect::<Vec<_>>(),
            [true, false, true, false]
        );
    }

    #[test]
    fn list_tree_paths_keep_order_labels_and_empty_folders() {
        let items = tree_from_paths([
            "README.md",
            "src/index.ts",
            "src/lib/util.ts",
            "docs/",
            "src/app.ts",
        ]);
        assert_eq!(
            items
                .iter()
                .map(|item| item.value.as_ref())
                .collect::<Vec<_>>(),
            ["src", "docs", "README.md"]
        );
        assert_eq!(items[0].label.as_ref(), "src");
        let children = items[0].children.as_ref().unwrap();
        assert_eq!(
            children
                .iter()
                .map(|item| item.value.as_ref())
                .collect::<Vec<_>>(),
            ["src/lib", "src/index.ts", "src/app.ts"]
        );
        let util = &children[0].children.as_ref().unwrap()[0];
        assert_eq!(util.label.as_ref(), "util.ts");
        assert_eq!(util.value.as_ref(), "src/lib/util.ts");
        assert_eq!(items[1].children.as_deref(), Some(&[][..]));
        assert_eq!(tree_from_paths(["a.ts", "a.ts"]).len(), 1);
    }
}
