// Adapted from UI SDK's tree reorder example (Apache-2.0).
use super::drag_tree_examples::{self, Example};
use crate::shared::styles;
use gpui::{App, Div, FontWeight, IntoElement, Role, Stateful, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    drag_and_drop::{
        MovePhase, TreeReorderMessage, TreeReorderRow, subtree_end, tree_reorder_message,
    },
};

pub(super) const KEYS: &str = "Space picks up a layer with the layers inside it. Up and Down move it, Left and Right change its level, Space drops it and Escape puts it back. A locked layer stays where it is.";

const FRAME: &str = "M22 6H2m20 12H2M6 2v20M18 2v20";
const LOCK: &str = "M6 11h12a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2Zm2 0V7a4 4 0 0 1 8 0v4";

pub(super) fn message(change: &TreeReorderMessage) -> String {
    if change.r#type == MovePhase::Drop {
        format!(
            "{} is now {} of {} in {}.",
            change.label,
            change.position,
            change.total,
            change.parent.as_deref().unwrap_or("the page")
        )
    } else {
        tree_reorder_message(change)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Up,
    Down,
    Lock,
}

pub(super) fn destination(
    rows: &[TreeReorderRow<String>],
    selected: &str,
    action: Action,
) -> Option<(Option<String>, usize)> {
    let at = rows.iter().position(|r| r.key == selected)?;
    let depth = rows[at].depth;
    let sibling = match action {
        Action::Up => (0..at).rev().find(|&i| rows[i].depth <= depth)?,
        Action::Down => subtree_end(rows, at),
        Action::Lock => return None,
    };
    if rows.get(sibling)?.depth != depth {
        return None;
    }
    let before = if action == Action::Up {
        sibling
    } else {
        subtree_end(rows, sibling)
    };
    Some((rows.get(before).map(|row| row.key.clone()), depth))
}

pub(super) fn controls(
    rows: &[TreeReorderRow<String>],
    selected: &str,
    locked: bool,
    activate: impl Fn(Action, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let colors = styles::colors();
    styles::row().flex_wrap().children(
        [
            ("Move Up", Action::Up),
            ("Move Down", Action::Down),
            ("Lock", Action::Lock),
        ]
        .map(|(label, action)| {
            let toggle = action == Action::Lock;
            let disabled = !toggle && (locked || destination(rows, selected, action).is_none());
            let activate = activate.clone();
            Button::new()
                .id(label)
                .aria_label(label)
                .disabled(disabled)
                .focusable_when_disabled(true)
                .on_click(move |_, window, cx| activate(action, window, cx))
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .h(px(30.))
                                .px_3()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .bg(colors.surface_1)
                                .when(locked && toggle, |s| {
                                    s.bg(colors.tint).border_color(colors.ink)
                                })
                                .when(disabled, |s| s.opacity(0.5))
                                .child(label),
                        )
                        .debug_selector(move || label.to_owned())
                        .when(toggle, |s| s.aria_toggled(gpui::Toggled::from(locked)))
                        .when(!disabled, |s| s.hover(move |style| style.bg(colors.tint)))
                        .focus_visible(styles::search_focus)
                })
        }),
    )
}

pub(super) fn row(name: String, locked: bool) -> Div {
    let colors = styles::colors();
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_color(colors.muted)
                .child(styles::Icon(FRAME, 16.)),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .when(locked, |row| {
            row.child(
                div()
                    .text_color(colors.muted)
                    .child(styles::Icon(LOCK, 12.)),
            )
        })
}

fn frames(
    rows: &[TreeReorderRow<String>],
    mut start: usize,
    end: usize,
    selected: &str,
    top_level: bool,
) -> Vec<Stateful<Div>> {
    let colors = styles::colors();
    let mut frames = Vec::new();
    while start < end {
        let name = &rows[start].key;
        let next = subtree_end(rows, start);
        let current = name == selected;
        frames.push(
            div()
                .id(name.clone())
                .debug_selector({
                    let name = name.clone();
                    move || format!("frame-{name}")
                })
                .flex()
                .flex_wrap()
                .content_start()
                .gap(px(6.))
                .min_w_0()
                .min_h(px(30.))
                .p(px(6.))
                .rounded(px(4.))
                .bg(colors.surface_1)
                .border_color(if current { colors.ink } else { colors.line })
                .when(current, |frame| frame.border_2().p(px(5.)))
                .when(!current, |frame| frame.border_1())
                .when(top_level, |frame| frame.flex_grow_1().flex_shrink_0())
                .when(!top_level, |frame| frame.flex_grow_1().flex_basis(px(48.)))
                .child(
                    div()
                        .w_full()
                        .flex_none()
                        .truncate()
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .text_color(if current { colors.ink } else { colors.muted })
                        .when(current, |title| title.font_weight(FontWeight::MEDIUM))
                        .child(name.clone()),
                )
                .children(self::frames(rows, start + 1, next, selected, false)),
        );
        start = next;
    }
    frames
}

pub(super) fn canvas(
    rows: &[TreeReorderRow<String>],
    selected: &str,
    stacked: bool,
) -> impl IntoElement {
    div()
        .id("layer-canvas")
        .debug_selector(|| "layer-canvas".to_owned())
        .role(Role::Image)
        .aria_label("Page layout")
        .flex()
        .flex_col()
        .gap(px(6.))
        .min_w_0()
        .p_3()
        .bg(styles::colors().tint)
        .when(stacked, |canvas| canvas.w_full().flex_none())
        .when(!stacked, |canvas| canvas.flex_grow_1().flex_basis(px(224.)))
        .children(frames(rows, 0, rows.len(), selected, true))
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_tree_examples::open(Example::Layers, window, cx)
}
