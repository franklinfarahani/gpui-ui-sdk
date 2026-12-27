// Adapted from UI SDK's auto-scroll-board example (Apache-2.0).
use super::transfer_examples::Transfers;
use crate::shared::styles;
use gpui::{App, Context, Div, IntoElement, ScrollHandle, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{
    AutoScrollOptions, DragScroll, ScrollTarget, TransferLists, TransferOptions,
};
use std::rc::Rc;

const DAYS: &[(&str, &str, &[&str])] = &[
    (
        "mon",
        "Monday",
        &["plants", "standup", "menu", "plumber", "swim", "report"],
    ),
    ("tue", "Tuesday", &["groceries", "piano"]),
    ("wed", "Wednesday", &["laundry", "dentist"]),
    ("thu", "Thursday", &["bills"]),
    ("fri", "Friday", &["kitchen", "movie"]),
    ("sat", "Saturday", &["market", "ride"]),
    ("sun", "Sunday", &["prep"]),
];

fn task(key: &str) -> (&'static str, &'static str) {
    match key {
        "plants" => ("Water the plants", "Home"),
        "standup" => ("Team standup", "Work"),
        "menu" => ("Plan the menu", "Home"),
        "plumber" => ("Call the plumber", "Errand"),
        "swim" => ("Swim practice", "Health"),
        "report" => ("Send the report", "Work"),
        "groceries" => ("Grocery run", "Errand"),
        "piano" => ("Piano lesson", "Fun"),
        "laundry" => ("Laundry", "Home"),
        "dentist" => ("Dentist", "Health"),
        "bills" => ("Pay the bills", "Errand"),
        "kitchen" => ("Clean the kitchen", "Home"),
        "movie" => ("Movie night", "Fun"),
        "market" => ("Farmers market", "Errand"),
        "ride" => ("Bike ride", "Health"),
        "prep" => ("Meal prep", "Home"),
        _ => unreachable!("the plan only contains its initial tasks"),
    }
}

#[derive(Clone)]
pub(super) struct WeekScroll {
    pub(super) board: ScrollHandle,
    days: Vec<ScrollHandle>,
}

impl WeekScroll {
    pub(super) fn day(&self, key: &str) -> &ScrollHandle {
        &self.days[DAYS.iter().position(|day| day.0 == key).expect("known day")]
    }

    pub(super) fn reveal(&self, lists: &TransferLists, key: &str) {
        for (index, (day, items)) in lists.iter().enumerate() {
            if let Some(row) = items.iter().position(|item| item == key) {
                self.board.scroll_to_item(index);
                self.day(day).scroll_to_item(row);
                break;
            }
        }
    }

    fn scrolling(&self) -> DragScroll {
        let scroll = self.clone();
        DragScroll::Custom(
            AutoScrollOptions {
                edge: px(40.),
                speed: px(12.),
                ..Default::default()
            },
            Rc::new(move |point, _, _| {
                if !scroll.board.bounds().contains(&point) {
                    return None;
                }
                let mut path = Vec::with_capacity(2);
                if let Some((index, day)) = scroll
                    .days
                    .iter()
                    .enumerate()
                    .find(|(_, day)| day.bounds().contains(&point))
                {
                    path.push(ScrollTarget {
                        id: index + 1,
                        handle: day.clone(),
                        inset: Default::default(),
                    });
                }
                path.push(ScrollTarget {
                    id: 0,
                    handle: scroll.board.clone(),
                    inset: Default::default(),
                });
                Some(path)
            }),
        )
    }
}

fn view(host: &Transfers, lists: &TransferLists, cx: &Context<Transfers>) -> Div {
    let colors = styles::colors();
    let mut board = styles::row()
        .w_full()
        .h(px(320.))
        .items_stretch()
        .gap_2()
        .p_2();
    for (key, label, _) in DAYS.iter().copied() {
        let items = &lists.iter().find(|(id, _)| id == key).expect("known day").1;
        let mut column = styles::stack().flex_1().min_h_0().gap_2().p_2();
        for item in items {
            let (title, kind) = task(item);
            let card = styles::stack()
                .flex_none()
                .gap(px(2.))
                .py_2()
                .px_3()
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .bg(colors.surface_1)
                .text_sm()
                .cursor_grab()
                .hover(move |row| row.border_color(colors.ink))
                .when(host.moving(item), |row| {
                    row.bg(colors.surface_2).border_color(colors.ink)
                })
                .when(host.dragging(item), |row| {
                    row.bg(colors.tint).text_color(colors.muted)
                })
                .child(div().child(title))
                .child(div().text_xs().text_color(colors.muted).child(kind));
            column = column.child(host.item(item, &format!("{title}, {kind}"), title, card, cx));
        }
        board = board.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_none()
                .w(px(152.))
                .min_h_0()
                .rounded_lg()
                .bg(colors.tint)
                .child(
                    styles::row()
                        .flex_none()
                        .justify_between()
                        .pt_1()
                        .px_2()
                        .child(label)
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors.muted)
                                .child(items.len().to_string()),
                        ),
                )
                .child(host.list(key, label, column, cx)),
        );
    }
    board
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let scroll = WeekScroll {
            board: ScrollHandle::new(),
            days: DAYS.iter().map(|_| ScrollHandle::new()).collect(),
        };
        let initial = DAYS
            .iter()
            .map(|&(id, _, items)| {
                (
                    id.to_owned(),
                    items.iter().map(|item| (*item).to_owned()).collect(),
                )
            })
            .collect();
        let options = TransferOptions {
            order: Some(Box::new(|| {
                DAYS.iter().map(|day| day.0.to_owned()).collect()
            })),
            label: Some(Box::new(|item| Some(task(item).0.to_owned()))),
            list_label: Some(Box::new(|key| {
                DAYS.iter()
                    .find(|day| day.0 == key)
                    .map(|day| day.1.to_owned())
            })),
            create_auto_scroll: scroll.scrolling(),
            ..Default::default()
        };
        let mut host = Transfers::new(initial, options, false, view);
        host.week = Some(scroll);
        host
    })
}
