// Adapted from UI SDK's tree-explorer example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, FontWeight, KeyDownEvent, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusItem, create_roving_focus},
    kernel::{Parts, commit},
    lists::{TreeCollection, create_tree_collection, tree_data_nodes, tree_from_paths},
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

const FILES: &[(&str, &str)] = &[
    ("src/components/header.tsx", "2.1 KB"),
    ("src/components/footer.tsx", "0.9 KB"),
    ("src/lib/date.ts", "1.8 KB"),
    ("src/lib/prices.ts", "0.6 KB"),
    ("src/pages/index.tsx", "3.4 KB"),
    ("src/pages/menu.tsx", "5.2 KB"),
    ("public/logo.svg", "4.2 KB"),
    ("public/photos/bread.jpg", "182 KB"),
    ("public/photos/cake.jpg", "236 KB"),
    ("README.md", "2.6 KB"),
    ("settings.json", "0.4 KB"),
];

fn name(key: &str) -> &str {
    key.rsplit('/').next().unwrap()
}

fn kind(key: &str) -> &'static str {
    match key.rsplit('.').next().unwrap() {
        "tsx" => "Page code",
        "ts" => "Code",
        "svg" => "Vector image",
        "jpg" => "Photo",
        "md" => "Text",
        "json" => "Settings",
        _ => "Folder",
    }
}

struct Explorer {
    tree: TreeCollection,
    selected: Rc<RefCell<SharedString>>,
    expanded: Vec<SharedString>,
    parts: Parts,
    bindings: HashMap<SharedString, Subscription>,
    roving: RovingFocus<()>,
    typeahead: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
}

impl Explorer {
    fn toggle(&mut self, key: &SharedString) {
        if let Some(index) = self.expanded.iter().position(|value| value == key) {
            self.expanded.remove(index);
        } else {
            self.expanded.push(key.clone());
        }
    }

    fn choose(&mut self, key: SharedString) {
        if self.tree.is_branch(&key) {
            self.toggle(&key);
        }
        self.selected.replace(key);
    }

