// Adapted from UI SDK's tree reorder example (Apache-2.0).
use super::drag_tree_examples::{self, Example};
use crate::shared::styles;
use gpui::{App, Div, FontWeight, IntoElement, MouseButton, Role, Window, div, prelude::*, px};

pub(super) const KEYS: &str = "Enter opens a folder, and Right and Left show and hide the folders in it. Space picks up a folder with everything in it. Up and Down move it, Left and Right change its level, Space drops it and Escape puts it back.";

const FOLDER: &str = "M3 7a2 2 0 0 1 2-2h4l2 3h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z";
const FILE: &str =
    "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8ZM14 2v6h6M8 13h8M8 17h8";

pub(super) fn files(name: &str) -> &'static [&'static str] {
    match name {
        "Projects" => &["roadmap.md"],
        "Website" => &["home.md", "pricing.md", "about.md"],
        "Drafts" => &["new-menu.md"],
        "Launch" => &["checklist.md", "invites.md"],
        "Recipes" => &["shopping-list.md"],
        "Soups" => &["tomato.md", "leek-and-potato.md"],
        "Baking" => &["banana-bread.md"],
        "Travel" => &["packing-list.md", "tickets.md"],
        "Archive" => &[],
        _ => unreachable!("unknown folder {name}"),
    }
}

pub(super) fn pane(name: &str, path: String, stacked: bool) -> impl IntoElement {
    let colors = styles::colors();
    let title = name.to_owned();
    let entries = files(name);
    div()
        .id("folder-pane")
        .debug_selector(|| "folder-pane".to_owned())
        .role(Role::Region)
        .aria_label("Open folder")
        .flex()
        .flex_col()
        .min_w_0()
        .gap_1()
        .border_color(colors.line_faint)
        .when(stacked, |pane| {
            pane.w_full()
                .flex_none()
                .min_h(px(152.))
                .border_t_1()
                .py_3()
                .px_4()
        })
        .when(!stacked, |pane| pane.flex_1().border_l_1().py_4().px_6())
        .child(
            styles::hint()
                .debug_selector({
                    let path = path.clone();
                    move || format!("folder-path-{path}")
                })
                .child(path),
        )
        .child(
            div()
                .debug_selector({
                    let title = title.clone();
                    move || format!("folder-title-{title}")
                })
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(16.))
                .child(title),
        )
        .when(entries.is_empty(), |pane| {
            pane.child(
                styles::hint()
                    .debug_selector(|| "No files yet.".to_owned())
                    .mt_3()
                    .child("No files yet."),
            )
        })
        .when(!entries.is_empty(), |pane| {
            pane.child(div().id("folder-files").role(Role::List).mt_2().children(
                entries.iter().map(|&file| {
                    div()
                        .id(file)
                        .debug_selector(move || file.to_owned())
                        .role(Role::ListItem)
                        .aria_label(file)
                        .flex()
                        .items_center()
                        .min_h(px(32.))
                        .gap_2()
                        .border_t_1()
                        .border_color(colors.line_faint)
                        .child(
                            div()
                                .text_color(colors.muted)
                                .child(styles::Icon(FILE, 16.)),
                        )
                        .child(div().min_w_0().child(file))
                }),
            ))
        })
}

pub(super) fn row(
    name: String,
    expanded: Option<bool>,
    toggle: impl Fn(&mut App) + 'static,
) -> Div {
    let colors = styles::colors();
    let count = files(&name).len();
    let disclosure = div()
        .flex_none()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .text_color(colors.muted);
    let disclosure = if let Some(expanded) = expanded {
        disclosure
            .id("folder-disclosure")
            .debug_selector({
                let name = name.clone();
                move || format!("Toggle {name}")
            })
            .hover(move |s| s.bg(colors.surface_2).text_color(colors.ink))
            .child(styles::Icon(
                if expanded {
                    "m6 9 6 6 6-6"
                } else {
                    "m9 18 6-6-6-6"
                },
                16.,
            ))
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                toggle(cx);
            })
            .into_any_element()
    } else {
        disclosure.into_any_element()
    };
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(disclosure)
        .child(
            div()
                .text_color(colors.muted)
                .child(styles::Icon(FOLDER, 16.)),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            styles::hint()
                .flex_none()
                .text_size(px(12.))
                .child(count.to_string()),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_tree_examples::open(Example::Folders, window, cx)
}
