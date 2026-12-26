// Adapted from UI SDK's Create Cell Range example (Apache-2.0).
use gpui::{App, Context, FocusHandle, MouseButton, Render, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    focus::{GridCell, GridNavigation, Item},
    selection::{CellRangeOptions, CellRangeSelection, create_cell_range},
};

const VALUES: [[i32; 4]; 3] = [[4, 8, 15, 16], [23, 42, 7, 1], [9, 3, 12, 5]];
const COLUMNS: usize = VALUES[0].len();

struct Sheet {
    range: CellRangeSelection,
    items: Vec<Item>,
    focus: Vec<FocusHandle>,
}

impl Sheet {
    fn focus_active(&self, window: &mut Window, cx: &mut App) {
        if let Some(cell) = self.range.active() {
            self.focus[cell.row * COLUMNS + cell.col].focus(window, cx);
        }
    }
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let active = self.range.active();
        let mut total = 0;
        let mut rows = Vec::new();
        for (row, values) in VALUES.iter().enumerate() {
            let mut line = div().id(("number-row", row)).role(Role::Row).flex().gap_1();
            for (column, value) in values.iter().enumerate() {
                let cell = GridCell::new(row, column);
                let selected = self.range.contains(cell);
                if selected || (self.range.range().is_none() && active == Some(cell)) {
                    total += value;
                }
                let focus = self.focus[row * COLUMNS + column]
                    .clone()
                    .tab_stop(active == Some(cell));
                line = line.child(
                    div()
                        .id(("number-cell", row * COLUMNS + column))
                        .role(Role::GridCell)
                        .aria_selected(selected)
                        .track_focus(&focus)
                        .border_1()
                        .border_color(if active == Some(cell) {
                            colors.ink
                        } else {
                            colors.line
                        })
                        .bg(if selected {
                            colors.surface_2
                        } else {
                            colors.paper
                        })
                        .rounded_sm()
                        .w(px(58.))
                        .px_2()
                        .py_1()
                        .child(value.to_string())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |view, event: &gpui::MouseDownEvent, window, cx| {
                                view.range.pointerdown(event, cell);
                                view.focus_active(window, cx);
                                cx.notify();
                            }),
                        )
                        .on_mouse_move(cx.listener(
                            move |view, event: &gpui::MouseMoveEvent, _, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    if view.range.pointer_move(cell) {
                                        cx.notify();
                                    }
                                } else {
                                    view.range.pointer_up();
                                }
                            },
                        )),
                );
            }
            rows.push(line);
        }

        let release =
            |view: &mut Self, _: &gpui::MouseUpEvent, _: &mut Window, _: &mut Context<Self>| {
                view.range.pointer_up();
            };

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("numbers")
                    .role(Role::Grid)
                    .aria_label("Numbers")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(rows)
                    .on_mouse_up(MouseButton::Left, cx.listener(release))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(release))
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                        if view.range.keydown(event, &view.items).handled {
                            window.prevent_default();
                            view.focus_active(window, cx);
                            cx.notify();
                        }
                    })),
            )
            .child(div().text_sm().child(format!("Total: {total}")))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-cell-range", cx, |_, cx| {
        let mut range = create_cell_range(CellRangeOptions::new(
            GridNavigation::new(COLUMNS),
            VALUES.len(),
        ));
        range.set_active(Some(GridCell::default()));
        Sheet {
            range,
            items: VALUES
                .iter()
                .flatten()
                .map(|value| Item {
                    label: value.to_string(),
                    disabled: false,
                })
                .collect(),
            focus: (0..VALUES.len() * COLUMNS)
                .map(|_| cx.focus_handle())
                .collect(),
        }
    })
}
