// Adapted from UI SDK's tree-flat example (Apache-2.0).
use super::tree_list;
use crate::shared::{follow_fragment, styles};
use gpui::{
    AnyElement, App, ClickEvent, Context, KeyDownEvent, Render, Role, SharedString, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{TreeItemData, visible_tree_rows},
};

struct FlatTree {
    items: [TreeItemData; 3],
    expanded: Vec<SharedString>,
}

impl Render for FlatTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let rows = visible_tree_rows(&self.items, &self.expanded);
        tree_list::panel()
            .id("tree-flat")
            .debug_selector(|| "tree-behavior-demo".into())
            .children(rows.into_iter().map(|row| -> AnyElement {
                let item = row.item;
                let key = item.value.clone();
                let selector = format!("tree-flat-{key}");
                let label = item.label.clone();
                let mut hint = format!("row {}", row.index + 1);
                if let Some(parent) = row.parent {
                    hint.push_str(&format!(", in {parent}"));
                }
                let content = styles::row()
                    .h(px(32.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .w_full()
                    .rounded_md()
                    .pl(px(7. + (row.level - 1) as f32 * 16.))
                    .pr_3()
                    .justify_between()
                    .child(label.clone())
                    .child(
                        div()
                            .id("hint")
                            .role(Role::Label)
                            .aria_label(hint.clone())
                            .text_xs()
                            .text_color(colors.muted)
                            .child(hint),
                    );
                if item.children.is_some() {
                    let open = self.expanded.contains(&key);
                    Button::new()
                        .id(key.clone())
                        .aria_label(label)
                        .on_click(cx.listener(move |tree, _, _, cx| {
                            if let Some(index) =
                                tree.expanded.iter().position(|value| value == &key)
                            {
                                tree.expanded.remove(index);
                            } else {
                                tree.expanded.push(key.clone());
                            }
                            cx.notify();
                        }))
                        .render(move |props, _, _, _| {
                            props
                                .apply(content)
                                .debug_selector(move || selector)
                                .aria_expanded(open)
                                .cursor_pointer()
                                .hover(move |row| row.bg(colors.option_fill))
                                .focus_visible(move |s| s.border_color(colors.ink))
                        })
                        .into_any_element()
                } else if let Some(href) = item.href.clone() {
                    let fragment = href.trim_start_matches('#').to_owned();
                    let keyboard = fragment.clone();
                    content
                        .id(key)
                        .debug_selector(move || selector)
                        .role(Role::Link)
                        .aria_label(label)
                        .a11y_synthetic_children(move |tree| {
                            tree.parent_node().set_url(href.to_string());
                        })
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .hover(move |row| row.bg(colors.option_fill))
                        .focus_visible(move |s| s.border_color(colors.ink))
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter"
                                && !event.keystroke.modifiers.modified()
                                && !window.default_prevented()
                            {
                                window.prevent_default();
                                cx.stop_propagation();
                                follow_fragment(&keyboard);
                            }
                        })
                        .on_click(move |event, _, _| {
                            if !matches!(event, ClickEvent::Keyboard(_)) {
                                follow_fragment(&fragment);
                            }
                        })
                        .into_any_element()
                } else {
                    content
                        .id(key)
                        .debug_selector(move || selector)
                        .role(Role::Group)
                        .aria_label(label)
                        .when(item.disabled, |row| {
                            row.text_color(colors.muted)
                                .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                        })
                        .into_any_element()
                }
            }))
    }
}

fn item(value: &'static str, label: &'static str, href: Option<&'static str>) -> TreeItemData {
    TreeItemData {
        value: value.into(),
        label: label.into(),
        href: href.map(Into::into),
        ..Default::default()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| FlatTree {
        items: [
            TreeItemData {
                children: Some(vec![
                    item("install", "Install", Some("#install")),
                    TreeItemData {
                        disabled: true,
                        ..item("old-setup", "Old setup", None)
                    },
                ]),
                ..item("start", "Getting started", None)
            },
            TreeItemData {
                children: Some(vec![item("theming", "Theming", Some("#theming"))]),
                ..item("guides", "Guides", None)
            },
            item("faq", "FAQ", Some("#faq")),
        ],
        expanded: vec!["start".into()],
    })
}
