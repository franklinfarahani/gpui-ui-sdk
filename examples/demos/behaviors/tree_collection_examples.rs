use crate::shared::{log, styles};
use gpui::{App, Context, Entity, FocusHandle, Render, SharedString, Window, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    forms::CheckedState,
    lists::{
        TreeCheckStrategy, TreeCheckedState, TreeCollection, TreeCollectionNode,
        create_tree_collection, toggle_tree_checked, tree_checked_states,
    },
};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Access,
    Backup,
    Filters,
    Strategies,
}

type Row = (&'static str, Option<&'static str>, &'static str);

impl Example {
    fn rows(self) -> &'static [Row] {
        match self {
            Self::Access => &[
                ("pages", None, "Pages"),
                ("view", Some("pages"), "View pages"),
                ("edit", Some("pages"), "Edit pages"),
                ("publish", Some("pages"), "Publish pages"),
                ("delete", Some("pages"), "Delete pages"),
                ("members", None, "Members"),
                ("see", Some("members"), "See members"),
                ("invite", Some("members"), "Invite members"),
                ("remove", Some("members"), "Remove members"),
                ("billing", None, "Billing"),
                ("invoices", Some("billing"), "View invoices"),
                ("plan", Some("billing"), "Change plan"),
            ],
            Self::Backup => &[
                ("documents", None, "Documents"),
                ("work", Some("documents"), "Work"),
                ("reports", Some("work"), "Reports"),
                ("slides", Some("work"), "Slides"),
                ("taxes", Some("documents"), "Taxes"),
                ("letters", Some("documents"), "Letters"),
                ("photos", None, "Photos"),
                ("2023", Some("photos"), "2023"),
                ("2024", Some("photos"), "2024"),
                ("screens", Some("photos"), "Screenshots"),
                ("music", None, "Music"),
                ("downloads", None, "Downloads"),
            ],
            Self::Filters => &[
                ("clothing", None, "Clothing"),
                ("tops", Some("clothing"), "Tops"),
                ("jackets", Some("clothing"), "Jackets"),
                ("shoes", None, "Shoes"),
                ("sneakers", Some("shoes"), "Sneakers"),
                ("boots", Some("shoes"), "Boots"),
                ("bags", None, "Bags"),
                ("backpacks", Some("bags"), "Backpacks"),
                ("totes", Some("bags"), "Totes"),
            ],
            Self::Strategies => &[
                ("photos", None, "Photos"),
                ("beach", Some("photos"), "beach.jpg"),
                ("city", Some("photos"), "city.jpg"),
                ("locked", Some("photos"), "locked.jpg"),
                ("notes", None, "notes.txt"),
            ],
        }
    }
}

struct Browser {
    mode: Example,
    tree: TreeCollection,
    names: HashMap<SharedString, SharedString>,
    focus: HashMap<SharedString, FocusHandle>,
    expanded: Vec<SharedString>,
    checked: Vec<SharedString>,
    selected: Option<SharedString>,
    stop: Option<SharedString>,
    strategy: TreeCheckStrategy,
}

fn load(mode: Example) -> (TreeCollection, HashMap<SharedString, SharedString>) {
    let (nodes, names): (Vec<TreeCollectionNode>, HashMap<SharedString, SharedString>) = mode
        .rows()
        .iter()
        .map(|&(key, parent, label)| {
            (
                TreeCollectionNode {
                    key: key.into(),
                    parent: parent.map(Into::into),
                    branch: false,
                },
                (key.into(), label.into()),
            )
        })
        .unzip();
    (
        create_tree_collection(nodes).expect("example rows have no cycles"),
        names,
    )
}

impl Browser {
    fn label(&self, key: &SharedString) -> &SharedString {
        &self.names[key]
    }

    fn locked(&self, key: &str) -> bool {
        matches!(
            (self.mode, key),
            (Example::Access, "view") | (Example::Strategies, "locked")
        )
    }

    fn toggle(&mut self, key: &SharedString) {
        if let Some(index) = self.expanded.iter().position(|old| old == key) {
            self.expanded.remove(index);
        } else {
            self.expanded.push(key.clone());
        }
    }

    fn check(&mut self, key: &SharedString) {
        self.checked = toggle_tree_checked(
            &self.tree,
            &self.checked,
            key,
            self.strategy,
            Some(&|key| !self.locked(key.as_ref())),
        );
        log(format!("{:?}", self.checked));
    }

    fn activate(&mut self, key: &SharedString) {
        if self.locked(key.as_ref()) {
            return;
        }
        if self.tree.is_branch(key) {
            self.toggle(key);
        } else {
            self.selected = Some(key.clone());
            log(format!("Picked {key}"));
        }
    }