    fn keydown(
        &mut self,
        item: &RovingFocusItem<()>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        let m = stroke.modifiers;
        if window.default_prevented() || m.alt || m.control || m.platform {
            return;
        }
        let key = &item.key;
        let open = self.expanded.contains(key);
        let now = (self.elapsed)();
        let glyph = stroke.key_char.as_deref().unwrap_or(&stroke.key);
        match stroke.key.as_str() {
            "right" if open => {
                if let Some(child) = self.tree.children(Some(key)).into_iter().next() {
                    self.roving.focus(Some(child), window, cx);
                }
            }
            "right" => {
                if self.tree.is_branch(key) {
                    self.toggle(key);
                }
            }
            "left" if open => self.toggle(key),
            "left" => {
                if let Some(parent) = self.tree.parent(key) {
                    self.roving.focus(Some(parent.clone()), window, cx);
                }
            }
            "enter" => self.choose(key.clone()),
            "space" if !self.typeahead.active(now) => self.choose(key.clone()),
            _ if glyph == "*" => {
                for sibling in self.tree.children(self.tree.parent(key)) {
                    if self.tree.is_branch(&sibling) && !self.expanded.contains(&sibling) {
                        self.expanded.push(sibling);
                    }
                }
            }
            _ if self
                .roving
                .keydown(event, item.el.focus(), false, window, cx)
                .is_some() => {}
            _ if is_typeahead_key(event) => {
                let shown = self.tree.visible(&self.expanded);
                let names = shown.iter().map(|key| name(key)).collect::<Vec<_>>();
                let current = shown.iter().position(|row| row == key);
                let ch = if glyph == "space" {
                    ' '
                } else {
                    glyph.chars().next().unwrap()
                };
                if let Some(next) = self.typeahead.search(&names, current, ch, now) {
                    self.roving.focus(Some(shown[next].clone()), window, cx);
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn row(&self, item: RovingFocusItem<()>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let key = item.key.clone();
        let branch = self.tree.is_branch(&key);
        let open = self.expanded.contains(&key);
        let selected = *self.selected.borrow() == key;
        let level = self.tree.level(&key);
        let position = self.tree.position(&key);
        let label = name(&key).to_owned();
        let selector = format!("explorer-{key}");
        let tab = self.roving.tab_index(&item) == 0;
        let offset = 16. * (level - 1) as f32 + if branch { 6. } else { 28. };
        styles::row()
            .id(key.clone())
            .debug_selector(move || selector)
            .role(Role::TreeItem)
            .aria_label(label.clone())
            .aria_level(level)
            .aria_position_in_set(position.index)
            .aria_size_of_set(position.size)
            .aria_selected(selected)
            .when(branch, |row| row.aria_expanded(open))
            .track_focus(&item.el.focus().clone().tab_stop(tab))
            .tab_stop(tab)
            .flex_none()
            .w_full()
            .h(px(28.))
            .pl(px(offset - 2.))
            .pr_2()
            .gap(px(6.))
            .rounded_md()
            .border_2()
            .border_color(gpui::transparent_black())
            .when_else(
                selected,
                |row| row.bg(colors.option_fill).font_weight(FontWeight::MEDIUM),
                |row| row.hover(move |s| s.bg(colors.tint)),
            )
            .focus_visible(move |s| s.border_color(colors.ink))
            .when(branch, |row| {
                row.child(div().text_color(colors.muted).child(styles::Icon(
                    if open { "M6 9l6 6 6-6" } else { "M9 6l6 6-6 6" },
                    16.,
                )))
            })
            .child(
                div()
                    .text_color(if selected { colors.ink } else { colors.muted })
                    .child(file_icon(&label, branch, open, 16.)),
            )
            .child(div().min_w_0().truncate().child(label))
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.keydown(&item, event, window, cx)),
            )
            .on_click(cx.listener(move |this, event, _, cx| {
                if !matches!(event, gpui::ClickEvent::Keyboard(_)) {
                    this.choose(key.clone());
                    cx.notify();
                }
            }))
    }

    fn details(&self) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let key = self.selected.borrow();
        let label = name(&key).to_owned();
        let branch = self.tree.is_branch(&key);
        let ancestors = self.tree.ancestors(&key);
        let path = std::iter::once("website")
            .chain(ancestors.iter().map(|key| name(key)))
            .collect::<Vec<_>>()
            .join(" / ");
        let size = if branch {
            match self
                .tree
                .descendants(&key)
                .iter()
                .filter(|child| !self.tree.is_branch(child))
                .count()
            {
                0 => "Empty".to_owned(),
                1 => "1 file".to_owned(),
                n => format!("{n} files"),
            }
        } else {
            FILES
                .iter()
                .find(|(path, _)| *path == key.as_ref())
                .unwrap()
                .1
                .to_owned()
        };
        styles::stack()
            .id("details")
            .role(Role::Region)
            .aria_label("Details")
            .p_4()
            .gap_1()
            .bg(colors.tint)
            .child(
                div()
                    .mb_2()
                    .text_color(colors.muted)
                    .child(file_icon(&label, branch, false, 32.)),
            )
            .child(
                div()
                    .id("name")
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label(label.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_lg()
                    .child(label),
            )
            .child(
                styles::hint()
                    .id("path")
                    .role(Role::Label)
                    .aria_label(path.clone())
                    .child(path),
            )
            .child(
                styles::stack().mt_3().gap_1().children(
                    [
                        ("Kind", kind(&key)),
                        (if branch { "Contents" } else { "Size" }, &size),
                    ]
                    .map(|(title, value)| {
                        styles::row()
                            .id(title)
                            .role(Role::Label)
                            .aria_label(format!("{title} {value}"))
                            .child(styles::hint().w(px(68.)).child(title))
                            .child(value.to_owned())
                    }),
                ),
            )
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.tree.visible(&self.expanded);
        self.parts.begin_frame();
        self.bindings.retain(|key, _| shown.contains(key));
        for key in shown.iter() {
            let part = self.parts.join("item", key, cx.entity_id(), cx);
            self.bindings.entry(key.clone()).or_insert_with(|| {
                commit(&part, Rc::new(()));
                self.roving.bind(part, window, cx)
            });
        }
        self.roving.check();
        let colors = styles::colors();
        let stacked = window.viewport_size().width < px(448.);
        div()
            .id("explorer")
            .debug_selector(|| "tree-behavior-demo".into())
            .flex()
            .w_full()
            .min_h(px(320.))
            .rounded_lg()
            .overflow_hidden()
            .shadow_sm()
            .bg(colors.surface_1)
            .text_size(px(14.))
            .when(stacked, |root| root.flex_col())
            .child(
                styles::stack()
                    .id("files")
                    .role(Role::Tree)
                    .aria_label("Files")
                    .when(!stacked, |tree| tree.flex_1().min_w_0())
                    .gap(px(1.))
                    .p_2()
                    .children(
                        self.roving
                            .items()
                            .into_iter()
                            .map(|item| self.row(item, cx)),
                    ),
            )
            .child(
                div()
                    .bg(colors.tint)
                    .when(!stacked, |panel| panel.flex_1().min_w_0())
                    .child(self.details()),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let items = tree_from_paths(FILES.iter().map(|(path, _)| *path).chain(["drafts/"]));
        let tree =
            create_tree_collection(tree_data_nodes(&items).into_iter().map(|(node, _)| node))
                .unwrap();
        let selected = Rc::new(RefCell::new(SharedString::from("src/lib/date.ts")));
        let preferred = selected.clone();
        let mut options = spatial_examples::options("item");
        options.preferred = Some(Rc::new(move |item| item.key == *preferred.borrow()));
        let executor = cx.background_executor().clone();
        let start = executor.now();
        Explorer {
            tree,
            selected,
            expanded: vec!["src".into(), "src/lib".into()],
            parts: Parts::default(),
            bindings: HashMap::new(),
            roving: create_roving_focus(options),
            typeahead: create_typeahead(None),
            elapsed: Box::new(move || executor.now().duration_since(start)),
        }
    })
}

fn file_icon(name: &str, branch: bool, open: bool, size: f32) -> impl IntoElement + use<> {
    let path = if branch {
        if open {
            "M3 18V7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v1M3 18l3-7h16l-3 7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"
        } else {
            "M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"
        }
    } else {
        match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("jpg" | "svg") => {
                "M5 2H14L19 7V22H5ZM14 2V7H19M5 18L10 13L14 17L17 14L19 16M10 9H10.01"
            }
            Some("json") => {
                "M5 2H14L19 7V22H5ZM14 2V7H19M12 9v2m0 6v2m-5-5h2m6 0h2M8.5 10.5l1.4 1.4m4.2 4.2 1.4 1.4m0-7-1.4 1.4m-4.2 4.2-1.4 1.4M15 14a3 3 0 1 1-6 0 3 3 0 1 1 6 0"
            }
            Some("md") => "M5 2H14L19 7V22H5ZM14 2V7H19M9 12H15M9 16H15",
            _ => "M5 2H14L19 7V22H5ZM14 2V7H19M10 11l-2 3 2 3m4-6 2 3-2 3",
        }
    };
    styles::Icon(path, size)
}
