// Adapted from UI SDK's collection behavior example (Apache-2.0).
use super::tree_list::{file_icon, panel};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Textarea,
    lists::{create_tree_collection, tree_data_nodes, tree_from_paths},
};

const INITIAL_PATHS: &str = "src/index.ts\nsrc/lib/util.ts\nREADME.md\nassets/";

struct Paths {
    text: SharedString,
}

impl Render for Paths {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = tree_from_paths(self.text.lines().filter(|line| !line.is_empty()));
        let nodes = tree_data_nodes(&items);
        let tree = create_tree_collection(nodes.iter().map(|(node, _)| node.clone()))
            .expect("path parents are strict prefixes");

        let view = cx.weak_entity();
        let input = styles::field(Field::new())
            .child(styles::field_label(FieldLabel::new()).child("Paths"))
            .child(
                Textarea::new()
                    .value(self.text.clone())
                    .w_full()
                    .h(px(90.))
                    .flex_none()
                    .px_2()
                    .py_1()
                    .border_1()
                    .rounded_md()
                    .border_color(styles::colors().line)
                    .focus_visible(|s| s.border_color(styles::colors().ink))
                    .on_value_change(move |text, _, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.text = text.clone();
                            cx.notify();
                        });
                    }),
            );
        let rows = nodes.into_iter().enumerate().map(|(index, (node, item))| {
            let level = tree.level(&node.key);
            let key = node.key;
            let branch = item.children.is_some();
            let icon_key = key.clone();
            let muted = styles::colors().muted;
            styles::row()
                .id(("path-row", index))
                .debug_selector(move || format!("path-{key}"))
                .role(gpui::Role::Label)
                .aria_label(item.label.clone())
                .h(px(32.))
                .flex_none()
                .pl(px(8. + 16. * (level - 1) as f32))
                .pr_3()
                .rounded_md()
                .child(
                    div()
                        .id(("path-icon", index))
                        .text_color(muted)
                        .flex_none()
                        .when(branch, |icon| {
                            icon.debug_selector(move || format!("folder-{icon_key}"))
                        })
                        .child(file_icon(branch)),
                )
                .child(div().min_w_0().truncate().child(item.label.clone()))
        });
        styles::stack()
            .id("tree-behavior-demo")
            .debug_selector(|| "tree-behavior-demo".to_owned())
            .w_full()
            .child(input)
            .child(
                panel()
                    .id("paths")
                    .max_h(px(276.))
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Paths {
        text: INITIAL_PATHS.into(),
    })
}