    fn key(
        &mut self,
        key: &SharedString,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.tree.visible(&self.expanded);
        let current = shown.iter().position(|at| at == key).unwrap_or(0);
        let mut next = None;
        match event.keystroke.key.as_str() {
            "down" => next = shown.get(current + 1),
            "up" if current > 0 => next = shown.get(current - 1),
            "home" => next = shown.first(),
            "end" => next = shown.last(),
            "right" if self.tree.is_branch(key) => {
                if self.expanded.contains(key) {
                    next = shown.get(current + 1);
                } else {
                    self.toggle(key);
                }
            }
            "left" => {
                if self.expanded.contains(key) {
                    self.toggle(key);
                } else {
                    next = self.tree.parent(key);
                }
            }
            "space" => self.check(key),
            "enter" => self.activate(key),
            text if text.len() == 1 && !event.keystroke.modifiers.modified() => {
                next = (1..=shown.len())
                    .map(|offset| &shown[(current + offset) % shown.len()])
                    .find(|candidate| self.label(candidate).to_lowercase().starts_with(text));
            }
            _ => return,
        }
        if let Some(next) = next {
            self.stop = Some(next.clone());
            if let Some(handle) = self.focus.get(next) {
                handle.focus(window, cx);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Browser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let mode = self.mode;
        let mut shell = styles::stack()
            .id("tree-behavior-demo")
            .debug_selector(|| "tree-behavior-demo".to_owned());
        if mode == Example::Strategies {
            shell = shell.child(
                styles::row().children(
                    [
                        ("Leaf", TreeCheckStrategy::Leaf),
                        ("Branch", TreeCheckStrategy::Branch),
                        ("Trunk", TreeCheckStrategy::Trunk),
                        ("Independent", TreeCheckStrategy::Independent),
                    ]
                    .map(|(label, strategy)| {
                        styles::button(Button::new(), self.strategy == strategy)
                            .aria_label(label)
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.strategy = strategy;
                                log(format!("{strategy:?}: {:?}", this.checked));
                                cx.notify();
                            }))
                    }),
                ),
            );
        }
        let states = tree_checked_states(&self.tree, &self.checked, self.strategy);
        let shown = self.tree.visible(&self.expanded);
        let focused = self
            .stop
            .as_ref()
            .filter(|key| shown.contains(key))
            .or_else(|| shown.first())
            .cloned();
        let mut tree = styles::stack()
            .id("collection-tree")
            .role(gpui::Role::Tree)
            .aria_label("Collection")
            .max_h(px(270.))
            .overflow_y_scroll();
        for key in shown.iter() {
            let name = self.label(key).clone();
            let depth = self.tree.level(key).saturating_sub(1);
            let branch = self.tree.is_branch(key);
            let expanded = self.expanded.contains(key);
            let locked = self.locked(key.as_ref());
            let focus = self
                .focus
                .entry(key.clone())
                .or_insert_with(|| cx.focus_handle())
                .clone();
            let tab = focused.as_ref() == Some(key) && mode == Example::Backup;
            let hit = key.clone();
            let press = key.clone();
            let selected = self.selected.as_ref() == Some(key);
            let mut row = styles::row()
                .id(key.clone())
                .role(gpui::Role::TreeItem)
                .aria_label(name.clone())
                .aria_selected(selected)
                .when(branch, |row| row.aria_expanded(expanded))
                .when(locked, |row| row.opacity(0.55))
                .when(selected, |row| row.bg(colors.surface_2))
                .ml(px(depth as f32 * 14.))
                .track_focus(&focus.clone().tab_stop(tab))
                .tab_stop(tab)
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if focus.is_focused(window) {
                        this.key(&press, event, window, cx);
                    }
                }));
            let status = match states(key) {
                TreeCheckedState::Checked => CheckedState::Checked,
                TreeCheckedState::Unchecked => CheckedState::Unchecked,
                TreeCheckedState::Indeterminate => CheckedState::Indeterminate,
            };
            let owner = cx.weak_entity();
            let check = key.clone();
            row = row.child(
                Checkbox::new()
                    .checked(status)
                    .disabled(locked)
                    .aria_label(name.clone())
                    .map(styles::checkbox)
                    .child(
                        CheckboxIndicator::new()
                            .map(styles::checkbox_indicator)
                            .child(styles::check_icon()),
                    )
                    .on_checked_change(move |_, _, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.check(&check);
                            cx.notify();
                        });
                    }),
            );
            row = row.child(name.clone()).when(branch, |row| {
                let control = format!("{} {name}", if expanded { "⌄" } else { "›" });
                row.child(
                    styles::button(Button::new(), false)
                        .aria_label(control)
                        .disabled(locked)
                        .child(if expanded { "−" } else { "+" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.stop = Some(hit.clone());
                            this.activate(&hit);
                            cx.stop_propagation();
                            cx.notify();
                        })),
                )
            });
            tree = tree.child(row);
        }
        shell = shell.child(tree);
        if mode == Example::Backup {
            shell = shell.child(
                styles::button(Button::new(), false)
                    .aria_label("Back Up Now")
                    .child("Back Up Now")
                    .on_click(
                        cx.listener(|this, _, _, _| log(format!("Backing up {:?}", this.checked))),
                    ),
            );
        }
        if mode == Example::Filters {
            shell = shell.child(styles::row().flex_wrap().children(
                self.checked.iter().cloned().map(|key| {
                    let label = self.label(&key).clone();
                    styles::button(Button::new(), false)
                        .aria_label(format!("Remove {label}"))
                        .child(format!("{label} ×"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.check(&key);
                            cx.notify();
                        }))
                }),
            ));
        }
        shell
    }
}

pub(crate) fn open(mode: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let (tree, names) = load(mode);
        let expanded = match mode {
            Example::Access | Example::Filters | Example::Strategies => tree.keys(),
            Example::Backup => Vec::new(),
        };
        let checked = match mode {
            Example::Access => vec!["view".into()],
            Example::Backup => vec!["reports".into(), "2023".into()],
            Example::Filters => vec!["tops".into()],
            _ => Vec::new(),
        };
        Browser {
            mode,
            tree,
            names,
            focus: HashMap::new(),
            expanded,
            checked,
            selected: None,
            stop: None,
            strategy: if mode == Example::Filters {
                TreeCheckStrategy::Trunk
            } else {
                TreeCheckStrategy::Leaf
            },
        }
    })
}
