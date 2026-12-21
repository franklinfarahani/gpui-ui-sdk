use crate::shared::styles;
use gpui::{AnyElement, App, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    lists::TreeItemData,
    tree::{
        Tree, TreeGroup, TreeIndicator, TreeItem, TreeItemProps, TreeLabel, TreeOptions,
        create_tree_controller,
    },
};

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
    let branch = item.children.is_some();
    TreeItem::with_props(TreeItemProps {
        value: item.value.clone(),
        label: Some(item.label.clone()),
        branch,
        ..Default::default()
    })
    .with_state(move |row, state| row.when(state.selected, |row| row.bg(colors.surface_2)))
    .child(
        TreeLabel::with_props(())
            .flex()
            .items_center()
            .gap_2()
            .p_1()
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
    let controller = window
        .use_state(cx, |_, _| create_tree_controller())
        .read(cx)
        .clone();
    let items = vec![
        node(
            "account",
            "Account",
            Some(vec![
                node("profile", "Profile", None),
                node(
                    "security",
                    "Security",
                    Some(vec![
                        node("password", "Password", None),
                        node("two-factor", "Two-factor authentication", None),
                    ]),
                ),
            ]),
        ),
        node(
            "workspace",
            "Workspace",
            Some(vec![
                node("members", "Members", None),
                node("billing", "Billing", None),
            ]),
        ),
    ];
    let collapse = controller.clone();
    let expand = controller.clone();
    let find = controller.clone();
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    styles::button(Button::new(), false)
                        .child("Expand All")
                        .on_click(move |_, window, cx| {
                            expand.expand_all(Default::default(), window, cx);
                        }),
                )
                .child(
                    styles::button(Button::new(), false)
                        .child("Collapse All")
                        .on_click(move |_, window, cx| {
                            collapse.collapse_all(Default::default(), window, cx);
                        }),
                )
                .child(
                    styles::button(Button::new(), false)
                        .child("Find Two-Factor")
                        .on_click(move |_, window, cx| {
                            find.set_value(
                                vec!["two-factor".into()],
                                Default::default(),
                                window,
                                cx,
                            );
                            find.reveal(&"two-factor".into(), window, cx);
                        }),
                ),
        )
        .child(
            Tree::with_options(TreeOptions {
                items: items.clone(),
                controller: Some(controller),
                ..Default::default()
            })
            .aria_label("Settings")
            .children(items.iter().map(row)),
        )
}
