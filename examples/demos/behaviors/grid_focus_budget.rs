// Adapted from UI SDK's grid-focus-budget example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton, Render,
    Role, Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{
        GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
        create_grid_focus,
    },
    kernel::{InputEvent, Store},
    lists::{
        EditorMode, InlineEdit, InlineEditKey, InlineEditOptions, InlineEditReason,
        create_inline_edit,
    },
    number::format_number,
    text::TextInput,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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

fn coordinate(id: &str) -> GridCell {
    let (row, col) = id.split_once(':').expect("budget cell id");
    GridCell::new(row.parse().unwrap(), col.parse().unwrap())
}

struct Editor {
    cell: GridCell,
    input: Entity<TextInput>,
    _blur: Subscription,
}

struct Budget {
    amounts: Rc<RefCell<Amounts>>,
    focus: GridFocus,
    cells: Vec<(FocusHandle, Subscription)>,
    edit: InlineEdit,
    editor: Option<Editor>,
}

impl Budget {
    fn handle(&self, cell: GridCell) -> &FocusHandle {
        &self.cells[cell.row * MONTHS.len() + cell.col].0
    }

    fn begin(&mut self, cell: GridCell, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.edit.draft().expect("started a draft");
        let label = format!("{}, {}", LINES[cell.row], MONTHS[cell.col]);
        let input = cx.new(|cx| TextInput::new(label, window, cx).with_default_value(&draft.text));
        if !draft.initial_selection().is_empty() {
            input.update(cx, |input, cx| input.select_all(window, cx));
        }
        let handle = input.read(cx).focus_handle(cx);
        let blur = cx.on_blur(&handle, window, |this, _, cx| {
            if let Some(editor) = this.editor.take() {
                this.edit.set_text(editor.input.read(cx).value());
                this.edit.end(InlineEditReason::FocusOut, None);
                cx.notify();
            }
        });
        self.edit
            .bind_input(handle, Some(self.handle(cell).clone()), None, window, cx);
        self.editor = Some(Editor {
            cell,
            input,
            _blur: blur,
        });
        cx.notify();
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if window.default_prevented() {
            return;
        }
        if let Some(editor) = &self.editor {
            let cell = editor.cell;
            let input = editor.input.read(cx);
            self.edit.set_text(input.value());
            let mode = EditorMode {
                composing: input.is_composing(),
                multiline: false,
            };
            let result = self.edit.input_keydown(event, mode, window, cx);
            if matches!(result, InlineEditKey::Ignored | InlineEditKey::Rejected) {
                return;
            }
            self.editor = None;
            let step = if event.keystroke.modifiers.shift {
                -1
            } else {
                1
            };
            let next = match result {
                InlineEditKey::Saved(InlineEditReason::EnterKey) => cell
                    .row
                    .checked_add_signed(step)
                    .map(|row| GridCell { row, ..cell }),
                InlineEditKey::Saved(InlineEditReason::TabKey) => cell
                    .col
                    .checked_add_signed(step)
                    .map(|col| GridCell { col, ..cell }),
                _ => None,
            };
            if let Some(next) = next {
                self.focus.focus(next, GridFocusMove::default(), window, cx);
            }
            cx.notify();
            return;
        }
        let Some(cell) = window
            .focused(cx)
            .and_then(|handle| self.focus.place_of(&handle))
        else {
            return;
        };
        if self
            .edit
            .keydown(format!("{}:{}", cell.row, cell.col), event)
        {
            window.prevent_default();
            cx.stop_propagation();
            self.begin(cell, window, cx);
        } else if self.focus.keydown(event, false, window, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    }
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

impl Render for Budget {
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
                            Some(amount(&self.amounts.borrow(), cell)),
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
                                window.prevent_default();
                                this.focus.focus(
                                    cell,
                                    GridFocusMove {
                                        reason: GridFocusReason::ItemPress,
                                        event: Some(InputEvent::MouseDown(event.clone())),
                                        ..Default::default()
                                    },
                                    window,
                                    cx,
                                );
                                if this.edit.dblclick(format!("{row}:{col}"), event) {
                                    this.begin(cell, window, cx);
                                }
                                cx.notify();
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
        let active = Rc::new(Cell::new(None));
        let get = active.clone();
        let focus = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || get.get()),
                set: Rc::new(move |value| active.set(value)),
            },
            rows: Rc::new(|| LINES.len()),
            cols: Rc::new(|| MONTHS.len()),
            page_size: None,
            reveal: None,
            on_move: None,
            disabled: None,
        });
        let mut cells = Vec::new();
        for row in 0..LINES.len() {
            for col in 0..MONTHS.len() {
                let handle = cx.focus_handle();
                let lease = focus.bind(handle.clone(), GridCell::new(row, col), window);
                cells.push((handle, lease));
            }
        }
        Budget {
            amounts,
            edit,
            editor: None,
            focus,
            cells,
        }
    })
}
