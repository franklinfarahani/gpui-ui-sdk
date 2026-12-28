// Adapted from UI SDK's tree-check-backup example (Apache-2.0).
use super::{spatial_examples, tree_list::file_icon};
use crate::shared::{log, styles};
use gpui::{
    App, ClickEvent, Context, FontWeight, KeyDownEvent, Render, Role, SharedString, Subscription,
    Toggled, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    focus::{RovingFocus, RovingFocusItem, create_roving_focus},
    kernel::{Parts, commit},
    lists::{
        TreeCheckStrategy, TreeCheckedState, TreeCollection, create_tree_collection,
        toggle_tree_checked, tree_checked_states, tree_data_nodes, tree_from_paths,
    },
};
use std::{collections::HashMap, rc::Rc};

const FOLDERS: &[(&str, u32)] = &[
    ("documents/work/reports", 14),
    ("documents/work/slides", 26),
    ("documents/taxes", 3),
    ("documents/letters", 1),
    ("photos/2023", 248),
    ("photos/2024", 312),
    ("photos/screenshots", 19),
    ("music", 125),
    ("downloads", 87),
];

fn size(tenths: u32) -> String {
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

struct BackupPlan {
    tree: TreeCollection,
    sizes: HashMap<SharedString, u32>,
    folders: Vec<SharedString>,
    expanded: Vec<SharedString>,
    roving: RovingFocus<()>,
    parts: Parts,
    bindings: HashMap<SharedString, Subscription>,
}

impl BackupPlan {
    fn expand(&mut self, key: &SharedString) {
        if let Some(i) = self.expanded.iter().position(|item| item == key) {
            self.expanded.remove(i);
        } else {
            self.expanded.push(key.clone());
        }
    }

    fn check(&mut self, key: &SharedString) {
        self.folders = toggle_tree_checked(
            &self.tree,
            &self.folders,
            key,
            TreeCheckStrategy::Trunk,
            None,
        );
    }

    fn keydown(
        &mut self,
        item: &RovingFocusItem<()>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() {
            return;
        }
        let key = &item.key;
        let open = self.expanded.contains(key);
        match event.keystroke.key.as_str() {
            "space" | "enter" => self.check(key),
            "right" if open => {
                self.roving
                    .focus(self.tree.children(Some(key)).into_iter().next(), window, cx)
            }
            "right" if self.tree.is_branch(key) => self.expand(key),
            "left" if open => self.expand(key),
            "left" if self.tree.parent(key).is_some() => {
                self.roving
                    .focus(self.tree.parent(key).cloned(), window, cx)
            }
            _ if self
                .roving
                .keydown(event, item.el.focus(), false, window, cx)
                .is_some() => {}
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn row(
        &self,
        item: RovingFocusItem<()>,
        checked: TreeCheckedState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let key = item.key.clone();
        let selector = format!("backup-{key}");
        let arrow = format!("arrow-{key}");
        let toggle = key.clone();
        let branch = self.tree.is_branch(&key);
        let open = self.expanded.contains(&key);
        let level = self.tree.level(&key);
        let position = self.tree.position(&key);
        let mut label = key.rsplit('/').next().unwrap().to_owned();
        if let Some(first) = label.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let toggled = match checked {
            TreeCheckedState::Checked => Toggled::True,
            TreeCheckedState::Indeterminate => Toggled::Mixed,
            TreeCheckedState::Unchecked => Toggled::False,
        };
        let tab = self.roving.tab_index(&item) == 0;
        let amount = size(self.sizes[&key]);
        styles::row()
            .id(key.clone())
            .debug_selector(move || selector)
            .role(Role::TreeItem)
            .aria_label(label.clone())
            .aria_level(level)
            .aria_position_in_set(position.index)
            .aria_size_of_set(position.size)
            .aria_toggled(toggled)
            .when(branch, |row| row.aria_expanded(open))
            .track_focus(&item.el.focus().clone().tab_stop(tab))
            .tab_stop(tab)
            .flex_none()
            .h(px(32.))
            .pl(px(7. + (level - 1) as f32 * 24.))
            .pr_3()
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded_md()
            .hover(move |s| s.bg(colors.tint))
            .focus_visible(move |s| s.border_color(colors.ink))
            .child(
                div()
                    .id("arrow")
                    .flex_none()
                    .size(px(16.))
                    .text_color(colors.muted)
                    .when(branch, |arrow_box| {
                        arrow_box
                            .debug_selector(move || arrow)
                            .hover(move |s| s.text_color(colors.ink))
                            .child(styles::Icon(
                                if open { "M6 9l6 6 6-6" } else { "M9 6l6 6-6 6" },
                                16.,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.expand(&toggle);
                                cx.stop_propagation();
                                cx.notify();
                            }))
                    }),
            )
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_1)
                    .when(toggled != Toggled::False, |tick| {
                        tick.bg(colors.ink)
                            .border_color(colors.ink)
                            .text_color(colors.paper)
                            .child(if toggled == Toggled::Mixed {
                                styles::minus_icon()
                            } else {
                                styles::check_icon()
                            })
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(colors.muted)
                    .child(file_icon(true)),
            )
            .child(div().min_w_0().truncate().child(label))
            .child(
                styles::hint()
                    .id("size")
                    .role(Role::Label)
                    .aria_label(amount.clone())
                    .flex_none()
                    .ml_auto()
                    .child(amount),
            )
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.keydown(&item, event, window, cx)),
            )
            .on_click(cx.listener(move |this, event, _, cx| {
                if !matches!(event, ClickEvent::Keyboard(_)) {
                    this.check(&key);
                    cx.notify();
                }
            }))
    }

    fn summary(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let total = size(self.folders.iter().map(|key| self.sizes[key]).sum());
        let count = match self.folders.len() {
            0 => "Nothing selected".to_owned(),
            1 => "In 1 folder".to_owned(),
            n => format!("In {n} folders"),
        };
        styles::row()
            .justify_between()
            .gap_3()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(styles::colors().line_faint)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("total")
                            .role(Role::Label)
                            .aria_label(total.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_base()
                            .child(total),
                    )
                    .child(
                        styles::hint()
                            .id("count")
                            .role(Role::Label)
                            .aria_label(count.clone())
                            .child(count),
                    ),
            )
            .child(
                div()
                    .id("start")
                    .debug_selector(|| "back-up-now".into())
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Back Up Now")
                            .disabled(self.folders.is_empty())
                            .child("Back Up Now")
                            .on_click(cx.listener(|this, _, _, _| {
                                let values = this
                                    .folders
                                    .iter()
                                    .map(SharedString::as_ref)
                                    .collect::<Vec<_>>();
                                log(format!("Backing up {}", values.join(", ")));
                            })),
                    ),
            )
    }
}

