// Adapted from UI SDK's tree-nav example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FontWeight, Render, Role, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    lists::{
        TreeCollection, TreeItemData, create_tree_collection, tree_data_nodes, visible_tree_rows,
    },
};
use std::collections::HashMap;

fn page(key: &'static str, title: &'static str) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: title.into(),
        href: Some(format!("#{key}").into()),
        ..Default::default()
    }
}

fn section(key: &'static str, title: &'static str, children: Vec<TreeItemData>) -> TreeItemData {
    TreeItemData {
        value: key.into(),
        label: title.into(),
        children: Some(children),
        ..Default::default()
    }
}

fn sections() -> Vec<TreeItemData> {
    vec![
        section(
            "start",
            "Getting Started",
            vec![
                page("introduction", "Introduction"),
                page("installation", "Installation"),
                page("first-site", "Your First Site"),
            ],
        ),
        section(
            "guides",
            "Guides",
            vec![
                section(
                    "content",
                    "Writing Content",
                    vec![page("pages", "Pages"), page("images", "Images")],
                ),
                page("themes", "Themes"),
                page("publishing", "Publishing"),
            ],
        ),
        section(
            "reference",
            "Reference",
            vec![
                page("settings", "Settings"),
                page("commands", "Commands"),
                TreeItemData {
                    value: "plugins".into(),
                    label: "Plugins".into(),
                    disabled: true,
                    ..Default::default()
                },
            ],
        ),
        page("help", "Help"),
    ]
}

fn summary(key: &str) -> &'static str {
    match key {
        "introduction" => "What you can build, and how the pieces fit together.",
        "installation" => "Install the tools and check that everything runs.",
        "first-site" => "Make a small site with two pages and a menu.",
        "pages" => "Add a page, give it a title, and link to it from the menu.",
        "images" => "Add photos and choose how large they show.",
        "themes" => "Pick colors and fonts that suit your site.",
        "publishing" => "Put your site online and update it later.",
        "settings" => "Every setting, what it does and its default.",
        "commands" => "Every command you can run, with an example of each.",
        "help" => "Where to ask a question or report a problem.",
        _ => unreachable!("only linked pages have summaries"),
    }
}

struct Docs {
    sections: Vec<TreeItemData>,
    tree: TreeCollection,
    labels: HashMap<SharedString, SharedString>,
    pages: Vec<SharedString>,
    expanded: Vec<SharedString>,
    current: SharedString,
}

impl Docs {
    fn go(&mut self, key: SharedString, cx: &mut Context<Self>) {
        for parent in self.tree.ancestors(&key) {
            if !self.expanded.contains(&parent) {
                self.expanded.push(parent);
            }
        }
        self.current = key;
        cx.notify();
    }

