// Adapted from UI SDK's transfer-meals example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{
    App, Context, Div, FontWeight, KeyDownEvent, Window, canvas, div, point, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{DragScroll, Transfer, TransferLists, TransferOptions};
use std::{cell::RefCell, rc::Rc};

const DAYS: [(&str, &str, &[&str]); 5] = [
    ("mon", "Monday", &["soup", "salad"]),
    ("tue", "Tuesday", &["tacos"]),
    ("wed", "Wednesday", &[]),
    ("thu", "Thursday", &["curry", "pasta"]),
    ("fri", "Friday", &["pizza"]),
];
const ROOM: usize = 2;

fn dish(key: &str) -> (&'static str, usize) {
    match key {
        "soup" => ("Tomato soup", 25),
        "salad" => ("Greek salad", 10),
        "tacos" => ("Bean tacos", 20),
        "curry" => ("Veggie curry", 40),
        "pasta" => ("Lemon pasta", 15),
        "pizza" => ("Pizza night", 35),
        _ => unreachable!("unknown dish {key}"),
    }
}

fn fits(items: &[String], dish: &str) -> bool {
    items.iter().filter(|other| other.as_str() != dish).count() < ROOM
}

fn carry(transfer: &mut Transfer, key: &str, event: &KeyDownEvent) -> bool {
    let step = match event.keystroke.key.as_str() {
        "up" => -1,
        "down" => 1,
        _ => return false,
    };
    let Some(draft) = transfer
        .draft()
        .filter(|draft| draft.key == key && !draft.keys.is_empty() && !draft.pointer)
    else {
        return false;
    };
    let Some((from, (_, items))) = draft
        .lists
        .iter()
        .enumerate()
        .find(|(_, (_, items))| items.iter().any(|item| item == key))
    else {
        return false;
    };
    let edge = if step < 0 {
        items.first()
    } else {
        items.last()
    };
    if edge.is_none_or(|item| item != key) {
        return false;
    }

    // Snapshot the destinations before moving, since each proposal can change the draft.
    let destinations: Vec<_> = std::iter::successors(from.checked_add_signed(step), |at| {
        at.checked_add_signed(step)
    })
    .map_while(|at| draft.lists.get(at))
    .map(|(day, items)| (day.clone(), if step < 0 { items.len() } else { 0 }))
    .collect();
    for (day, index) in destinations {
        if transfer.move_to(&day, index) {
            break;
        }
    }
    true
}

fn stripes(color: gpui::Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            let width = f32::from(area.size.width);
            let height = f32::from(area.size.height);
            let mut offset = -height;
            while offset < width {
                let start = 0.0_f32.max(-offset);
                let end = height.min(width - offset);
                let mut stripe = gpui::PathBuilder::stroke(px(1.));
                stripe.move_to(area.origin + point(px(offset + start), px(height - start)));
                stripe.line_to(area.origin + point(px(offset + end), px(height - end)));
                if let Ok(path) = stripe.build() {
                    window.paint_path(path, color);
                }
                offset += 9.9;
            }
        },
    )
    .absolute()
    .inset_0()
}

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> Div {
    let colors = styles::colors();
    let transfer = host.transfer.borrow();
    let pickup = transfer.draft().filter(|draft| !draft.keys.is_empty());
    let mut plan = div()
        .id("meal-plan")
        .role(gpui::Role::Group)
        .aria_label("Dinner plan")
        .w_full()
        .flex()
        .flex_col()
        .rounded_lg()
        .bg(colors.surface_1);
    for (index, (key, day, _)) in DAYS.into_iter().enumerate() {
        let items = &lists
            .iter()
            .find(|(id, _)| id == key)
            .expect("day has a list")
            .1;
        let full = pickup.is_some_and(|draft| {
            transfer
                .committed()
                .iter()
                .find(|(id, _)| id == key)
                .is_some_and(|(_, committed)| !fits(committed, &draft.key))
        });
        let mut rows = styles::stack()
            .relative()
            .flex_1()
            .min_w_0()
            .gap_1()
            .min_h(px(76.))
            .p_2()
            .when(full, |rows| rows.child(stripes(colors.line)));
        if items.is_empty() {
            rows = rows.child(
                div()
                    .h(px(28.))
                    .rounded_md()
                    .border_1()
                    .border_dashed()
                    .border_color(colors.line),
            );
        }
        for key in items {
            let (name, minutes) = dish(key);
            let duration = format!("{minutes} min");
            let row = styles::row()
                .h(px(28.))
                .flex_none()
                .min_w_0()
                .justify_between()
                .rounded_md()
                .border_1()
                .border_color(colors.tint)
                .bg(colors.tint)
                .hover(move |style| style.border_color(colors.ink))
                .cursor_grab()
                .px_2()
                .text_sm()
                .when(host.moving(key), |row| {
                    row.border_color(colors.ink).bg(colors.surface_2)
                })
                .when(host.dragging(key), |row| row.opacity(0.5))
                .child(div().min_w_0().truncate().child(name))
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(colors.muted)
                        .child(duration.clone()),
                );
            rows = rows.child(host.item(key, &format!("{name} {duration}"), name, row, cx));
        }
        plan = plan.child(
            styles::row()
                .gap_0()
                .items_stretch()
                .when(index + 1 < DAYS.len(), |row| {
                    row.border_b_1().border_color(colors.line)
                })
                .child(
                    div()
                        .w(px(64.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .pl_3()
                        .pt_3()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(&day[..3])
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.muted)
                                .child(format!("{} of {ROOM}", items.len())),
                        ),
                )
                .child(host.list(key, day, rows, cx)),
        );
    }
    div().child(plan)
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial: TransferLists = DAYS
            .map(|(key, _, items)| {
                (
                    key.to_owned(),
                    items.iter().map(|dish| (*dish).to_owned()).collect(),
                )
            })
            .to_vec();
        let owner = Rc::new(RefCell::new(initial.clone()));
        let current = owner.clone();
        let accepted = owner.clone();
        let options = TransferOptions {
            key: Some(Box::new(move || current.borrow().clone())),
            set: Some(Box::new(move |lists, _| {
                owner.replace(lists.clone());
                true
            })),
            order: Some(Box::new(|| DAYS.map(|(key, _, _)| key.to_owned()).to_vec())),
            accepts: Some(Box::new(move |dish, day| {
                accepted
                    .borrow()
                    .iter()
                    .find(|(id, _)| id == day)
                    .is_some_and(|(_, items)| fits(items, dish))
            })),
            label: Some(Box::new(|key| Some(dish(key).0.to_owned()))),
            list_label: Some(Box::new(|key| {
                DAYS.iter()
                    .find(|day| day.0 == key)
                    .map(|day| day.1.to_owned())
            })),
            create_auto_scroll: DragScroll::Disabled,
            ..Default::default()
        };
        Transfers::new(initial, options, true, view).with_carry(carry)
    })
}
