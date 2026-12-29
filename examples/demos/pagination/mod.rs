use crate::shared::{Example, log, styles};
use gpui::{
    AnyElement, App, BoxShadow, Div, FontWeight, InteractiveElement, SharedString, Styled, Window,
    div, hsla, prelude::*, px,
};
use gpui_ui_sdk::{
    pagination::{
        Pagination, PaginationEllipsis, PaginationItem, PaginationLink, PaginationList,
        PaginationNext, PaginationPageChangeReason, PaginationPrevious, PaginationRangeItem,
        PaginationStepState,
    },
    select::{Select, SelectContent, SelectItem, SelectTrigger},
};

const EXAMPLES: &[(&str, Example)] = &[
    ("basic", |window, _| {
        pages(
            Pagination::new()
                .aria_label("Pagination")
                .page_count(10)
                .on_page_change(|page, details| {
                    use PaginationPageChangeReason::*;
                    let reason = match details.reason {
                        ItemPress => "item-press",
                        PreviousPress => "previous-press",
                        NextPress => "next-press",
                        FirstPress => "first-press",
                        LastPress => "last-press",
                        Imperative => "imperative",
                    };
                    log(format!("Page {page} ({reason})"));
                }),
            false,
            false,
            window,
        )
        .into_any_element()
    }),
    ("render", |window, _| {
        pages(
            Pagination::new().aria_label("Pagination").page_count(10),
            true,
            false,
            window,
        )
        .into_any_element()
    }),
    ("rtl", |window, _| {
        pages(
            Pagination::new().aria_label("ترقيم الصفحات").page_count(10),
            false,
            true,
            window,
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

fn control<P: Styled + InteractiveElement + FluentBuilder>(
    part: P,
    custom: bool,
    narrow: bool,
) -> P {
    let colors = styles::colors();
    let (height, width, padding) = match (custom, narrow) {
        (true, true) => (28., 26., 7.),
        (true, false) => (28., 28., 10.),
        (false, true) => (34., 30., 4.),
        (false, false) => (34., 34., 8.),
    };
    part.h(px(height))
        .min_w(px(width))
        .px(px(padding))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.))
        .font_weight(FontWeight::MEDIUM)
        .when_else(custom, |part| part.rounded_full(), |part| part.rounded_md())
        .focus_visible(move |style| {
            styles::search_focus(style).bg(if custom {
                colors.option_fill
            } else {
                colors.paper
            })
        })
        .when(custom, |part| part.text_color(colors.muted))
}

fn decoration(right: bool, custom: bool) -> styles::Icon {
    styles::Icon(
        match (right, custom) {
            (false, false) => "m15 6-6 6 6 6",
            (true, false) => "m9 6 6 6-6 6",
            (false, true) => "m12 19-7-7 7-7 M5 12h14",
            (true, true) => "M5 12h14 m-7-7 7 7-7 7",
        },
        16.,
    )
}

fn step_content(state: &PaginationStepState, right: bool, custom: bool, narrow: bool) -> Div {
    let colors = styles::colors();
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .when(right, |row| row.flex_row_reverse())
        .child(
            div()
                .when(state.disabled, |icon| {
                    icon.text_color(colors.muted).opacity(0.6)
                })
                .child(decoration(right, custom)),
        )
        .when(custom && !narrow && !state.disabled, |row| {
            row.child(div().text_sm().child(state.page.to_string()))
        })
}

fn pages(root: Pagination, custom: bool, rtl: bool, window: &Window) -> Pagination {
    let colors = styles::colors();
    let narrow = window.viewport_size().width < px(640.);
    root.when(custom, |root| root.flex().justify_center())
        .child(
            PaginationList::new()
                .flex()
                .items_center()
                .justify_center()
                .when(!narrow, |list| list.flex_wrap())
                .when(rtl, |list| list.flex_row_reverse())
                .gap(px(if custom {
                    2.
                } else if narrow {
                    0.
                } else {
                    4.
                }))
                .when(custom, |list| {
                    list.max_w_full().p(px(3.)).rounded_full().bg(colors.tint)
                })
                .with_state(move |list, state| {
                    list.child(
                        PaginationItem::new().child(
                            control(PaginationPrevious::new(), custom, narrow)
                                .aria_label(if rtl {
                                    "السابق"
                                } else if custom {
                                    "Previous page"
                                } else {
                                    "Previous"
                                })
                                .with_state(move |part, state| {
                                    part.when(!state.disabled, |part| {
                                        part.hover(move |style| style.bg(colors.option_fill))
                                    })
                                    .child(step_content(state, false, custom, narrow))
                                }),
                        ),
                    )
                    .children(state.items.iter().map(|item| {
                        PaginationItem::new().child(match item {
                            PaginationRangeItem::Page(page) => {
                                control(PaginationLink::new(*page), custom, narrow)
                                    .aria_label(page.to_string())
                                    .with_state(move |part, state| {
                                        part.when_else(
                                            state.current,
                                            |part| {
                                                part.bg(if custom {
                                                    colors.option_fill
                                                } else {
                                                    colors.surface_1
                                                })
                                                .text_color(colors.ink)
                                                .shadow(vec![
                                                    BoxShadow::new(
                                                        px(0.),
                                                        px(1.),
                                                        hsla(0., 0., 0., 0.14),
                                                    )
                                                    .blur_radius(px(2.)),
                                                ])
                                                .when(!custom, |part| {
                                                    part.border_1().border_color(colors.ink)
                                                })
                                            },
                                            |part| {
                                                part.hover(move |style| {
                                                    style.bg(colors.option_fill)
                                                })
                                            },
                                        )
                                        .child(
                                            if custom && state.current {
                                                format!("Page {}", state.page)
                                            } else {
                                                state.page.to_string()
                                            },
                                        )
                                    })
                                    .into_any_element()
                            }
                            PaginationRangeItem::EllipsisStart
                            | PaginationRangeItem::EllipsisEnd => PaginationEllipsis::new()
                                .w(px(if custom {
                                    20.
                                } else if narrow {
                                    24.
                                } else {
                                    34.
                                }))
                                .h(px(if custom { 28. } else { 34. }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(colors.muted)
                                .when(!custom, |part| {
                                    part.child(styles::Icon("M5 12h.01 M12 12h.01 M19 12h.01", 16.))
                                })
                                .into_any_element(),
                        })
                    }))
                    .child(
                        PaginationItem::new().child(
                            control(PaginationNext::new(), custom, narrow)
                                .aria_label(if rtl {
                                    "التالي"
                                } else if custom {
                                    "Next page"
                                } else {
                                    "Next"
                                })
                                .with_state(move |part, state| {
                                    part.when(!state.disabled, |part| {
                                        part.hover(move |style| style.bg(colors.option_fill))
                                    })
                                    .child(step_content(state, true, custom, narrow))
                                }),
                        ),
                    )
                }),
        )
}

fn total(window: &mut Window, cx: &mut App) -> AnyElement {
    let footer = window.use_keyed_state("demo-pagination-footer", cx, |_, _| (2_usize, 20_usize));
    let (current, limit) = *footer.read(cx);
    let reset = footer.clone();
    let app = cx.to_async();
    let selected: SharedString = limit.to_string().into();
    let colors = styles::colors();
    styles::stack()
        .gap_4()
        .child(
            styles::row()
                .justify_between()
                .flex_wrap()
                .text_color(colors.muted)
                .child(format!(
                    "Showing {}–{} of 95",
                    (current - 1) * limit + 1,
                    (current * limit).min(95)
                ))
                .child(
                    styles::row().child("Rows per page").child(
                        Select::new()
                            .value(Some(selected.clone()))
                            .on_value_change(move |next, _, _, cx| {
                                if let Some(limit) =
                                    next.as_ref().and_then(|next| next.parse().ok())
                                {
                                    reset.update(cx, |footer, cx| {
                                        *footer = (1, limit);
                                        cx.notify();
                                    });
                                    log(format!("{limit} rows per page"));
                                }
                            })
                            .child(
                                SelectTrigger::new()
                                    .aria_label("Rows per page")
                                    .map(styles::trigger)
                                    .w(px(72.))
                                    .min_w(px(72.))
                                    .child(selected),
                            )
                            .child(SelectContent::new().map(styles::content).children(
                                ["10", "20", "50"].map(|option| {
                                    SelectItem::new(option).map(styles::item).child(option)
                                }),
                            )),
                    ),
                ),
        )
        .child(pages(
            Pagination::new()
                .aria_label("Pagination")
                .total(95)
                .page_size(limit)
                .page(current)
                .on_page_change(move |next, _| {
                    let footer = footer.clone();
                    app.spawn(async move |cx| {
                        cx.update(|cx| {
                            footer.update(cx, |footer, cx| {
                                footer.0 = next;
                                cx.notify();
                            });
                            log(format!("Page {next}"));
                        });
                    })
                    .detach();
                }),
            false,
            false,
            window,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn basic_keeps_boundary_focus_and_selects_the_next_number(cx: &mut TestAppContext) {
        let view = crate::tests::mount("pagination/basic", cx);
        crate::tests::press("tab", view);
        assert_eq!(crate::tests::focused(view)["label"], "Previous");
        crate::tests::complete_key("enter", view);
        assert!(crate::shared::LOGGED.take().is_empty());

        crate::tests::press("tab tab", view);
        assert_eq!(crate::tests::focused(view)["label"], "2");
        crate::tests::complete_key("enter", view);
        assert_eq!(crate::shared::LOGGED.take(), ["Page 2 (item-press)"]);
        assert!(
            crate::tests::nodes("Button", view)
                .iter()
                .any(|button| { button["label"] == "2" && button["selected"] == true })
        );
    }

    #[gpui::test]
    fn total_starts_on_page_two_and_updates_the_controlled_page(cx: &mut TestAppContext) {
        let view = crate::tests::mount("pagination/total", cx);
        let selected = |view: &mut gpui::VisualTestContext| {
            crate::tests::nodes("Button", view)
                .into_iter()
                .find(|button| button["selected"] == true)
                .expect("a selected page")
        };
        assert_eq!(selected(view)["label"], "2");
        crate::tests::press("tab tab", view);
        assert_eq!(crate::tests::focused(view)["label"], "Previous");
        crate::tests::complete_key("enter", view);
        assert_eq!(selected(view)["label"], "1");
    }
}
