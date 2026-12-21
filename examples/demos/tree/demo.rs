use crate::shared::styles;
use gpui::{AnyElement, App, Window, div, prelude::*};
use gpui_ui_sdk::{
    lists::{TreeItemData, tree_from_paths},
    tree::{
        Tree, TreeGroup, TreeGroupProps, TreeIndicator, TreeItem, TreeItemProps, TreeLabel,
        TreeOptions,
    },
};

pub(super) fn item(data: &TreeItemData) -> AnyElement {
    let colors = styles::colors();
    let branch = data.children.is_some();
    TreeItem::with_props(TreeItemProps {
        value: data.value.clone(),
        label: Some(data.label.clone()),
        branch,
        disabled: data.disabled,
    })
    .child(
        TreeLabel::with_props(())
            .render(move |props, state, _, _| {
                props.apply(
                    div()
                        .flex()
                        .gap_1()
                        .items_center()
                        .rounded_md()
                        .p_1()
                        .when(state.selected, |row| row.bg(colors.surface_2))
                        .when(state.disabled, |row| row.opacity(0.5)),
                )
            })
            .when(branch, |label| {
                label.child(TreeIndicator::with_props(()).render(|props, state, _, _| {
                    props.apply(div().child(if state.expanded { "⌄" } else { "›" }))
                }))
            })
            .child(if branch { "□" } else { "▤" })
            .child(data.label.clone()),
    )
    .when_some(data.children.as_ref(), |row, children| {
        row.child(
            TreeGroup::with_props(TreeGroupProps::default())
                .pl_4()
                .children(children.iter().map(item)),
        )
    })
    .into_any_element()
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let files = tree_from_paths([
        "app/layout.tsx",
        "app/page.tsx",
        "app/settings/page.tsx",
        "components/button.tsx",
        "components/card.tsx",
        "components.json",
        "package.json",
        "README.md",
    ]);
    Tree::with_options(TreeOptions {
        items: files.clone(),
        default_expanded: vec!["app".into()],
        default_value: vec!["app/page.tsx".into()],
        ..Default::default()
    })
    .aria_label("Files")
    .w_full()
    .children(files.iter().map(item))
}
