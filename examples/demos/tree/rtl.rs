// Adapted from UI SDK's Tree RTL example (Apache-2.0).
use crate::shared::styles;
use gpui::{AnyElement, App, Window, div, prelude::*};
use gpui_ui_sdk::{
    lists::TreeItemData,
    tree::{
        Tree, TreeGroup, TreeGroupProps, TreeIndicator, TreeItem, TreeItemProps, TreeLabel,
        TreeOptions,
    },
};

fn item(key: &str, label: &str, children: Option<Vec<TreeItemData>>) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: label.into(),
        children,
        ..Default::default()
    }
}

fn row(item: &TreeItemData) -> AnyElement {
    let branch = item.children.is_some();
    let colors = styles::colors();
    TreeItem::with_props(TreeItemProps {
        value: item.value.clone(),
        label: Some(item.label.clone()),
        branch,
        ..Default::default()
    })
    .child(
        TreeLabel::with_props(())
            .render(move |props, state, _, _| {
                props.apply(
                    div()
                        .flex()
                        .flex_row_reverse()
                        .items_center()
                        .gap_2()
                        .rounded_md()
                        .p_1()
                        .when(state.selected, |el| el.bg(colors.surface_2)),
                )
            })
            .when(branch, |label| {
                label.child(TreeIndicator::with_props(()).render(|props, state, _, _| {
                    props.apply(div().child(if state.expanded { "⌄" } else { "‹" }))
                }))
            })
            .child(item.label.clone()),
    )
    .when_some(item.children.as_ref(), |element, children| {
        element.child(
            TreeGroup::with_props(TreeGroupProps::default())
                .pr_4()
                .children(children.iter().map(row)),
        )
    })
    .into_any_element()
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let folders = vec![
        item(
            "documents",
            "المستندات",
            Some(vec![
                item("reports", "التقارير", None),
                item("invoices", "الفواتير", None),
            ]),
        ),
        item(
            "photos",
            "الصور",
            Some(vec![
                item("trips", "الرحلات", None),
                item("family", "العائلة", None),
            ]),
        ),
        item("downloads", "التنزيلات", None),
    ];
    Tree::with_options(TreeOptions {
        items: folders.clone(),
        default_expanded: vec!["documents".into()],
        rtl: true,
        ..Default::default()
    })
    .aria_label("الملفات")
    .w_full()
    .children(folders.iter().map(row))
}
