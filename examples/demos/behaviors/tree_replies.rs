// Adapted from UI SDK's tree-replies example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    AnyElement, App, Context, FontWeight, Render, Role, SharedString, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    lists::{TreeCollection, TreeCollectionNode, create_tree_collection},
};
use std::collections::HashSet;

struct Comment {
    key: &'static str,
    parent: Option<&'static str>,
    author: &'static str,
    color: u32,
    time: &'static str,
    text: &'static str,
}

const COMMENTS: &[Comment] = &[
    Comment {
        key: "sunflowers",
        parent: None,
        author: "Maya",
        color: 0xf5c542,
        time: "3 hours ago",
        text: "Could we plant a row of sunflowers along the fence this spring? The bees would love them.",
    },
    Comment {
        key: "shade",
        parent: Some("sunflowers"),
        author: "Leo",
        color: 0x7cc4f8,
        time: "2 hours ago",
        text: "Yes! They'd give the tomatoes some shade in the afternoon too.",
    },
    Comment {
        key: "seeds",
        parent: Some("shade"),
        author: "Maya",
        color: 0xf5c542,
        time: "2 hours ago",
        text: "Good point. I saved seeds from last year, so I can bring them.",
    },
    Comment {
        key: "school",
        parent: Some("seeds"),
        author: "Ana",
        color: 0x8fd694,
        time: "1 hour ago",
        text: "Could you save me a few? I'd like some for the school bed.",
    },
    Comment {
        key: "plenty",
        parent: Some("school"),
        author: "Maya",
        color: 0xf5c542,
        time: "45 minutes ago",
        text: "Of course, there are plenty.",
    },
    Comment {
        key: "north",
        parent: Some("sunflowers"),
        author: "Sam",
        color: 0xf59bb5,
        time: "1 hour ago",
        text: "They get tall. Maybe at the north end, so they don't block the other beds?",
    },
    Comment {
        key: "herbs",
        parent: None,
        author: "Ivy",
        color: 0xc3a6f0,
        time: "40 minutes ago",
        text: "Can we bring the herb spiral back? The basil did so well there.",
    },
    Comment {
        key: "saturday",
        parent: Some("herbs"),
        author: "Tom",
        color: 0xf7a76c,
        time: "10 minutes ago",
        text: "I'll rebuild it on Saturday morning if anyone wants to help.",
    },
];

const DEEPEST: usize = 3;
const INDENT: f32 = 38.;

fn comment(key: &str) -> &'static Comment {
    COMMENTS.iter().find(|item| item.key == key).unwrap()
}

struct Replies {
    thread: TreeCollection,
    collapsed: HashSet<SharedString>,
}

impl Replies {
    fn toggle(&mut self, key: SharedString, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
        cx.notify();
    }

    fn disclosure(&self, key: &SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let open = !self.collapsed.contains(key);
        let title = if open {
            "Hide Replies".to_owned()
        } else {
            match self.thread.descendants(key).len() {
                1 => "Show 1 Reply".to_owned(),
                count => format!("Show {count} Replies"),
            }
        };
        let action = key.clone();
        let selector = format!("toggle-{key}");
        Button::new()
            .aria_label(title.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(action.clone(), cx)))
            .render(move |props, _, _, _| {
                props
                    .apply(
                        div()
                            .h(px(24.))
                            .mt_1()
                            .flex()
                            .items_center()
                            .rounded_sm()
                            .bg(colors.surface_1)
                            .text_color(colors.muted)
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title.clone()),
                    )
                    .debug_selector(|| selector.clone())
                    .aria_expanded(open)
                    .hover(move |s| s.text_color(colors.ink).underline())
                    .focus_visible(styles::search_focus)
            })
    }

    fn article(&self, key: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let item = comment(&key);
        let colors = styles::colors();
        let level = self.thread.level(&key);
        let children = self.thread.children(Some(&key));
        let branch = !children.is_empty();
        let time = if level > DEEPEST {
            let parent = self.thread.parent(&key).unwrap();
            format!("to {}, {}", comment(parent).author, item.time)
        } else {
            item.time.to_owned()
        };
        let selector = format!("comment-{key}");
        let line = format!("line-{key}");
        let mut body = styles::stack()
            .flex_1()
            .min_w_0()
            .items_start()
            .gap(px(2.))
            .child(
                styles::row()
                    .min_h(px(28.))
                    .flex_wrap()
                    .gap_y_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(item.author))
                    .child(
                        styles::hint()
                            .id("time")
                            .role(Role::Label)
                            .aria_label(time.clone())
                            .child(time),
                    ),
            )
            .child(
                div()
                    .id("body")
                    .role(Role::Paragraph)
                    .aria_label(item.text)
                    .w_full()
                    .child(item.text),
            );
        if branch {
            body = body.child(self.disclosure(&key, cx));
            if !self.collapsed.contains(&key) {
                body = body.child(
                    div()
                        .id("replies")
                        .role(Role::Group)
                        .aria_label(format!("Replies to {}", item.author))
                        .flex()
                        .flex_col()
                        .self_stretch()
                        .gap_4()
                        .mt_2()
                        .when(level >= DEEPEST, |group| group.ml(px(-INDENT)))
                        .children(children.into_iter().map(|child| self.article(child, cx))),
                );
            }
        }
        div()
            .id(key.clone())
            .debug_selector(move || selector)
            .role(Role::Article)
            .aria_label(format!("{}, {}", item.author, item.time))
            .relative()
            .flex()
            .gap(px(10.))
            .w_full()
            .flex_none()
            .child(
                div()
                    .size(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .bg(colors.surface_1.blend(gpui::rgb(item.color).opacity(0.55)))
                    .child(item.author.chars().next().unwrap().to_string()),
            )
            .child(body)
            .when(branch && level < DEEPEST, |article| {
                article.child(
                    div()
                        .id("line")
                        .debug_selector(move || line)
                        .absolute()
                        .top(px(32.))
                        .bottom_0()
                        .left(px(8.))
                        .w(px(12.))
                        .px(px(5.))
                        .cursor_pointer()
                        .group("reply-line")
                        .child(
                            div()
                                .h_full()
                                .w_full()
                                .bg(colors.line_faint)
                                .group_hover("reply-line", move |s| s.bg(colors.line)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle(key.clone(), cx))),
                )
            })
            .into_any_element()
    }
}

impl Render for Replies {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        styles::stack()
            .id("comments")
            .debug_selector(|| "tree-behavior-demo".into())
            .role(Role::Region)
            .aria_label("Comments")
            .text_size(px(14.))
            .gap_6()
            .p_4()
            .rounded_lg()
            .shadow_sm()
            .bg(styles::colors().surface_1)
            .children(
                self.thread
                    .children(None)
                    .into_iter()
                    .map(|key| self.article(key, cx)),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Replies {
        thread: create_tree_collection(COMMENTS.iter().map(|item| TreeCollectionNode {
            key: item.key.into(),
            parent: item.parent.map(Into::into),
            branch: false,
        }))
        .unwrap(),
        collapsed: HashSet::from(["seeds".into()]),
    })
}
