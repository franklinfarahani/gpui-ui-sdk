use crate::shared::{log, styles};
use gpui::{AnyElement, App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    lists::{TreeCheckStrategy, TreeCheckedState, TreeItemData},
    tree::{
        Tree, TreeCheckbox, TreeGroup, TreeIndicator, TreeItem, TreeItemProps, TreeLabel, TreeMode,
        TreeOptions,
    },
};
use std::rc::Rc;

fn node(
    value: &'static str,
    label: &'static str,
    children: Option<Vec<TreeItemData>>,
) -> TreeItemData {
    TreeItemData {
        value: value.into(),
        label: label.into(),
        children,
        ..Default::default()
    }
}

fn row(item: &TreeItemData) -> AnyElement {
    let colors = styles::colors();
    TreeItem::with_props(TreeItemProps {
        value: item.value.clone(),
        label: Some(item.label.clone()),
        branch: item.children.is_some(),
        ..Default::default()
    })
    .child(
        TreeLabel::with_props(())
            .flex()
            .items_center()
            .gap_2()
            .p_1()
            .when(item.children.is_some(), |label| {
                label.child(
                    TreeIndicator::with_props(()).with_state(|indicator, state| {
                        indicator.child(if state.expanded { "⌄" } else { "›" })
                    }),
                )
            })
            .child(
                TreeCheckbox::with_props(())
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_1()
                    .with_state(|checkbox, state| {
                        checkbox.child(match state.checked {
                            TreeCheckedState::Checked => "✓",
                            TreeCheckedState::Indeterminate => "−",
                            TreeCheckedState::Unchecked => " ",
                        })
                    }),
            )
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

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    with_strategy(TreeCheckStrategy::Trunk)
}

pub(in crate::shared) fn with_strategy(strategy: TreeCheckStrategy) -> impl IntoElement + use<> {
    let items = vec![
        node(
            "frontend",
            "Frontend",
            Some(vec![
                node("react", "React", None),
                node("vue", "Vue", None),
                node("svelte", "Svelte", None),
            ]),
        ),
        node(
            "backend",
            "Backend",
            Some(vec![
                node("node", "Node", None),
                node(
                    "databases",
                    "Databases",
                    Some(vec![
                        node("postgres", "Postgres", None),
                        node("sqlite", "SQLite", None),
                    ]),
                ),
            ]),
        ),
    ];
    Tree::with_options(TreeOptions {
        items: items.clone(),
        mode: TreeMode::None,
        checkable: true,
        check_strategy: strategy,
        default_checked: vec!["react".into(), "postgres".into()],
        default_expanded: vec!["frontend".into(), "backend".into(), "databases".into()],
        on_checked_change: Some(Rc::new(|checked, _, _, _| {
            let keys: Vec<_> = checked.iter().map(SharedString::as_ref).collect();
            log(format!(
                "Checked {}",
                if keys.is_empty() {
                    "nothing".to_owned()
                } else {
                    keys.join(", ")
                }
            ));
        })),
        ..Default::default()
    })
    .aria_label("Stack")
    .children(items.iter().map(row))
}
