use crate::shared::{log, styles};
use gpui::{App, Context, Entity, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    field::{Field, FieldLabel},
    forms::CheckedState,
    input::Textarea,
    lists::{
        TreeCheckStrategy, TreeCheckedState, TreeCollection, TreeCollectionNode,
        create_tree_collection, toggle_tree_checked, tree_checked_states, tree_data_nodes,
        tree_from_paths,
    },
};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Explorer,
    Outline,
    Expand,
    Paths,
    Flat,
    Nav,
    Replies,
    Access,
    Backup,
    Filters,
    Strategies,
}

type Row = (&'static str, Option<&'static str>, &'static str);

impl Example {
    fn checking(self) -> bool {
        matches!(
            self,
            Self::Access | Self::Backup | Self::Filters | Self::Strategies
        )
    }

    fn rows(self) -> &'static [Row] {
        match self {
            Self::Outline => &[
                ("basics", None, "Basics"),
                ("setup", Some("basics"), "Setup"),
                ("hello", Some("basics"), "Hello world"),
                ("layout", None, "Layout"),
                ("grids", Some("layout"), "Grids"),
                ("extras", None, "Extras"),
            ],
            Self::Expand => &[
                ("src", None, "src"),
                ("src/lib", Some("src"), "lib"),
                ("src/lib/date.ts", Some("src/lib"), "date.ts"),
                ("src/lib/math.ts", Some("src/lib"), "math.ts"),
                ("src/index.ts", Some("src"), "index.ts"),
                ("docs", None, "docs"),
                ("docs/intro.md", Some("docs"), "intro.md"),
                ("README.md", None, "README.md"),
            ],
            Self::Flat => &[
                ("start", None, "Getting started"),
                ("install", Some("start"), "Install"),
                ("old", Some("start"), "Old setup"),
                ("guides", None, "Guides"),
                ("theming", Some("guides"), "Theming"),
                ("faq", None, "FAQ"),
            ],
            Self::Nav => &[
                ("start", None, "Getting Started"),
                ("intro", Some("start"), "Introduction"),
                ("install", Some("start"), "Installation"),
                ("site", Some("start"), "Your First Site"),
                ("guides", None, "Guides"),
                ("writing", Some("guides"), "Writing Content"),
                ("pages", Some("writing"), "Pages"),
                ("images", Some("writing"), "Images"),
                ("themes", Some("guides"), "Themes"),
                ("publishing", Some("guides"), "Publishing"),
                ("reference", None, "Reference"),
                ("settings", Some("reference"), "Settings"),
                ("commands", Some("reference"), "Commands"),
                ("plugins", Some("reference"), "Plugins"),
                ("help", None, "Help"),
            ],
            Self::Replies => &[
                (
                    "sunflowers",
                    None,
                    "Maya: Could we plant sunflowers along the fence this spring?",
                ),
                (
                    "shade",
                    Some("sunflowers"),
                    "Leo: They’d give the tomatoes shade in the afternoon.",
                ),
                (
                    "seeds",
                    Some("shade"),
                    "Maya: I saved seeds from last year.",
                ),
                (
                    "school",
                    Some("seeds"),
                    "Ana: Could you save me a few for the school bed?",
                ),
                (
                    "plenty",
                    Some("school"),
                    "Maya: Of course, there are plenty.",
                ),
                ("north", Some("sunflowers"), "Sam: Maybe at the north end."),
                ("herbs", None, "Ivy: Can we bring the herb spiral back?"),
                ("saturday", Some("herbs"), "Leo: I can help on Saturday."),
            ],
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
            _ => &[],
        }
    }
}

const PATHS: &str = "src/index.ts\nsrc/lib/util.ts\nREADME.md\nassets/";
const PROJECT: [&str; 12] = [
    "src/components/header.tsx",
    "src/components/footer.tsx",
    "src/lib/date.ts",
    "src/lib/prices.ts",
    "src/pages/index.tsx",
    "src/pages/menu.tsx",
    "public/logo.svg",
    "public/photos/bread.jpg",
    "public/photos/cake.jpg",
    "README.md",
    "settings.json",
    "drafts/",
];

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
    paths: SharedString,
}

