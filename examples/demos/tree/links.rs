use crate::shared::styles;
use gpui::{AnyElement, App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    lists::TreeItemData,
    tree::{
        Tree, TreeGroup, TreeIndicator, TreeItem, TreeItemProps, TreeLabel, TreeMode, TreeOptions,
    },
};
use std::rc::Rc;

fn link(value: &'static str, label: &'static str) -> TreeItemData {
    TreeItemData {
        value: value.into(),
        label: label.into(),
        href: Some(format!("#{value}").into()),
        ..Default::default()
    }
}

fn row(item: &TreeItemData) -> AnyElement {
    let colors = styles::colors();
    let branch = item.children.is_some();
    TreeItem::with_props(TreeItemProps {
        value: item.value.clone(),
        label: Some(item.label.clone()),
        branch,
        ..Default::default()
    })
    .child(
        TreeLabel::with_props(())
            .flex()
            .items_center()
            .gap_2()
            .p_1()
            .with_state(move |label, state| {
                label.when(state.current, |label| {
                    label
                        .bg(colors.surface_2)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                })
            })
            .when(branch, |label| {
                label.child(
                    TreeIndicator::with_props(()).with_state(|indicator, state| {
                        indicator.child(if state.expanded { "⌄" } else { "›" })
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
    let current = window.use_state(cx, |_, _| SharedString::from("tree"));
    let selected = current.read(cx).clone();
    let pages = vec![
        TreeItemData {
            value: "getting-started".into(),
            label: "Getting started".into(),
            children: Some(vec![
                link("introduction", "Introduction"),
                link("installation", "Installation"),
            ]),
            ..Default::default()
        },
        TreeItemData {
            value: "components".into(),
            label: "Components".into(),
            children: Some(vec![
                link("accordion", "Accordion"),
                link("dialog", "Dialog"),
                link("tree", "Tree"),
            ]),
            ..Default::default()
        },
        link("changelog", "Changelog"),
    ];
    Tree::with_options(TreeOptions {
        mode: TreeMode::None,
        current: Some(selected),
        items: pages.clone(),
        on_action: Some(Rc::new(move |value, _, _, cx| {
            if !matches!(value.as_ref(), "getting-started" | "components") {
                current.update(cx, |current, cx| {
                    current.clone_from(value);
                    cx.notify();
                });
            }
            None
        })),
        ..Default::default()
    })
    .aria_label("Docs")
    .children(pages.iter().map(row))
}
