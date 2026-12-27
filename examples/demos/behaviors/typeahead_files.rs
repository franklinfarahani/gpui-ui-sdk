// Adapted from UI SDK's typeahead-files example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, KeyDownEvent, Render, Role, ScrollHandle, Window,
    div, prelude::*, px, svg,
};
use gpui_ui_sdk::{
    kernel::id_part,
    text::{Typeahead, create_typeahead, is_typeahead_key},
};
use std::time::Duration;

const FILES: [(&str, &str, &str); 8] = [
    ("Invoices", "Folder", "12 items"),
    ("New Folder", "Folder", "0 items"),
    ("New Logo.png", "Image", "1.2 MB"),
    ("Notes.txt", "Text", "4 KB"),
    ("Photos", "Folder", "86 items"),
    ("Plan.pdf", "Document", "310 KB"),
    ("Poster.png", "Image", "2.4 MB"),
    ("Report.pdf", "Document", "96 KB"),
];

struct FolderView {
    selected: usize,
    focus: FocusHandle,
    scroll: ScrollHandle,
    typeahead: Typeahead,
    elapsed: Box<dyn Fn() -> Duration>,
}

impl FolderView {
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.selected != index {
            self.selected = index;
            self.scroll.scroll_to_item(index);
            cx.notify();
        }
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let next = match key {
            "escape" => {
                self.typeahead.reset();
                return;
            }
            "down" => Some((self.selected + 1).min(FILES.len() - 1)),
            "up" => Some(self.selected.saturating_sub(1)),
            "home" => Some(0),
            "end" => Some(FILES.len() - 1),
            _ if is_typeahead_key(event) => {
                let glyph = event.keystroke.key_char.as_deref().unwrap_or(key);
                let character = if glyph == "space" {
                    ' '
                } else {
                    glyph.chars().next().unwrap()
                };
                self.typeahead.search(
                    &FILES.map(|(name, _, _)| name),
                    Some(self.selected),
                    character,
                    (self.elapsed)(),
                )
            }
            _ => return,
        };
        window.prevent_default();
        if let Some(index) = next {
            self.select(index, cx);
        }
    }
}

fn columns(show_kind: bool, name: Div, kind: &'static str, size: &'static str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .px_2()
        .h(px(28.))
        .child(
            name.flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .debug_selector(|| "file-name".into()),
        )
        .when(show_kind, |row| {
            row.child(
                div()
                    .w(px(96.))
                    .flex_none()
                    .text_color(styles::colors().muted)
                    .debug_selector(|| "file-kind".into())
                    .child(kind),
            )
        })
        .child(
            div()
                .w(px(72.))
                .flex_none()
                .text_right()
                .text_color(styles::colors().muted)
                .debug_selector(|| "file-size".into())
                .child(size),
        )
}

fn file_icon(kind: &str) -> impl IntoElement {
    let path = match kind {
        "Folder" => {
            "M20 20H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h4l2 2h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2Z"
        }
        "Image" => "M3 3h18v18H3zM3 17l5-5 4 4 4-6 5 7M8 8h.01",
        "Text" => "M6 2h8l4 4v16H6zM14 2v6h4M9 12h6m-6 4h6",
        _ => "M6 2h8l4 4v16H6zM14 2v6h4",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(15.))
        .text_color(styles::colors().ink)
        .flex_none()
}

impl Render for FolderView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let show_kind = window.viewport_size().width >= px(384.);
        let focused = self.focus.is_focused(window);
        let rows = FILES
            .iter()
            .enumerate()
            .map(|(index, &(name, kind, size))| {
                let selected = self.selected == index;
                columns(
                    show_kind,
                    styles::row()
                        .child(file_icon(kind))
                        .child(div().truncate().child(name)),
                    kind,
                    size,
                )
                .id(format!("file-{}", id_part(name)))
                .debug_selector(move || name.into())
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(selected)
                .border_1()
                .border_color(gpui::transparent_black())
                .when(selected, |row| {
                    row.bg(colors.tint)
                        .aria_active_descendant()
                        .when(focused, |row| row.border_color(colors.ink))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.select(index, cx);
                }))
            });
        div()
            .w_full()
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .child(
                styles::row()
                    .justify_between()
                    .px_2()
                    .h(px(32.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Documents"))
                    .child(styles::hint().child(format!("{} items", FILES.len()))),
            )
            .child(
                columns(show_kind, div().child("Name"), "Kind", "Size")
                    .id("file-list-columns")
                    .text_color(colors.muted)
                    .border_b_1()
                    .border_color(colors.line)
                    .a11y_synthetic_children(|a11y| a11y.parent_node().set_hidden()),
            )
            .child(
                div()
                    .id("typeahead-list")
                    .track_focus(&self.focus)
                    .tab_stop(true)
                    .role(Role::ListBox)
                    .aria_label("Documents")
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .max_h(px(224.))
                    .on_key_down(cx.listener(Self::keydown))
                    .children(rows),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let executor = cx.background_executor().clone();
        let start = executor.now();
        FolderView {
            selected: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            typeahead: create_typeahead(Some(Duration::from_millis(1000))),
            elapsed: Box::new(move || executor.now().saturating_duration_since(start)),
        }
    })
}