    fn navigation(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let rows = visible_tree_rows(&self.sections, &self.expanded);
        styles::stack()
            .id("docs")
            .role(Role::Navigation)
            .aria_label("Docs")
            .gap_0()
            .p_2()
            .bg(colors.tint)
            .child(
                styles::stack()
                    .id("sections")
                    .role(Role::List)
                    .gap(px(1.))
                    .children(rows.into_iter().map(|row| {
                        let key = row.item.value.clone();
                        let selector = format!("doc-{key}");
                        let label = row.item.label.clone();
                        let indent = px(10. + (row.level - 1) as f32 * 12.);
                        let container = div()
                            .id(key.clone())
                            .role(Role::ListItem)
                            .debug_selector(move || selector)
                            .w_full()
                            .flex_none();
                        if row.item.children.is_some() {
                            let open = self.expanded.contains(&key);
                            let chevron = if open { "M6 9l6 6 6-6" } else { "M9 6l6 6-6 6" };
                            container.child(
                                Button::new()
                                    .aria_label(label.clone())
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(i) =
                                            this.expanded.iter().position(|value| *value == key)
                                        {
                                            this.expanded.remove(i);
                                        } else {
                                            this.expanded.push(key.clone());
                                        }
                                        cx.notify();
                                    }))
                                    .render(move |props, _, _, _| {
                                        props
                                            .apply(
                                                styles::row()
                                                    .h(px(30.))
                                                    .w_full()
                                                    .pl(indent)
                                                    .pr_2()
                                                    .justify_between()
                                                    .bg(colors.tint)
                                                    .rounded_md()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(label.clone())
                                                    .child(styles::Icon(chevron, 14.)),
                                            )
                                            .aria_expanded(open)
                                            .hover(move |s| s.bg(colors.option_fill))
                                            .focus_visible(styles::search_focus)
                                    }),
                            )
                        } else if let Some(href) = row.item.href.clone() {
                            let current = self.current == key;
                            let enter = key.clone();
                            container.child(
                                div()
                                    .id("link")
                                    .role(Role::Link)
                                    .aria_label(label.clone())
                                    .a11y_synthetic_children(move |tree| {
                                        let node = tree.parent_node();
                                        node.set_url(href.to_string());
                                        if current {
                                            node.set_aria_current(
                                                gpui::accesskit::AriaCurrent::Page,
                                            );
                                        }
                                    })
                                    .focusable()
                                    .tab_stop(true)
                                    .flex()
                                    .items_center()
                                    .w_full()
                                    .h(px(30.))
                                    .pl(indent)
                                    .pr_2()
                                    .bg(colors.tint)
                                    .text_color(colors.muted)
                                    .cursor_pointer()
                                    .rounded_md()
                                    .hover(move |s| s.text_color(colors.ink))
                                    .focus_visible(styles::search_focus)
                                    .when(current, |link| {
                                        link.bg(colors.surface_1)
                                            .shadow_sm()
                                            .text_color(colors.ink)
                                            .font_weight(FontWeight::MEDIUM)
                                    })
                                    .child(label)
                                    .on_key_down(cx.listener(
                                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                                            if event.keystroke.key == "enter"
                                                && !event.keystroke.modifiers.modified()
                                                && !window.default_prevented()
                                            {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                                this.go(enter.clone(), cx);
                                            }
                                        },
                                    ))
                                    .on_click(cx.listener(move |this, event, _, cx| {
                                        if !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                                            this.go(key.clone(), cx);
                                        }
                                    })),
                            )
                        } else {
                            container.child(
                                styles::row()
                                    .id("soon")
                                    .role(Role::Label)
                                    .aria_label("Plugins Soon")
                                    .a11y_synthetic_children(|tree| {
                                        tree.parent_node().set_disabled()
                                    })
                                    .h(px(30.))
                                    .pl(indent)
                                    .pr_2()
                                    .text_color(colors.muted)
                                    .child(label)
                                    .child(
                                        div()
                                            .ml_auto()
                                            .rounded_full()
                                            .px_2()
                                            .bg(colors.surface_1)
                                            .text_xs()
                                            .child("Soon"),
                                    ),
                            )
                        }
                    })),
            )
    }

    fn pager(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let index = self
            .pages
            .iter()
            .position(|key| *key == self.current)
            .unwrap();
        styles::row().mt_auto().pt_6().items_stretch().children(
            [(-1, "Previous", "doc-previous"), (1, "Next", "doc-next")].map(
                |(delta, label, id)| {
                    let target = index
                        .checked_add_signed(delta)
                        .and_then(|i| self.pages.get(i))
                        .cloned();
                    let title = target.as_ref().map(|key| self.labels[key].clone());
                    let name = title
                        .as_ref()
                        .map_or_else(|| label.to_owned(), |title| format!("{label} {title}"));
                    div()
                        .id(id)
                        .debug_selector(move || id.into())
                        .flex_1()
                        .min_w_0()
                        .child(
                            Button::new()
                                .aria_label(name)
                                .disabled(target.is_none())
                                .focusable_when_disabled(true)
                                .w_full()
                                .h_full()
                                .min_h(px(56.))
                                .flex()
                                .flex_col()
                                .justify_center()
                                .py_2()
                                .px_3()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line_faint)
                                .bg(colors.surface_1)
                                .when(delta > 0, |button| button.items_end().text_right())
                                .when(target.is_some(), |button| {
                                    button
                                        .hover(move |s| s.bg(colors.tint).border_color(colors.line))
                                })
                                .focus_visible(styles::search_focus)
                                .child(styles::hint().text_xs().child(label))
                                .children(title)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(key) = &target {
                                        this.go(key.clone(), cx);
                                    }
                                })),
                        )
                },
            ),
        )
    }
}

impl Render for Docs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let stacked = window.viewport_size().width < px(448.);
        let path = self
            .tree
            .ancestors(&self.current)
            .iter()
            .map(|key| self.labels[key].as_ref())
            .collect::<Vec<_>>()
            .join(" / ");
        let title = self.labels[&self.current].clone();
        let text = summary(&self.current);
        div()
            .id("docnav")
            .debug_selector(|| "tree-behavior-demo".into())
            .flex()
            .when(stacked, |root| root.flex_col())
            .w_full()
            .min_h(px(320.))
            .rounded_lg()
            .overflow_hidden()
            .shadow_sm()
            .bg(colors.surface_1)
            .text_size(px(14.))
            .child(
                div()
                    .flex_none()
                    .bg(colors.tint)
                    .when(!stacked, |nav| nav.w(px(200.)))
                    .child(self.navigation(cx)),
            )
            .child(
                styles::stack()
                    .id("page")
                    .role(Role::Article)
                    .aria_label("Page")
                    .when(!stacked, |page| page.flex_1().min_w_0())
                    .min_h(px(232.))
                    .pt_6()
                    .px_4()
                    .pb_4()
                    .gap_2()
                    .child(styles::hint().child(path))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_level(3)
                            .aria_label(title.clone())
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("summary")
                            .role(Role::Paragraph)
                            .aria_label(text)
                            .text_color(colors.muted)
                            .child(text),
                    )
                    .child(self.pager(cx)),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let sections = sections();
        let nodes = tree_data_nodes(&sections);
        let tree = create_tree_collection(nodes.iter().map(|(node, _)| node.clone())).unwrap();
        let labels = nodes
            .iter()
            .map(|(_, item)| (item.value.clone(), item.label.clone()))
            .collect();
        let pages = nodes
            .iter()
            .filter(|(_, item)| item.href.is_some())
            .map(|(node, _)| node.key.clone())
            .collect();
        Docs {
            sections,
            tree,
            labels,
            pages,
            current: "installation".into(),
            expanded: vec!["start".into()],
        }
    })
}
