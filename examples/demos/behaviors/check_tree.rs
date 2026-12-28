// Adapted from UI SDK's tree-checkboxes and tree-check-strategies examples (Apache-2.0).
use crate::shared::styles;
use gpui::{Context, Render, Role, SharedString, Toggled, Window, div, prelude::*, px};
use gpui_ui_sdk::lists::{
    TreeCheckStrategy, TreeCheckedState, TreeCollection, TreeItemData, create_tree_collection,
    toggle_tree_checked, tree_checked_states, tree_data_nodes,
};

pub(crate) fn item(key: &'static str) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: key.rsplit('/').next().unwrap().into(),
        ..Default::default()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Example {
    Files,
    Backup,
}

pub(crate) struct CheckTree {
    example: Example,
    rows: Vec<(SharedString, SharedString, bool)>,
    tree: TreeCollection,
    strategies: &'static [TreeCheckStrategy],
    strategy: TreeCheckStrategy,
    checked: Vec<SharedString>,
    on_change: fn(String),
}

impl CheckTree {
    pub(crate) fn new(example: Example, items: &[TreeItemData], on_change: fn(String)) -> Self {
        use TreeCheckStrategy::{Branch, Independent, Leaf, Trunk};
        let strategies: &[_] = match example {
            Example::Files => &[Leaf, Trunk],
            Example::Backup => &[Leaf, Trunk, Branch, Independent],
        };
        let nodes = tree_data_nodes(items);
        let tree = create_tree_collection(nodes.iter().map(|(node, _)| node.clone())).unwrap();
        let rows = nodes
            .into_iter()
            .map(|(node, item)| (node.key, item.label.clone(), item.disabled))
            .collect();
        Self {
            example,
            rows,
            tree,
            strategies,
            strategy: Leaf,
            checked: vec![],
            on_change,
        }
    }

    fn toggle(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        let checkable = |key: &SharedString| {
            !self
                .rows
                .iter()
                .any(|(value, _, disabled)| value == key && *disabled)
        };
        self.checked = toggle_tree_checked(
            &self.tree,
            &self.checked,
            key,
            self.strategy,
            Some(&checkable),
        );
        let value = if self.checked.is_empty() {
            "none".to_owned()
        } else {
            self.checked
                .iter()
                .map(SharedString::as_ref)
                .collect::<Vec<_>>()
                .join(", ")
        };
        (self.on_change)(value);
        cx.notify();
    }

    fn picker(&self, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let compact = window.viewport_size().width < px(314.);
        styles::row()
            .id("strategy")
            .role(Role::RadioGroup)
            .aria_label("Strategy")
            .gap_0()
            .children(
                self.strategies
                    .iter()
                    .enumerate()
                    .map(|(index, &strategy)| {
                        let selected = self.strategy == strategy;
                        let label = match strategy {
                            TreeCheckStrategy::Leaf => "Leaf",
                            TreeCheckStrategy::Trunk => "Trunk",
                            TreeCheckStrategy::Branch => "Branch",
                            TreeCheckStrategy::Independent => "Independent",
                        };
                        styles::row()
                            .id(label)
                            .debug_selector(move || format!("strategy-{}", label.to_lowercase()))
                            .role(Role::RadioButton)
                            .aria_label(label)
                            .aria_toggled(selected.into())
                            .focusable()
                            .tab_stop(true)
                            .h(px(30.))
                            .px(px(if compact { 5. } else { 10. }))
                            .text_size(px(if compact { 12. } else { 13. }))
                            .border_1()
                            .border_color(colors.line)
                            .bg(colors.surface_1)
                            .when_else(index == 0, |row| row.rounded_l_md(), |row| row.ml(px(-1.)))
                            .when(index + 1 == self.strategies.len(), |row| row.rounded_r_md())
                            .when_else(
                                selected,
                                |row| {
                                    row.bg(colors.ink)
                                        .text_color(colors.paper)
                                        .border_color(colors.ink)
                                },
                                |row| row.hover(move |s| s.bg(colors.tint)),
                            )
                            .focus_visible(styles::search_focus)
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.strategy = strategy;
                                cx.notify();
                            }))
                    }),
            )
    }
}

impl Render for CheckTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let checked = tree_checked_states(&self.tree, &self.checked, self.strategy);
        let (label, core) = match self.example {
            Example::Files => ("Files", true),
            Example::Backup => ("Backup", false),
        };
        let rows = self.rows.iter().map(|(key, label, disabled)| {
            let key = key.clone();
            let selector = format!("check-{key}");
            let toggled = match checked(&key) {
                TreeCheckedState::Checked => Toggled::True,
                TreeCheckedState::Unchecked => Toggled::False,
                TreeCheckedState::Indeterminate => Toggled::Mixed,
            };
            let filled = toggled == Toggled::True || (core && toggled == Toggled::Mixed);
            let indent = (self.tree.level(&key) - 1) as f32 * 20.;
            styles::row()
                .id(key.clone())
                .debug_selector(move || selector)
                .role(Role::CheckBox)
                .aria_label(label.clone())
                .aria_toggled(toggled)
                .focusable()
                .tab_stop(true)
                .h(px(32.))
                .pl(px(indent + if core { 9. } else { 7. }))
                .rounded_md()
                .border_1()
                .border_color(gpui::transparent_black())
                .when_else(
                    *disabled,
                    |row| {
                        row.text_color(colors.muted)
                            .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                    },
                    |row| row.hover(move |s| s.bg(colors.tint)),
                )
                .focus_visible(move |s| s.border_color(colors.ink))
                .child(
                    div()
                        .size(px(16.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .border_1()
                        .border_color(colors.ink)
                        .when(filled, |tick| tick.bg(colors.ink).text_color(colors.paper))
                        .when(toggled == Toggled::True, |tick| {
                            tick.child(styles::check_icon())
                        })
                        .when(toggled == Toggled::Mixed, |tick| {
                            tick.child(styles::minus_icon())
                        }),
                )
                .child(label.clone())
                .on_click(cx.listener(move |this, _, _, cx| this.toggle(&key, cx)))
        });
        styles::stack()
            .id("check-tree")
            .debug_selector(|| "tree-behavior-demo".into())
            .child(self.picker(window, cx))
            .child(
                super::tree_list::panel()
                    .id("checks")
                    .role(Role::Group)
                    .aria_label(label)
                    .when(core, |panel| panel.gap(px(2.)))
                    .children(rows),
            )
    }
}
