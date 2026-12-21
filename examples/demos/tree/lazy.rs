use gpui::{AnyElement, App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    lists::TreeItemData,
    tree::{Tree, TreeGroup, TreeIndicator, TreeItem, TreeItemProps, TreeLabel, TreeOptions},
};
use std::{cell::Cell, collections::HashMap, rc::Rc, time::Duration};

fn row(item: &TreeItemData) -> AnyElement {
    let branch = item.children.is_some();
    TreeItem::with_props(TreeItemProps {
        label: Some(item.label.clone()),
        value: item.value.clone(),
        branch,
        ..Default::default()
    })
    .child(
        TreeLabel::with_props(())
            .flex()
            .gap_2()
            .items_center()
            .p_1()
            .when(branch, |label| {
                label.child(
                    TreeIndicator::with_props(()).with_state(|indicator, state| {
                        let symbol = if state.loading {
                            "◌"
                        } else if state.failed {
                            "↻"
                        } else if state.expanded {
                            "⌄"
                        } else {
                            "›"
                        };
                        indicator.child(symbol)
                    }),
                )
            })
            .child(item.label.clone()),
    )
    .when_some(item.children.as_ref(), |row, children| {
        row.child(
            TreeGroup::with_props(Default::default())
                .pl_4()
                .children(children.iter().map(self::row)),
        )
    })
    .into_any_element()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let loaded = window.use_state(cx, |_, _| HashMap::<SharedString, Vec<TreeItemData>>::new());
    let archive_asked = window
        .use_state(cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone();
    let items = ["users", "orders", "archive"].map(|key| TreeItemData {
        value: key.into(),
        label: key.into(),
        children: Some(loaded.read(cx).get(key).cloned().unwrap_or_default()),
        ..Default::default()
    });
    Tree::with_options(TreeOptions {
        items: items.to_vec(),
        load_children: Some(Rc::new(move |key, window, cx| {
            let key = key.clone();
            let loaded = loaded.clone();
            let archive_asked = archive_asked.clone();
            let delay = cx.background_executor().timer(Duration::from_millis(800));
            window.spawn(cx, async move |cx| {
                delay.await;
                if key == "archive" && !archive_asked.replace(true) {
                    return Err("Network error".into());
                }
                let prefix = &key[..key.len() - 1];
                let files = (1..=3)
                    .map(|index| TreeItemData {
                        value: format!("{key}/{index}").into(),
                        label: format!("{prefix}_{index}.json").into(),
                        ..Default::default()
                    })
                    .collect();
                let _ = cx.update(|_, cx| {
                    loaded.update(cx, |loaded, cx| {
                        loaded.insert(key, files);
                        cx.notify();
                    });
                });
                Ok(())
            })
        })),
        ..Default::default()
    })
    .aria_label("Database")
    .children(items.iter().map(row))
}
