// Adapted from UI SDK's tree-reorder-limits example (Apache-2.0).
use super::drag_tree_examples::{self, Example};
use crate::shared::styles;
use gpui::{App, Div, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{MovePhase, TreeReorderMessage, tree_reorder_message};

pub(super) fn count(key: &str) -> usize {
    match key {
        "Inbox" => 12,
        "Work" => 4,
        "Reports" => 2,
        "Drafts" => 1,
        "Personal" => 7,
        "Travel" => 3,
        _ => unreachable!("unknown limits folder"),
    }
}

pub(super) fn message(change: &TreeReorderMessage) -> String {
    if change.r#type == MovePhase::Drop {
        format!("{} moved, level {}.", change.label, change.level)
    } else {
        tree_reorder_message(change)
    }
}

pub(super) fn row(
    name: String,
    shift: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let c = styles::colors();
    let inbox = name == "Inbox";
    let path = if inbox {
        "M3 13L6 4H18L21 13V20H3ZM3 13H8L10 16H14L16 13H21"
    } else {
        "M2 6Q2 4 4 4H9L12 7H20Q22 7 22 9V18Q22 20 20 20H4Q2 20 2 18Z"
    };
    let count = count(&name);
    let actions = [false, true].map(|indent| {
        let action = if indent { "Indent" } else { "Outdent" };
        let label = format!("{action} {name}");
        let arrow = if indent {
            "M4 12H20M13 5L20 12L13 19"
        } else {
            "M20 12H4M11 5L4 12L11 19"
        };
        let shift = shift.clone();
        div()
            .id(action)
            .debug_selector(move || label.clone())
            .role(Role::Button)
            .aria_label(format!("{action} {name}"))
            .tab_stop(false)
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .text_color(c.muted)
            .cursor(gpui::CursorStyle::Arrow)
            .hover(move |s| {
                s.bg(c.surface_1)
                    .text_color(c.ink)
                    .border_1()
                    .border_color(c.ink)
            })
            .child(styles::Icon(arrow, 14.))
            .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                shift(indent, window, cx);
                cx.stop_propagation();
            })
    });
    styles::row()
        .w_full()
        .min_w_0()
        .child(div().text_color(c.muted).child(styles::Icon(path, 16.)))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .when(!inbox, |row| row.children(actions))
        .child(
            styles::hint()
                .min_w(px(16.))
                .text_right()
                .child(count.to_string()),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_tree_examples::open(Example::Limits, window, cx)
}
