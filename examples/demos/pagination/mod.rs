use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, SharedString, Window, prelude::*, px};
use gpui_ui_sdk::{
    pagination::{
        Pagination, PaginationEllipsis, PaginationItem, PaginationLink, PaginationList,
        PaginationNext, PaginationPrevious, PaginationRangeItem,
    },
    select::{Select, SelectContent, SelectItem, SelectTrigger},
};
use std::{cell::Cell, rc::Rc};

const EXAMPLES: &[(&str, Example)] = &[
    ("basic", |_, _| {
        pages(
            Pagination::new()
                .aria_label("Pagination")
                .page_count(10)
                .on_page_change(|page, details| {
                    log(format!("Page {page} ({:?})", details.reason));
                }),
            false,
            false,
        )
        .into_any_element()
    }),
    ("render", |_, _| {
        pages(
            Pagination::new().aria_label("Pagination").page_count(10),
            true,
            false,
        )
        .into_any_element()
    }),
    ("rtl", |_, _| {
        pages(
            Pagination::new().aria_label("ترقيم الصفحات").page_count(10),
            false,
            true,
        )
        .into_any_element()
    }),
    ("total", total),
];

pub(crate) fn names() -> Vec<String> {
    EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
}

pub(crate) fn example(name: &str) -> Option<Example> {
    EXAMPLES
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, example)| *example)
}

fn pages(root: Pagination, custom: bool, rtl: bool) -> Pagination {
    let colors = styles::colors();
    root.child(
        PaginationList::new()
            .flex()
            .gap(px(4.))
            .when(rtl, |list| list.flex_row_reverse())
            .with_state(move |list, state| {
                list.child(
                    PaginationItem::new().child(
                        PaginationPrevious::new()
                            .aria_label("Previous page")
                            .px(px(5.))
                            .with_state(move |part, state| {
                                let arrow = if rtl { "›" } else { "‹" };
                                part.child(if custom && !state.disabled {
                                    format!("{arrow} {}", state.page)
                                } else {
                                    arrow.into()
                                })
                                .when(state.disabled, |part| part.opacity(0.45))
                            }),
                    ),
                )
                .children(state.items.iter().map(|item| {
                    PaginationItem::new().child(match item {
                        PaginationRangeItem::Page(page) => PaginationLink::new(*page)
                            .px(px(5.))
                            .rounded_md()
                            .with_state(move |part, state| {
                                part.when(state.current, |part| part.bg(colors.surface_2))
                                    .child(if custom && state.current {
                                        format!("Page {}", state.page)
                                    } else {
                                        state.page.to_string()
                                    })
                            })
                            .into_any_element(),
                        PaginationRangeItem::EllipsisStart | PaginationRangeItem::EllipsisEnd => {
                            PaginationEllipsis::new()
                                .px(px(5.))
                                .child("…")
                                .into_any_element()
                        }
                    })
                }))
                .child(
                    PaginationItem::new().child(
                        PaginationNext::new()
                            .aria_label("Next page")
                            .px(px(5.))
                            .with_state(move |part, state| {
                                let arrow = if rtl { "‹" } else { "›" };
                                part.child(if custom && !state.disabled {
                                    format!("{} {arrow}", state.page)
                                } else {
                                    arrow.into()
                                })
                                .when(state.disabled, |part| part.opacity(0.45))
                            }),
                    ),
                )
            }),
    )
}

fn total(window: &mut Window, cx: &mut App) -> AnyElement {
    let page = window
        .use_keyed_state("demo-total-page", cx, |_, _| Rc::new(Cell::new(1_usize)))
        .read(cx)
        .clone();
    let size = window.use_keyed_state("demo-total-size", cx, |_, _| 20_usize);
    let current = page.get();
    let limit = *size.read(cx);
    let reset = page.clone();
    let selected: SharedString = limit.to_string().into();
    styles::stack()
        .child(
            styles::row()
                .child(format!(
                    "Showing {}–{} of 95",
                    (current - 1) * limit + 1,
                    (current * limit).min(95)
                ))
                .child("Rows per page")
                .child(
                    Select::new()
                        .value(Some(selected.clone()))
                        .on_value_change(move |next, _, _, cx| {
                            if let Some(limit) = next.as_ref().and_then(|next| next.parse().ok()) {
                                reset.set(1);
                                size.update(cx, |size, cx| {
                                    *size = limit;
                                    cx.notify();
                                });
                                log(format!("{limit} rows per page"));
                            }
                        })
                        .child(
                            SelectTrigger::new()
                                .aria_label("Rows per page")
                                .map(styles::trigger)
                                .child(selected),
                        )
                        .child(SelectContent::new().map(styles::content).children(
                            ["10", "20", "50"].map(|option| {
                                SelectItem::new(option).map(styles::item).child(option)
                            }),
                        )),
                ),
        )
        .child(pages(
            Pagination::new()
                .aria_label("Pagination")
                .total(95)
                .page_size(limit)
                .page(current)
                .on_page_change(move |next, _| {
                    page.set(next);
                    log(format!("Page {next}"));
                }),
            false,
            false,
        ))
        .into_any_element()
}
