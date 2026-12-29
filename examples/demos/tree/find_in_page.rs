// Adapted from UI SDK's Tree find-in-page example (Apache-2.0).
use super::demo::item;
use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::{Input, InputController, create_input_controller},
    tree::{
        Tree, TreeChangeOptions, TreeController, TreeExpandedChangeReason, TreeItemData,
        TreeOptions, create_tree_collection, create_tree_controller, tree_data_nodes,
    },
};

fn leaf(key: &str, label: &str) -> TreeItemData {
    TreeItemData {
        value: key.to_owned().into(),
        label: label.to_owned().into(),
        ..Default::default()
    }
}

fn branch(key: &str, label: &str, children: Vec<TreeItemData>) -> TreeItemData {
    TreeItemData {
        children: Some(children),
        ..leaf(key, label)
    }
}

fn system() -> Vec<TreeItemData> {
    vec![
        branch(
            "planets",
            "Planets",
            vec![
                leaf("mercury", "Mercury"),
                leaf("venus", "Venus"),
                branch("earth", "Earth", vec![leaf("moon", "The Moon")]),
                branch(
                    "mars",
                    "Mars",
                    vec![leaf("phobos", "Phobos"), leaf("deimos", "Deimos")],
                ),
            ],
        ),
        branch(
            "dwarf-planets",
            "Dwarf planets",
            vec![
                leaf("ceres", "Ceres"),
                branch("pluto", "Pluto", vec![leaf("charon", "Charon")]),
            ],
        ),
    ]
}

struct SearchTree {
    tree: TreeController,
    input: InputController,
    items: Vec<TreeItemData>,
    active: bool,
    query: SharedString,
    at: Option<usize>,
}

impl SearchTree {
    fn matches(&self) -> Vec<SharedString> {
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        tree_data_nodes(&self.items)
            .into_iter()
            .filter_map(|(node, item)| {
                item.label
                    .to_lowercase()
                    .contains(&query)
                    .then_some(node.key)
            })
            .collect()
    }
}

impl Render for SearchTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let matches = self.matches();
        let status = match self.at {
            Some(at) => format!("Result {} of {}", at + 1, matches.len()),
            None => format!("{} results", matches.len()),
        };
        styles::stack()
            .id("tree-find")
            .capture_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                match key.key.as_str() {
                    "f" if key.modifiers.control || key.modifiers.platform => {
                        this.active = true;
                        let input = this.input.clone();
                        window.on_next_frame(move |window, cx| input.focus(window, cx));
                    }
                    "escape" if this.active => this.active = false,
                    "enter" if this.active => {
                        let matches = this.matches();
                        if !matches.is_empty() {
                            let next = this.at.map_or(0, |at| (at + 1) % matches.len());
                            this.at = Some(next);
                            let key = &matches[next];
                            let nodes = tree_data_nodes(&this.items);
                            let collection =
                                create_tree_collection(nodes.into_iter().map(|(node, _)| node))
                                    .expect("the solar system has no cycles");
                            let mut expanded = this.tree.get_expanded();
                            expanded.extend(collection.ancestors(key));
                            this.tree.set_expanded(
                                expanded,
                                TreeChangeOptions {
                                    reason: Some(TreeExpandedChangeReason::FindInPage),
                                    event: None,
                                },
                                window,
                                cx,
                            );
                            this.tree.reveal(key, window, cx);
                        }
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .when(self.active, |shell| {
                shell
                    .child(
                        Field::new()
                            .child(FieldLabel::new().child("Find in solar system"))
                            .child(
                                Input::new()
                                    .controller(&self.input)
                                    .value(self.query.clone())
                                    .on_value_change(move |text, _, _, cx| {
                                        let _ = owner.update(cx, |this, cx| {
                                            this.query = text.clone();
                                            this.at = None;
                                            cx.notify();
                                        });
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("tree-find-status")
                            .role(gpui::Role::Status)
                            .aria_label(status.clone())
                            .child(status),
                    )
            })
            .child(
                Tree::with_options(TreeOptions {
                    items: self.items.clone(),
                    hidden_until_found: true,
                    controller: Some(self.tree.clone()),
                    ..Default::default()
                })
                .aria_label("Solar system")
                .children(self.items.iter().map(item)),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| SearchTree {
        tree: create_tree_controller(),
        input: create_input_controller(),
        items: system(),
        active: false,
        query: SharedString::default(),
        at: None,
    })
}
