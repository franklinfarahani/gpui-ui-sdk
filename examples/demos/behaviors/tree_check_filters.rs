// Adapted from UI SDK's tree-check-filters example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, FontWeight, Render, Role, SharedString, Toggled, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    focus::{FocusRecovery, LostFocus, create_focus_recovery},
    lists::{
        TreeCheckStrategy, TreeCheckedState, TreeCollection, TreeItemData, create_tree_collection,
        toggle_tree_checked, tree_checked_states, tree_data_nodes,
    },
};
use std::collections::HashMap;

const PRODUCTS: &[(&str, &str, u32)] = &[
    ("Linen Shirt", "tops", 38),
    ("Striped Tee", "tops", 22),
    ("Rain Jacket", "jackets", 96),
    ("Canvas Sneakers", "sneakers", 64),
    ("Trail Runners", "sneakers", 88),
    ("Ankle Boots", "boots", 120),
    ("Daypack", "backpacks", 72),
    ("Market Tote", "totes", 28),
];

fn product_icon(group: &str) -> impl IntoElement {
    let path = match group {
        "clothing" => "M4 6l5-3q1 3 3 3t3-3l5 3 2 5-4 2-1-2v10H7V11l-1 2-4-2z",
        "shoes" => {
            "M4 15c-3-1-2-6 0-9 2-2 5-1 5 2 0 1-1 2-1 4s-2 4-4 3zM3 18l4 1-1 2-3-1zM20 11c3-1 2-6 0-8-2-2-5-1-5 2 0 1 1 2 1 4s2 3 4 2zM17 15l4-1v2l-3 1z"
        }
        _ => "M5 8h14l2 13H3zM9 10V6a3 3 0 0 1 6 0v4",
    };
    styles::Icon(path, 16.)
}

struct Category {
    label: SharedString,
    focus: FocusHandle,
    count: usize,
}

struct Catalog {
    tree: TreeCollection,
    categories: HashMap<SharedString, Category>,
    filters: Vec<SharedString>,
    chips: HashMap<SharedString, FocusHandle>,
    clear: FocusHandle,
    recovery: FocusRecovery<FocusHandle>,
}

impl Catalog {
    fn change(&mut self, key: Option<&SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        self.filters = match key {
            Some(key) => toggle_tree_checked(
                &self.tree,
                &self.filters,
                key,
                TreeCheckStrategy::Trunk,
                None,
            ),
            None => Vec::new(),
        };
        self.chips.retain(|key, handle| {
            let keep = self.filters.contains(key);
            if !keep {
                self.recovery.unbind(handle, window, cx);
            }
            keep
        });
        if self.filters.is_empty() {
            self.recovery.unbind(&self.clear, window, cx);
        }
        cx.notify();
    }

    fn option(
        &self,
        key: SharedString,
        state: TreeCheckedState,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let category = &self.categories[&key];
        let nested = self.tree.parent(&key).is_some();
        let selector = format!("filter-{key}");
        let toggled = match state {
            TreeCheckedState::Checked => Toggled::True,
            TreeCheckedState::Indeterminate => Toggled::Mixed,
            TreeCheckedState::Unchecked => Toggled::False,
        };
        styles::row()
            .id(key.clone())
            .debug_selector(move || selector)
            .role(Role::CheckBox)
            .aria_label(category.label.clone())
            .aria_toggled(toggled)
            .track_focus(&category.focus)
            .tab_stop(true)
            .h(px(24.))
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded_sm()
            .focus_visible(move |s| s.border_color(colors.ink))
            .when_else(
                nested,
                |row| row.pl(px(24.)),
                |row| row.font_weight(FontWeight::MEDIUM),
            )
            .child(
                div()
                    .size(px(16.))
                    .flex_none()
                    .rounded(px(4.))
                    .border_1()
                    .bg(colors.surface_1)
                    .border_color(colors.line)
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(toggled != Toggled::False, |tick| {
                        tick.bg(colors.ink)
                            .border_color(colors.ink)
                            .text_color(colors.paper)
                            .child(if toggled == Toggled::Mixed {
                                styles::minus_icon()
                            } else {
                                styles::check_icon()
                            })
                    }),
            )
            .child(category.label.clone())
            .child(styles::hint().ml_auto().child(category.count.to_string()))
            .on_click(cx.listener(move |this, _, window, cx| this.change(Some(&key), window, cx)))
    }