fn load(mode: Example, paths: &str) -> (TreeCollection, HashMap<SharedString, SharedString>) {
    let (nodes, names): (Vec<TreeCollectionNode>, HashMap<SharedString, SharedString>) =
        if matches!(mode, Example::Explorer | Example::Paths) {
            let items = if mode == Example::Explorer {
                tree_from_paths(PROJECT)
            } else {
                tree_from_paths(paths.lines().map(str::trim).filter(|line| !line.is_empty()))
            };
            tree_data_nodes(&items)
                .into_iter()
                .map(|(node, item)| (node, (item.value.clone(), item.label.clone())))
                .unzip()
        } else {
            mode.rows()
                .iter()
                .map(|&(key, parent, label)| {
                    (
                        TreeCollectionNode {
                            key: key.into(),
                            parent: parent.map(Into::into),
                            branch: key == "extras",
                        },
                        (key.into(), label.into()),
                    )
                })
                .unzip()
        };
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
            (Example::Access, "view")
                | (Example::Strategies, "locked")
                | (Example::Flat, "old")
                | (Example::Nav, "plugins")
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

    fn move_page(&mut self, direction: isize) {
        let pages = self
            .tree
            .keys()
            .into_iter()
            .filter(|key| !self.tree.is_branch(key) && !self.locked(key.as_ref()))
            .collect::<Vec<_>>();
        let start = self
            .selected
            .as_ref()
            .and_then(|selected| pages.iter().position(|key| key == selected))
            .unwrap_or(0);
        if let Some(next) = pages.get(
            start
                .saturating_add_signed(direction)
                .min(pages.len().saturating_sub(1)),
        ) {
            for parent in self.tree.ancestors(next) {
                if !self.expanded.contains(&parent) {
                    self.expanded.push(parent);
                }
            }
            self.selected = Some(next.clone());
            self.stop = Some(next.clone());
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
            "space" if self.mode.checking() => self.check(key),
            "enter" | "space" => self.activate(key),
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
        if mode == Example::Paths {
            let view = cx.weak_entity();
            shell = shell.child(
                Field::new().child(FieldLabel::new().child("Paths")).child(
                    Textarea::new()
                        .value(self.paths.clone())
                        .min_h(px(80.))
                        .on_value_change(move |text, _, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.paths = text.clone();
                                (this.tree, this.names) = load(mode, text);
                                this.expanded = this.tree.keys();
                                cx.notify();
                            });
                        }),
                ),
            );
        }
        if mode == Example::Expand {
            shell = shell.child(
                styles::button(Button::new(), false)
                    .aria_label("Expand All")
                    .child("Expand All")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = this
                            .tree
                            .keys()
                            .into_iter()
                            .filter(|key| this.tree.is_branch(key))
                            .collect();
                        cx.notify();
                    })),
            );
        }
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
        for (index, key) in shown.iter().enumerate() {
            let name = self.label(key).clone();
            let depth = self.tree.level(key).saturating_sub(1);
            let branch = self.tree.is_branch(key);
            let expanded = self.expanded.contains(key);
            let locked = self.locked(key.as_ref());
            let children = self.tree.children(Some(key)).len();
            let focus = self
                .focus
                .entry(key.clone())
                .or_insert_with(|| cx.focus_handle())
                .clone();
            let tab =
                focused.as_ref() == Some(key) && (!mode.checking() || mode == Example::Backup);
            let hit = key.clone();
            let press = key.clone();
            let row_key = key.clone();
            let row_focus = focus.clone();
            let hint = match mode {
                Example::Outline => {
                    let place = self.tree.position(key);
                    format!("level {} · {} of {}", depth + 1, place.index, place.size)
                }
                Example::Flat => format!(
                    "row {index} · {}",
                    self.tree
                        .parent(key)
                        .map_or("root", |parent| parent.as_ref())
                ),
                _ => String::new(),
            };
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
                .when(!mode.checking(), |row| {
                    row.on_click(cx.listener(move |this, _, window, cx| {
                        this.stop = Some(row_key.clone());
                        row_focus.focus(window, cx);
                        this.activate(&row_key);
                        cx.notify();
                    }))
                })
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if focus.is_focused(window) {
                        this.key(&press, event, window, cx);
                    }
                }));
            if mode.checking() {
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
            }
            let control = if mode == Example::Replies && branch {
                if expanded {
                    "Hide Replies".to_owned()
                } else {
                    format!("Show {children} Replies")
                }
            } else {
                format!(
                    "{}{name}",
                    if branch && expanded {
                        "⌄ "
                    } else if branch {
                        "› "
                    } else {
                        ""
                    }
                )
            };
            row = row
                .child(div().child(name.clone()).when(!hint.is_empty(), |row| {
                    row.child(div().text_xs().child(hint))
                }))
                .when(branch || !mode.checking(), |row| {
                    row.child(
                        styles::button(Button::new(), false)
                            .aria_label(control.clone())
                            .disabled(locked)
                            .child(if mode == Example::Replies {
                                control
                            } else if branch && expanded {
                                "−".into()
                            } else if branch {
                                "+".into()
                            } else {
                                "Open".into()
                            })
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
        if mode == Example::Nav {
            shell = shell.child(styles::row().children([(-1, "Previous"), (1, "Next")].map(
                |(direction, label)| {
                    styles::button(Button::new(), false)
                        .aria_label(label)
                        .child(label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.move_page(direction);
                            cx.notify();
                        }))
                },
            )));
            if let Some(selected) = &self.selected {
                shell = shell.child(format!("Current page: {}", self.label(selected)));
            }
        }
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
        let (tree, names) = load(mode, PATHS);
        let expanded = match mode {
            Example::Outline
            | Example::Paths
            | Example::Access
            | Example::Filters
            | Example::Strategies => tree.keys(),
            Example::Expand | Example::Explorer => vec!["src".into()],
            Example::Flat | Example::Nav => vec!["start".into()],
            _ => Vec::new(),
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
            selected: (mode == Example::Nav).then(|| "intro".into()),
            stop: None,
            strategy: if mode == Example::Filters {
                TreeCheckStrategy::Trunk
            } else {
                TreeCheckStrategy::Leaf
            },
            paths: PATHS.into(),
        }
    })
}