impl Render for BackupPlan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.tree.visible(&self.expanded);
        self.parts.begin_frame();
        self.bindings.retain(|key, _| shown.contains(key));
        for key in shown.iter() {
            let part = self.parts.join("folder", key, cx.entity_id(), cx);
            self.bindings.entry(key.clone()).or_insert_with(|| {
                commit(&part, Rc::new(()));
                self.roving.bind(part, window, cx)
            });
        }
        self.roving.check();
        let checked = tree_checked_states(&self.tree, &self.folders, TreeCheckStrategy::Trunk);
        let tree = styles::stack()
            .id("folders")
            .role(Role::Tree)
            .aria_label("Folders to back up")
            .gap(px(1.))
            .p(px(5.))
            .children(self.roving.items().into_iter().map(|item| {
                let state = checked(&item.key);
                self.row(item, state, cx)
            }));
        styles::stack()
            .id("backup-plan")
            .debug_selector(|| "tree-behavior-demo".into())
            .gap_0()
            .rounded_lg()
            .bg(styles::colors().surface_1)
            .shadow_sm()
            .child(tree)
            .child(self.summary(cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let items = tree_from_paths(FOLDERS.iter().map(|(key, _)| *key));
        let tree =
            create_tree_collection(tree_data_nodes(&items).into_iter().map(|(node, _)| node))
                .unwrap();
        let mut sizes: HashMap<SharedString, u32> = FOLDERS
            .iter()
            .map(|&(key, size)| (key.into(), size))
            .collect();
        for key in tree.keys().into_iter().filter(|key| tree.is_branch(key)) {
            let total = tree
                .descendants(&key)
                .iter()
                .filter(|child| !tree.is_branch(child))
                .map(|child| sizes[child])
                .sum();
            sizes.insert(key, total);
        }
        BackupPlan {
            tree,
            sizes,
            folders: vec!["documents".into(), "photos/2024".into()],
            expanded: vec!["photos".into()],
            roving: create_roving_focus(spatial_examples::options("folder")),
            parts: Parts::default(),
            bindings: HashMap::new(),
        }
    })
}
