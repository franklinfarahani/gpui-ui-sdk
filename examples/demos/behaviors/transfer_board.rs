// Adapted from UI SDK's transfer-board example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{App, Context, SharedString, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{
    DragScroll, MovePhase, TransferLists, TransferOptions, transfer_message,
};
use std::{cell::RefCell, rc::Rc};
const COLUMNS: [(&str, &str); 3] = [("todo", "To do"), ("doing", "Doing"), ("done", "Done")];
const BLOCKED: &str = "Billing";

fn card_tag(name: &str) -> &'static str {
    match name {
        "Search" => "Feature",
        BLOCKED => "Blocked",
        "Login" => "Bug",
        "Docs" => "Chore",
        "Icons" => "Design",
        _ => unreachable!(),
    }
}

fn finish(board: WeakEntity<Transfers>, name: SharedString) -> impl IntoElement {
    let label = format!("Move {name} to Done");
    let colors = styles::colors();
    div()
        .id("finish")
        .debug_selector({
            let label = label.clone();
            move || label.clone()
        })
        .role(gpui::Role::Button)
        .aria_label(label)
        .tab_stop(false)
        .cursor_pointer()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .hover(move |style| style.bg(colors.tint))
        .child(styles::check_icon())
        .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = board.update(cx, |board, cx| {
                if board
                    .transfer
                    .borrow_mut()
                    .r#move(&name, "done", 0, window, cx)
                {
                    cx.notify();
                }
            });
        })
}

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> gpui::Div {
    let colors = styles::colors();
    let mut lanes = styles::row().items_stretch().w_full();
    for (key, label) in COLUMNS {
        let (_, items) = lists.iter().find(|(list, _)| list == key).unwrap();
        let mut column = styles::stack()
            .gap_2()
            .flex_1()
            .min_h(px(160.))
            .rounded_lg()
            .bg(colors.tint)
            .p_2();
        for name in items {
            let moving = host.moving(name);
            let dragging = host.dragging(name);
            let board = cx.weak_entity();
            let name: SharedString = name.clone().into();
            let blocked = name == BLOCKED;
            let meta = styles::row()
                .gap_0()
                .h(px(20.))
                .justify_between()
                .text_xs()
                .text_color(colors.muted)
                .child(div().truncate().child(card_tag(&name)))
                .when(key != "done" && !blocked, |row| {
                    row.child(finish(board, name.clone()))
                });
            let card = div()
                .flex_none()
                .min_w_0()
                .rounded_md()
                .bg(colors.surface_1)
                .border_1()
                .border_color(colors.line)
                .p_2()
                .text_sm()
                .when(!blocked, |row| row.cursor_grab())
                .when(moving, |row| {
                    row.border_color(colors.ink).bg(colors.surface_2)
                })
                .when(dragging, |row| row.opacity(0.45))
                .child(div().truncate().child(name.clone()))
                .child(meta);
            column = column.child(host.item(&name, &name, &name, card, cx));
        }
        lanes = lanes.child(
            styles::stack()
                .flex_1()
                .gap_2()
                .min_w_0()
                .child(
                    styles::row()
                        .justify_between()
                        .px_1()
                        .text_sm()
                        .text_color(colors.muted)
                        .child(label)
                        .when(key == "doing", |row| {
                            row.child(div().text_xs().child("Max 2"))
                        }),
                )
                .child(host.list(key, label, column, cx)),
        );
    }
    lanes
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial: TransferLists = vec![
            ("done".into(), vec!["Icons".into()]),
            (
                "todo".into(),
                vec!["Search".into(), BLOCKED.into(), "Login".into()],
            ),
            ("doing".into(), vec!["Docs".into()]),
        ];
        let owner = Rc::new(RefCell::new(initial.clone()));
        let current = owner.clone();
        let accepted = owner.clone();
        let options = TransferOptions {
            key: Some(Box::new(move || current.borrow().clone())),
            set: Some(Box::new(move |lists, _| {
                owner.replace(lists.clone());
                true
            })),
            order: Some(Box::new(|| COLUMNS.map(|(key, _)| key.to_owned()).to_vec())),
            accepts: Some(Box::new(move |card, target| {
                target != "doing"
                    || accepted
                        .borrow()
                        .iter()
                        .find(|(id, _)| id == "doing")
                        .is_some_and(|(_, items)| {
                            items.iter().filter(|item| item.as_str() != card).count() < 2
                        })
            })),
            disabled: Some(Box::new(|name| name == BLOCKED)),
            list_label: Some(Box::new(|key| {
                COLUMNS
                    .iter()
                    .find(|(id, _)| *id == key)
                    .map(|(_, label)| label.to_string())
            })),
            message: Some(Box::new(|message| {
                if message.r#type == MovePhase::Drop {
                    format!("{} is in {} now.", message.label, message.list)
                } else {
                    transfer_message(message)
                }
            })),
            create_auto_scroll: DragScroll::Disabled,
            ..Default::default()
        };
        Transfers::new(initial, options, false, view)
    })
}
