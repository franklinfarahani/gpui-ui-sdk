// Adapted from UI SDK's tree-outline example (Apache-2.0).
use super::tree_list;
use crate::shared::styles;
use gpui::{App, IntoElement, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::lists::{TreeCollectionNode, create_tree_collection};

fn title(key: &str) -> &'static str {
    match key {
        "basics" => "Basics",
        "setup" => "Setup",
        "hello" => "Hello world",
        "layout" => "Layout",
        "grids" => "Grids",
        "extras" => "Extras",
        _ => unreachable!("the outline uses a fixed set of section keys"),
    }
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let outline = create_tree_collection(
        [
            ("basics", None, false),
            ("setup", Some("basics"), false),
            ("hello", Some("basics"), false),
            ("layout", None, false),
            ("grids", Some("layout"), false),
            ("extras", None, true),
        ]
        .map(|(key, parent, branch)| TreeCollectionNode {
            key: key.into(),
            parent: parent.map(Into::into),
            branch,
        }),
    )
    .expect("the example outline is acyclic");
    let colors = styles::colors();
    let appendix = if outline.has(&"appendix".into()) {
        "with an appendix"
    } else {
        "no appendix yet"
    };
    let summary = format!("{} sections, {appendix}", outline.size());
    tree_list::panel()
        .id("tree-outline")
        .debug_selector(|| "tree-behavior-demo".into())
        .children(outline.keys().into_iter().map(|key| {
            let level = outline.level(&key);
            let position = outline.position(&key);
            let section = title(&key);
            let mut hint = format!("Level {level}, {} of {}", position.index, position.size);
            if let Some(parent) = outline.parent(&key) {
                hint.push_str(&format!(" in {}", title(parent)));
            }
            let label = if outline.is_branch(&key) {
                format!("▸ {section}")
            } else {
                section.to_owned()
            };
            let selector = format!("tree-outline-{key}");
            styles::row()
                .id(key)
                .debug_selector(move || selector)
                .h(px(32.))
                .pl(px(8. + (level - 1) as f32 * 16.))
                .pr_3()
                .justify_between()
                .hover(move |row| row.bg(colors.option_fill))
                .child(
                    div()
                        .id("section")
                        .role(Role::Label)
                        .aria_label(label.clone())
                        .child(label),
                )
                .child(
                    div()
                        .id("hint")
                        .role(Role::Label)
                        .aria_label(hint.clone())
                        .text_xs()
                        .text_color(colors.muted)
                        .child(hint),
                )
        }))
        .child(
            div()
                .id("summary")
                .role(Role::Label)
                .aria_label(summary.clone())
                .px_2()
                .py_2()
                .border_t_1()
                .border_color(colors.line_faint)
                .text_sm()
                .text_color(colors.muted)
                .child(summary),
        )
}
