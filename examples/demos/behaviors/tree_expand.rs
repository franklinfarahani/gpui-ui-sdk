// Adapted from UI SDK's tree-expand example (Apache-2.0).
use super::tree_list::{file_icon, panel};
use crate::shared::{log, styles};
use gpui::{App, Context, FontWeight, Render, Role, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    lists::{TreeCollection, TreeCollectionNode, create_tree_collection},
};

struct Files {
    tree: TreeCollection,
    expanded: Vec<SharedString>,
    picked: Option<SharedString>,
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

impl Files {
    fn activate(&mut self, key: &SharedString) {
        if self.tree.is_branch(key) {
            if let Some(index) = self.expanded.iter().position(|item| item == key) {
                self.expanded.remove(index);
            } else {
                self.expanded.push(key.clone());
            }
        } else {
            self.picked = Some(key.clone());
            let mut path = self.tree.ancestors(key);
            path.push(key.clone());
            log(path
                .iter()
                .map(|part| name(part))
                .collect::<Vec<_>>()
                .join(" / "));
        }
    }

    fn row(&self, key: &SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let branch = self.tree.is_branch(key);
        let open = self.expanded.contains(key);
        let picked = self.picked.as_ref() == Some(key);
        let label = name(key).to_owned();
        let padding = 16. * (self.tree.level(key) - 1) as f32 + if branch { 8. } else { 32. };
        let selector = format!("expand-{key}");
        let action = key.clone();
        let mut content = styles::row()
            .w_full()
            .h(px(32.))
            .border_1()
            .border_color(gpui::transparent_black())
            .flex_none()
            .pl(px(padding - 1.))
            .pr_3()
            .rounded_md()
            .when(branch, |row| {
                row.child(div().text_color(colors.muted).child(styles::Icon(
                    if open { "M6 9l6 6 6-6" } else { "M9 6l6 6-6 6" },
                    16.,
                )))
            })
            .child(div().text_color(colors.muted).child(file_icon(branch)))
            .child(div().id("name").child(label.clone()).when(picked, |name| {
                name.debug_selector(|| "picked-file".into())
                    .font_weight(FontWeight::MEDIUM)
            }));
        if branch {
            let count = self
                .tree
                .descendants(key)
                .iter()
                .filter(|child| !self.tree.is_branch(child))
                .count();
            let hint = format!("{count} {}", if count == 1 { "file" } else { "files" });
            content = content.child(
                styles::hint()
                    .id("count")
                    .role(Role::Label)
                    .aria_label(hint.clone())
                    .ml_auto()
                    .child(hint),
            );
        }
        Button::new()
            .id(key.clone())
            .aria_label(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.activate(&action);
                cx.notify();
            }))
            .render(move |props, _, _, _| {
                props
                    .apply(content)
                    .debug_selector(move || selector)
                    .when(branch, |row| row.aria_expanded(open))
                    .when_else(
                        picked,
                        |row| {
                            row.bg(colors.option_fill).a11y_synthetic_children(|tree| {
                                tree.parent_node()
                                    .set_aria_current(gpui::accesskit::AriaCurrent::True);
                            })
                        },
                        |row| row.hover(move |s| s.bg(colors.tint)),
                    )
                    .focus_visible(move |s| s.border_color(colors.ink))
            })
    }
}

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.tree.visible(&self.expanded);
        styles::stack()
            .id("tree-expand")
            .debug_selector(|| "tree-behavior-demo".into())
            .child(
                styles::row().child(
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
                ),
            )
            .child(panel().children(shown.iter().map(|key| self.row(key, cx))))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Files {
        tree: create_tree_collection(
            [
                "src",
                "src/lib",
                "src/lib/date.ts",
                "src/lib/math.ts",
                "src/index.ts",
                "docs",
                "docs/intro.md",
                "README.md",
            ]
            .map(|key| TreeCollectionNode {
                key: key.into(),
                parent: key.rsplit_once('/').map(|(parent, _)| parent.into()),
                branch: false,
            }),
        )
        .unwrap(),
        expanded: vec!["src".into()],
        picked: None,
    })
}
