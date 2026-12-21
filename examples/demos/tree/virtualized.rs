use crate::shared::styles;
use gpui::{
    App, ScrollStrategy, SharedString, UniformListScrollHandle, Window, prelude::*, px,
    uniform_list,
};
use gpui_ui_sdk::{
    lists::{TreeItemData, visible_tree_rows},
    tree::{Tree, TreeIndicator, TreeItem, TreeItemProps, TreeLabel, TreeOptions},
};
use std::rc::Rc;

fn archive() -> Vec<TreeItemData> {
    (1..=100)
        .map(|folder| TreeItemData {
            value: format!("folder-{folder}").into(),
            label: format!("Folder {folder}").into(),
            children: Some(
                (1..=100)
                    .map(|file| TreeItemData {
                        value: format!("folder-{folder}/file-{file}").into(),
                        label: format!("File {file}.txt").into(),
                        ..Default::default()
                    })
                    .collect(),
            ),
            ..Default::default()
        })
        .collect()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let items = window.use_state(cx, |_, _| archive()).read(cx).clone();
    let expanded = window.use_state(cx, |_, _| vec![SharedString::from("folder-1")]);
    let open = expanded.read(cx).clone();
    let scroll = window
        .use_state(cx, |_, _| UniformListScrollHandle::new())
        .read(cx)
        .clone();
    let reveal = scroll.clone();
    let rows: Rc<[_]> = visible_tree_rows(&items, &open)
        .into_iter()
        .map(|row| {
            (
                row.item.value.clone(),
                row.item.label.clone(),
                row.item.children.is_some(),
                row.level,
            )
        })
        .collect();
    Tree::with_options(TreeOptions {
        items,
        expanded: Some(open),
        on_expanded_change: Some(Rc::new(move |open, _, _, cx| {
            expanded.update(cx, |expanded, cx| {
                *expanded = open.to_vec();
                cx.notify();
            });
        })),
        on_highlight: Some(Rc::new(move |_, details, _, _| {
            if let Some(index) = details.index {
                reveal.scroll_to_item(index, ScrollStrategy::Nearest);
            }
        })),
        ..Default::default()
    })
    .aria_label("Archive")
    .child(
        uniform_list("tree-archive", rows.len(), move |range, _, _| {
            range
                .map(|index| {
                    let (value, label, branch, level) = &rows[index];
                    TreeItem::with_props(TreeItemProps {
                        value: value.clone(),
                        label: Some(label.clone()),
                        branch: *branch,
                        ..Default::default()
                    })
                    .h(px(32.))
                    .pl(px(8. + (*level - 1) as f32 * 16.))
                    .rounded_sm()
                    .with_state(move |row, state| {
                        row.when(state.selected, |row| row.bg(colors.surface_2))
                    })
                    .child(
                        TreeLabel::with_props(())
                            .flex()
                            .items_center()
                            .gap_2()
                            .h_full()
                            .when(*branch, |label| {
                                label.child(TreeIndicator::with_props(()).with_state(
                                    |indicator, state| {
                                        indicator.child(if state.expanded { "⌄" } else { "›" })
                                    },
                                ))
                            })
                            .child(label.clone()),
                    )
                })
                .collect()
        })
        .h(px(288.))
        .track_scroll(&scroll),
    )
}
