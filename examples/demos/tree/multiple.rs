use super::demo::item;
use crate::shared::log;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    lists::TreeItemData,
    tree::{Tree, TreeMode, TreeOptions},
};
use std::rc::Rc;

fn row(value: &'static str, label: &'static str) -> TreeItemData {
    TreeItemData {
        value: value.into(),
        label: label.into(),
        ..Default::default()
    }
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let items = vec![
        TreeItemData {
            children: Some(vec![
                row("updates", "Updates"),
                row("forums", "Forums"),
                row("promotions", "Promotions"),
            ]),
            ..row("inbox", "Inbox")
        },
        TreeItemData {
            children: Some(vec![row("website", "Website"), row("mobile", "Mobile app")]),
            ..row("projects", "Projects")
        },
        row("archive", "Archive"),
        row("trash", "Trash"),
    ];
    Tree::with_options(TreeOptions {
        items: items.clone(),
        mode: TreeMode::Multiple,
        default_value: vec!["updates".into(), "website".into()],
        on_value_change: Some(Rc::new(|value, _, _, _| {
            let labels: Vec<&str> = value.iter().map(SharedString::as_ref).collect();
            log(format!("{} selected: {}", value.len(), labels.join(", ")));
        })),
        expand_on_press: false,
        default_expanded: vec!["inbox".into(), "projects".into()],
        ..Default::default()
    })
    .aria_label("Folders")
    .w_full()
    .children(items.iter().map(item))
}
