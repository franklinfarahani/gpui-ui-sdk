// Adapted from UI SDK's core tree-checkboxes example (Apache-2.0).
use crate::shared::{
    behaviors::check_tree::{CheckTree, Example, item},
    log,
};
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::lists::TreeItemData;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        CheckTree::new(
            Example::Files,
            &[
                TreeItemData {
                    children: Some(vec![item("src/index.ts"), item("src/util.ts")]),
                    ..item("src")
                },
                item("README.md"),
            ],
            |value| log(format!("Value: {value}")),
        )
    })
}
