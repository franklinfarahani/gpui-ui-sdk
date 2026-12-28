// Adapted from UI SDK's inline-edit-prices example (Apache-2.0).
use super::editable_grid::{EditableGrid, coordinate};
use crate::shared::styles;
use gpui::{App, Context, FontWeight, MouseButton, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    focus::GridCell,
    kernel::Store,
    lists::{InlineEditOptions, create_inline_edit},
};
use std::{cell::RefCell, rc::Rc};

const SIZES: [&str; 2] = ["Small", "Large"];
const DRINKS: [&str; 6] = [
    "Espresso",
    "Latte",
    "Cappuccino",
    "Mocha",
    "Iced tea",
    "Hot chocolate",
];
type Prices = [[f64; SIZES.len()]; DRINKS.len()];
const START: Prices = [
    [2.5, 3.],
    [3.75, 4.5],
    [3.5, 4.25],
    [4., 4.75],
    [2.75, 3.25],
    [3.25, 4.],
];

fn parse_price(text: &str) -> Option<f64> {
    let text = text.trim();
    let amount = text.strip_prefix('$').unwrap_or(text);
    let digits = |s: &str| (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let valid = match amount.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(amount),
    };
    if valid { amount.parse().ok() } else { None }
}

fn column(drink: bool) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .h_full()
        .min_w_0()
        .px_2()
        .when(drink, |el| el.flex_1().pl_3())
        .when(!drink, |el| el.flex_none().w(px(72.)).justify_end())
}

impl Render for EditableGrid<Rc<RefCell<Prices>>> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let stop = self.focus.tab_stop();
        let header = div()
            .id("sizes")
            .role(Role::Row)
            .flex()
            .h(px(32.))
            .gap(px(2.))
            .mb_1()
            .border_b_1()
            .border_color(colors.line)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.muted)
            .children(std::iter::once("Drink").chain(SIZES).map(|name| {
                column(name == "Drink")
                    .id(name)
                    .role(Role::ColumnHeader)
                    .aria_label(name)
                    .child(name)
            }));
        let grid = div()
            .id("prices")
            .role(Role::Grid)
            .aria_label("Drink prices")
            .w_full()
            .p_1()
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
            .children(DRINKS.into_iter().enumerate().map(|(row, drink)| {
                div()
                    .id(("drink", row))
                    .role(Role::Row)
                    .flex()
                    .h(px(36.))
                    .gap(px(2.))
                    .child(
                        column(true)
                            .id("drink")
                            .role(Role::RowHeader)
                            .aria_label(drink)
                            .child(div().truncate().child(drink)),
                    )
                    .children(SIZES.into_iter().enumerate().map(|(col, size)| {
                        let cell = GridCell::new(row, col);
                        let tab = stop == Some(cell);
                        let price = self.data.borrow()[row][col];
                        let item = column(false)
                            .id(col)
                            .debug_selector(move || format!("price-{row}-{col}"))
                            .role(Role::Cell)
                            .aria_label(format!("{drink}, {size}, ${price:.2}"))
                            .track_focus(&self.handle(cell).clone().tab_stop(tab))
                            .tab_stop(tab)
                            .rounded_md()
                            .hover(move |el| el.bg(colors.tint))
                            .focus(move |el| el.border_2().border_color(colors.ink));
                        if let Some(editor) =
                            self.editor.as_ref().filter(|editor| editor.cell == cell)
                        {
                            let invalid = parse_price(editor.input.read(cx).value()).is_none();
                            return item
                                .border_2()
                                .border_color(if invalid { colors.danger } else { colors.ink })
                                .text_right()
                                .when(invalid, |el| el.text_color(colors.danger))
                                .child(editor.input.clone());
                        }
                        item.when(price != START[row][col], |el| {
                            el.bg(colors.tint)
                                .font_weight(FontWeight::SEMIBOLD)
                                .relative()
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(6.))
                                        .top(px(6.))
                                        .size(px(5.))
                                        .bg(colors.ink),
                                )
                        })
                        .child(format!("${price:.2}"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event, window, cx| {
                                this.press(cell, event, window, cx)
                            }),
                        )
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .gap_3()
            .child(
                styles::button(Button::new().aria_label("Reset Prices"), false)
                    .child("Reset Prices")
                    .on_click(cx.listener(|this, _, _, cx| {
                        *this.data.borrow_mut() = START;
                        cx.notify();
                    })),
            )
            .child(grid)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let prices = Rc::new(RefCell::new(START));
        let read = prices.clone();
        let write = prices.clone();
        let edit = create_inline_edit(
            Store::new(None, []),
            InlineEditOptions {
                key: ((), |editing| editing),
                disabled: None,
                value: Rc::new(move |id| {
                    let cell = coordinate(id);
                    format!("{:.2}", read.borrow()[cell.row][cell.col])
                }),
                commit: Rc::new(move |id, text, _, _| {
                    let Some(value) = parse_price(text) else {
                        return false;
                    };
                    let cell = coordinate(id);
                    write.borrow_mut()[cell.row][cell.col] = value;
                    true
                }),
            },
        );
        EditableGrid::new(prices, edit, &DRINKS, &SIZES, window, cx).wrap_tab()
    })
}
