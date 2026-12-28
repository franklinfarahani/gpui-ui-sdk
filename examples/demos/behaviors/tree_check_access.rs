// Adapted from UI SDK's tree-check-access example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FontWeight, Render, Role, SharedString, Toggled, Window, div, prelude::*, px,
};
use gpui_ui_sdk::lists::{
    TreeCheckStrategy::Leaf, TreeCheckedState, TreeCollection, TreeItemData,
    create_tree_collection, toggle_tree_checked, tree_checked_states, tree_data_nodes,
};

const REQUIRED: &str = "pages.view";

fn permission(value: &'static str, label: &'static str) -> TreeItemData {
    TreeItemData {
        value: value.into(),
        label: label.into(),
        ..Default::default()
    }
}

fn group(value: &'static str, label: &'static str, children: Vec<TreeItemData>) -> TreeItemData {
    TreeItemData {
        children: Some(children),
        ..permission(value, label)
    }
}

fn editor() -> TreeItemData {
    group(
        "editor",
        "Editor",
        vec![
            group(
                "pages",
                "Pages",
                vec![
                    permission("pages.view", "View pages"),
                    permission("pages.edit", "Edit pages"),
                    permission("pages.publish", "Publish pages"),
                    permission("pages.delete", "Delete pages"),
                ],
            ),
            group(
                "members",
                "Members",
                vec![
                    permission("members.view", "See members"),
                    permission("members.invite", "Invite members"),
                    permission("members.remove", "Remove members"),
                ],
            ),
            group(
                "billing",
                "Billing",
                vec![
                    permission("billing.invoices", "View invoices"),
                    permission("billing.plan", "Change plan"),
                ],
            ),
        ],
    )
}

struct Access {
    editor: TreeItemData,
    tree: TreeCollection,
    granted: Vec<SharedString>,
}

impl Access {
    fn checkbox(
        item: &TreeItemData,
        checked: TreeCheckedState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let key = item.value.clone();
        let required = key == REQUIRED;
        let selector = format!("access-{key}");
        let toggled = match checked {
            TreeCheckedState::Checked => Toggled::True,
            TreeCheckedState::Indeterminate => Toggled::Mixed,
            TreeCheckedState::Unchecked => Toggled::False,
        };
        let active_color = if required { colors.muted } else { colors.ink };
        styles::row()
            .id(key.clone())
            .debug_selector(move || selector)
            .role(Role::CheckBox)
            .aria_label(item.label.clone())
            .aria_toggled(toggled)
            .focusable()
            .tab_stop(true)
            .gap_2()
            .min_h(px(24.))
            .rounded_sm()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(move |s| s.border_color(colors.ink))
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_1)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(toggled != Toggled::False, |mark| {
                        mark.bg(active_color)
                            .border_color(active_color)
                            .text_color(colors.paper)
                            .child(if toggled == Toggled::Mixed {
                                styles::minus_icon()
                            } else {
                                styles::check_icon()
                            })
                    }),
            )
            .child(item.label.clone())
            .when(required, |row| {
                row.a11y_synthetic_children(|tree| tree.parent_node().set_read_only())
                    .child(
                        div()
                            .id("required")
                            .role(Role::Image)
                            .aria_label("Required")
                            .flex_none()
                            .text_color(colors.muted)
                            .child(styles::Icon("M6 11h12v9H6zM8 11V8a4 4 0 1 1 8 0v3", 14.)),
                    )
            })
            .on_click(cx.listener(move |view, _, _, cx| {
                view.granted = toggle_tree_checked(
                    &view.tree,
                    &view.granted,
                    &key,
                    Leaf,
                    Some(&|key| key != REQUIRED),
                );
                cx.notify();
            }))
    }
}

impl Render for Access {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let checked = tree_checked_states(&self.tree, &self.granted, Leaf);
        let total = self
            .tree
            .keys()
            .iter()
            .filter(|key| !self.tree.is_branch(key))
            .count();
        let count = format!("{} of {total} permissions", self.granted.len());
        let width = window.viewport_size().width;
        let columns = if width < px(376.) {
            1
        } else if width < px(560.) {
            2
        } else {
            3
        };
        let groups = self
            .editor
            .children
            .as_deref()
            .expect("the editor has groups");
        div()
            .id("role-access")
            .debug_selector(|| "tree-behavior-demo".into())
            .role(Role::Group)
            .aria_label("Editor permissions")
            .w_full()
            .bg(colors.surface_1)
            .rounded_lg()
            .shadow_sm()
            .child(
                styles::row()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(Self::checkbox(
                                &self.editor,
                                checked(&self.editor.value),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .id("count")
                            .role(Role::Label)
                            .aria_label(count.clone())
                            .text_sm()
                            .text_color(colors.muted)
                            .child(count),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .p_4()
                    .children(groups.chunks(columns).map(|groups| {
                        div()
                            .flex()
                            .gap_6()
                            .children(groups.iter().map(|group| {
                                div()
                                    .id(group.value.clone())
                                    .role(Role::Group)
                                    .aria_label(group.label.clone())
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div().font_weight(FontWeight::MEDIUM).child(
                                            Self::checkbox(group, checked(&group.value), cx),
                                        ),
                                    )
                                    .children(group.children.iter().flatten().map(|permission| {
                                        div().pl_6().child(Self::checkbox(
                                            permission,
                                            checked(&permission.value),
                                            cx,
                                        ))
                                    }))
                            }))
                            .children((groups.len()..columns).map(|_| div().flex_1()))
                    })),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let editor = editor();
        let tree = create_tree_collection(
            tree_data_nodes(std::slice::from_ref(&editor))
                .into_iter()
                .map(|(node, _)| node),
        )
        .expect("the permission tree is acyclic");
        Access {
            editor,
            tree,
            granted: [
                "pages.view",
                "pages.edit",
                "members.view",
                "billing.invoices",
            ]
            .map(SharedString::from)
            .into(),
        }
    })
}
