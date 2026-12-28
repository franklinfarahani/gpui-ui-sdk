// Adapted from UI SDK's tree-check-strategies example (Apache-2.0).
use super::check_tree::{CheckTree, Example, item};
use crate::shared::log;
use gpui::{App, IntoElement, Window};
use gpui_ui_sdk::lists::TreeItemData;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        CheckTree::new(
            Example::Backup,
            &[
                TreeItemData {
                    label: "Photos".into(),
                    children: Some(vec![
                        item("beach.jpg"),
                        item("city.jpg"),
                        TreeItemData {
                            disabled: true,
                            ..item("locked.jpg")
                        },
                    ]),
                    ..item("photos")
                },
                item("notes.txt"),
            ],
            |value| log(format!("Value: {value}")),
        )
    })
}