    fn actions(
        &mut self,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let summary = format!(
            "{count} {}",
            if count == 1 { "product" } else { "products" }
        );
        let mut bar = styles::row().flex_wrap().gap(px(6.)).min_h(px(30.)).child(
            div()
                .id("summary")
                .role(Role::Label)
                .aria_label(summary.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .mr_2()
                .child(summary),
        );
        for key in &self.filters {
            let category = &self.categories[key];
            let handle = self
                .chips
                .entry(key.clone())
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
            self.recovery.bind(
                key.to_string(),
                category.focus.clone(),
                handle.clone(),
                window,
                cx,
            );
            let selector = format!("remove-{key}");
            let action = key.clone();
            bar = bar.child(
                styles::row()
                    .id(format!("remove-{key}"))
                    .debug_selector(move || selector)
                    .role(Role::Button)
                    .aria_label(format!("Remove {}", category.label))
                    .track_focus(handle)
                    .tab_stop(true)
                    .h(px(24.))
                    .pl(px(10.))
                    .pr(px(6.))
                    .gap_1()
                    .bg(colors.tint)
                    .rounded_full()
                    .border_1()
                    .border_color(colors.line_faint)
                    .hover(move |s| s.border_color(colors.line))
                    .focus_visible(move |s| s.border_color(colors.ink))
                    .child(category.label.clone())
                    .child(div().text_color(colors.muted).child(styles::x_icon()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.change(Some(&action), window, cx)
                    })),
            );
        }
        if !self.filters.is_empty() {
            let first = &self.tree.children(None)[0];
            self.recovery.bind(
                "clear",
                self.categories[first].focus.clone(),
                self.clear.clone(),
                window,
                cx,
            );
            bar = bar.child(
                div()
                    .id("clear-wrapper")
                    .ml_auto()
                    .track_focus(&self.clear)
                    .tab_stop(false)
                    .child(
                        Button::new()
                            .aria_label("Clear All")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.change(None, window, cx)),
                            )
                            .render(move |props, _, _, _| {
                                props
                                    .apply(
                                        div()
                                            .h(px(30.))
                                            .px_2()
                                            .flex()
                                            .items_center()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(gpui::transparent_black())
                                            .child("Clear All"),
                                    )
                                    .debug_selector(|| "clear-all".into())
                                    .hover(move |s| s.bg(colors.tint))
                                    .focus_visible(move |s| s.border_color(colors.ink))
                            }),
                    ),
            );
        }
        bar
    }

    fn product(
        &self,
        name: &'static str,
        key: &SharedString,
        price: u32,
        first: bool,
    ) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let label = self.categories[key].label.clone();
        let group = self.tree.parent(key).unwrap();
        styles::row()
            .id(name)
            .role(Role::ListItem)
            .aria_label(format!("{name}, {label}, ${price}"))
            .py_2()
            .px_3()
            .gap_3()
            .when(!first, |row| {
                row.border_t_1().border_color(colors.line_faint)
            })
            .child(
                div()
                    .size(px(32.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(colors.tint)
                    .text_color(colors.muted)
                    .child(product_icon(group)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(name)
                    .child(styles::hint().child(label)),
            )
            .child(div().ml_auto().child(format!("${price}")))
    }
}

impl Render for Catalog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let stacked = window.viewport_size().width < px(448.);
        let checked = tree_checked_states(&self.tree, &self.filters, TreeCheckStrategy::Trunk);
        let sidebar = styles::stack()
            .id("categories")
            .role(Role::Group)
            .aria_label("Category")
            .gap_4()
            .flex_none()
            .when(!stacked, |sidebar| sidebar.w(px(160.)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Category"))
            .children(self.tree.children(None).into_iter().map(|key| {
                let children = self.tree.children(Some(&key));
                styles::stack()
                    .gap(px(6.))
                    .child(self.option(key.clone(), checked(&key), cx))
                    .children(children.into_iter().map(|key| {
                        let state = checked(&key);
                        self.option(key, state, cx)
                    }))
            }));
        let shown = PRODUCTS
            .iter()
            .filter_map(|&(name, key, price)| {
                let key = SharedString::from(key);
                (self.filters.is_empty() || checked(&key) == TreeCheckedState::Checked)
                    .then_some((name, key, price))
            })
            .collect::<Vec<_>>();
        let actions = self.actions(shown.len(), window, cx);
        let products = div()
            .id("products")
            .role(Role::List)
            .flex()
            .flex_col()
            .rounded_lg()
            .bg(colors.surface_1)
            .shadow_sm()
            .children(
                shown
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, key, price))| self.product(name, &key, price, i == 0)),
            );
        div()
            .id("catalog")
            .debug_selector(|| "tree-behavior-demo".into())
            .flex()
            .w_full()
            .items_start()
            .gap_6()
            .when(stacked, |root| root.flex_col())
            .child(sidebar)
            .child(
                styles::stack()
                    .min_w_0()
                    .when(!stacked, |rows| rows.flex_1())
                    .child(actions)
                    .child(products),
            )
    }
}

fn category(key: &'static str, label: &'static str) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: label.into(),
        ..Default::default()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let data = [
            TreeItemData {
                children: Some(vec![
                    category("tops", "Tops"),
                    category("jackets", "Jackets"),
                ]),
                ..category("clothing", "Clothing")
            },
            TreeItemData {
                children: Some(vec![
                    category("sneakers", "Sneakers"),
                    category("boots", "Boots"),
                ]),
                ..category("shoes", "Shoes")
            },
            TreeItemData {
                children: Some(vec![
                    category("backpacks", "Backpacks"),
                    category("totes", "Totes"),
                ]),
                ..category("bags", "Bags")
            },
        ];
        let nodes = tree_data_nodes(&data);
        let tree = create_tree_collection(nodes.iter().map(|(node, _)| node.clone())).unwrap();
        let categories = nodes
            .into_iter()
            .map(|(node, item)| {
                let count = PRODUCTS
                    .iter()
                    .filter(|(_, key, _)| {
                        let value = SharedString::from(*key);
                        value == node.key || tree.parent(&value) == Some(&node.key)
                    })
                    .count();
                (
                    node.key,
                    Category {
                        label: item.label.clone(),
                        focus: cx.focus_handle().tab_stop(true),
                        count,
                    },
                )
            })
            .collect();
        Catalog {
            tree,
            categories,
            filters: vec!["tops".into(), "shoes".into()],
            chips: HashMap::new(),
            clear: cx.focus_handle(),
            recovery: create_focus_recovery(|lost: &LostFocus<FocusHandle>, _, _| {
                Some(lost.props.clone())
            }),
        }
    })
}
