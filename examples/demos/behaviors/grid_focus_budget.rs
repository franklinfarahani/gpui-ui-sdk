// Adapted from UI SDK's grid-focus-budget example (Apache-2.0).
use super::editable_grid::{EditableGrid, coordinate};
use crate::shared::styles;
use gpui::{App, Context, FontWeight, MouseButton, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    focus::GridCell,
    kernel::Store,
    lists::{InlineEditOptions, create_inline_edit},
    number::format_number,
};
use std::{cell::RefCell, rc::Rc};

const MONTHS: [&str; 4] = ["Jan", "Feb", "Mar", "Total"];
const LINES: [&str; 7] = [
    "Rent", "Food", "Transit", "Bills", "Fun", "Savings", "Total",
];
type Amounts = [[f64; 3]; 6];

fn total(cell: GridCell) -> bool {
    cell.row == LINES.len() - 1 || cell.col == MONTHS.len() - 1
}

fn amount(amounts: &Amounts, cell: GridCell) -> f64 {
    let rows = amounts
        .get(cell.row)
        .map_or(amounts.as_slice(), std::slice::from_ref);
    rows.iter()
        .map(|line| {
            line.get(cell.col)
                .copied()
                .unwrap_or_else(|| line.iter().sum())
        })
        .sum()
}

fn column(category: bool) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .w(gpui::relative(if category { 3. / 11. } else { 2. / 11. }))
        .min_w_0()
        .h_full()
        .items_center()
        .px_2()
        .when(category, |el| el.pl_3().pr_1())
        .when(!category, |el| el.justify_end())
}

impl Render for EditableGrid<Rc<RefCell<Amounts>>> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let stop = self.focus.tab_stop();
        let active = self.focus.active();
        let header = div()
            .id("months")
            .role(Role::Row)
            .flex()
            .h(px(40.))
            .bg(colors.tint)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.muted)
            .children(std::iter::once("Category").chain(MONTHS).map(|name| {
                column(name == "Category")
                    .id(name)
                    .role(Role::ColumnHeader)
                    .aria_label(name)
                    .child(name)
            }));
        div()
            .id("budget")
            .role(Role::Grid)
            .aria_label("Budget, in dollars")
            .w_full()
            .flex()
            .flex_col()
            .bg(colors.surface_1)
            .text_sm()
            .text_color(colors.ink)
            .rounded_lg()
            .overflow_hidden()
            .shadow_sm()
            .capture_key_down(cx.listener(Self::keydown))
            .child(header)
            .children(LINES.into_iter().enumerate().map(|(row, name)| {
                div()
                    .id(("line", row))
                    .role(Role::Row)
                    .flex()
                    .h(px(40.))
                    .border_t_1()
                    .border_color(colors.line)
                    .when(row == LINES.len() - 1, |el| {
                        el.bg(colors.tint).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(
                        column(true)
                            .id("category")
                            .role(Role::RowHeader)
                            .aria_label(name)
                            .child(div().truncate().child(name)),
                    )
                    .children(MONTHS.into_iter().enumerate().map(|(col, month)| {
                        let cell = GridCell::new(row, col);
                        let tab = stop == Some(cell);
                        let value = format_number(
                            Some(amount(&self.data.borrow(), cell)),
                            Some("en-US"),
                            None,
                        );
                        let editing = self.editor.as_ref().filter(|editor| editor.cell == cell);
                        let item = column(false)
                            .id(col)
                            .debug_selector(move || format!("grid-{row}-{col}"))
                            .role(Role::Cell)
                            .aria_label(format!("{name}, {month}, ${value}"))
                            .track_focus(&self.handle(cell).clone().tab_stop(tab))
                            .tab_stop(tab)
                            .border_l_1()
                            .border_color(colors.line)
                            .when(col == MONTHS.len() - 1, |el| {
                                el.font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(total(cell), |el| {
                                el.a11y_synthetic_children(|builder| {
                                    builder.parent_node().set_read_only()
                                })
                            })
                            .when(active == Some(cell), |el| el.border_1())
                            .focus(move |el| el.border_2().border_color(colors.ink));
                        if let Some(editor) = editing {
                            return item
                                .border_2()
                                .border_color(colors.ink)
                                .bg(colors.surface_1)
                                .text_right()
                                .font_weight(FontWeight::NORMAL)
                                .child(editor.input.clone());
                        }
                        item.child(div().truncate().child(value)).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                this.press(cell, event, window, cx);
                            }),
                        )
                    }))
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let amounts = Rc::new(RefCell::new([
            [1200., 1200., 1200.],
            [420., 385., 460.],
            [90., 240., 65.],
            [130., 118., 104.],
            [160., 95., 210.],
            [300., 300., 300.],
        ]));
        let read = amounts.clone();
        let write = amounts.clone();
        let edit = create_inline_edit(
            Store::new(None, []),
            InlineEditOptions {
                key: ((), |editing| editing),
                disabled: Some(Rc::new(|id| total(coordinate(id)))),
                value: Rc::new(move |id| amount(&read.borrow(), coordinate(id)).to_string()),
                commit: Rc::new(move |id, text, _, _| {
                    let value: String = text
                        .chars()
                        .filter(|c| !c.is_whitespace() && !matches!(c, '$' | ','))
                        .collect();
                    let parsed = if value.is_empty() {
                        Some(0.)
                    } else {
                        value.parse::<f64>().ok()
                    };
                    if let Some(n) = parsed.filter(|n| n.is_finite() && n.round() >= 0.) {
                        let cell = coordinate(id);
                        write.borrow_mut()[cell.row][cell.col] = n.round();
                    }
                    true
                }),
            },
        );
        EditableGrid::new(amounts, edit, &LINES, &MONTHS, window, cx)
    })
}
