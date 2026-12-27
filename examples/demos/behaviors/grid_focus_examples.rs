// Adapted from UI SDK's grid-focus examples (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Entity, FocusHandle, Render, SharedString, Subscription, Window, div, prelude::*,
    px,
};
use gpui_ui_sdk::{
    button::Button,
    date::{add_months, date_parts, format_date, month_grid},
    field::{Field, FieldLabel},
    focus::{
        GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
        create_grid_focus,
    },
    input::{Input, InputController},
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Seat,
    Budget,
    Disabled,
    Range,
    Reveal,
    Month,
}

const LINES: [&str; 6] = ["Rent", "Food", "Transit", "Bills", "Fun", "Savings"];
const BUDGET: [[u32; 3]; 6] = [
    [1200, 1200, 1200],
    [420, 385, 460],
    [90, 240, 65],
    [130, 118, 104],
    [160, 95, 210],
    [300, 300, 300],
];
const STATIONS: [&str; 5] = ["Leeds", "York", "Bath", "Hull", "Ely"];
const TAKEN: [(usize, usize); 5] = [(0, 1), (0, 2), (1, 3), (2, 0), (2, 4)];
const EVENTS: [(&str, &str); 10] = [
    ("2026-05-16", "Game night"),
    ("2026-05-28", "Dentist"),
    ("2026-06-03", "Book club"),
    ("2026-06-09", "Haircut"),
    ("2026-06-13", "Picnic"),
    ("2026-06-18", "Recital"),
    ("2026-06-24", "Vet visit"),
    ("2026-06-27", "Road trip"),
    ("2026-07-04", "Fireworks"),
    ("2026-07-15", "Camping"),
];

impl Example {
    fn dimensions(self) -> (usize, usize) {
        match self {
            Self::Seat | Self::Disabled => (3, 6),
            Self::Range => (4, 4),
            Self::Reveal => (100, 3),
            Self::Month => (6, 7),
            Self::Budget => (7, 4),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Seat => "Seats",
            Self::Disabled => "Theater",
            Self::Range => "Sheet",
            Self::Reveal => "Departures",
            Self::Month => "Month calendar",
            Self::Budget => "Budget, in dollars",
        }
    }

    fn disabled(self, cell: GridCell) -> bool {
        self == Self::Disabled && TAKEN.contains(&(cell.row, cell.col))
    }
}

struct Grid {
    example: Example,
    focus: GridFocus,
    anchors: Rc<Cell<Option<GridCell>>>,
    first: Rc<Cell<usize>>,
    bound: HashMap<(usize, usize), (FocusHandle, Subscription)>,
    amounts: [[u32; 3]; 6],
    month: String,
    selected_date: Option<String>,
    edit: Option<(GridCell, SharedString)>,
    editor: InputController,
}

impl Grid {
    fn edit_amount(&mut self, cell: GridCell, start: Option<&str>, window: &Window) {
        if cell.row >= 6 || cell.col >= 3 || self.edit.is_some() {
            return;
        }
        let value = start
            .map(str::to_owned)
            .unwrap_or_else(|| self.amounts[cell.row][cell.col].to_string());
        self.edit = Some((cell, value.into()));
        let editor = self.editor.clone();
        window.on_next_frame(move |window, cx| editor.focus(window, cx));
    }

    fn budget_key(&mut self, key: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        let keystroke = &key.keystroke;
        let key = keystroke.key.as_str();
        if self.edit.is_some() {
            if !matches!(key, "enter" | "tab" | "escape") {
                return false;
            }
            let (cell, draft) = self.edit.take().unwrap();
            let next = match key {
                "enter" => GridCell {
                    row: (cell.row + 1).min(5),
                    ..cell
                },
                "tab" if keystroke.modifiers.shift => GridCell {
                    col: cell.col.saturating_sub(1),
                    ..cell
                },
                "tab" => GridCell {
                    col: (cell.col + 1).min(2),
                    ..cell
                },
                _ => cell,
            };
            if key != "escape" {
                self.amounts[cell.row][cell.col] = draft.parse().unwrap_or(0);
            }
            self.focus.focus(next, GridFocusMove::default(), window, cx);
            return true;
        }
        let digit = key.len() == 1 && key.as_bytes()[0].is_ascii_digit();
        if !keystroke.modifiers.modified()
            && (key == "enter" || digit)
            && let Some(cell) = self
                .focus
                .active()
                .or_else(|| {
                    window
                        .focused(cx)
                        .and_then(|handle| self.focus.place_of(&handle))
                })
                .filter(|cell| cell.row < 6 && cell.col < 3)
        {
            self.edit_amount(cell, digit.then_some(key), window);
            return true;
        }
        false
    }

    fn activate(&mut self, cell: GridCell) {
        if self.example == Example::Month {
            let month = month_grid(&self.month, Default::default());
            self.selected_date = Some(month[cell.row][cell.col].clone());
        }
    }

    fn label(&self, cell: GridCell, date: Option<&str>) -> (String, String) {
        let GridCell { row, col } = cell;
        match self.example {
            Example::Seat | Example::Disabled => {
                let name = format!("{}{}", (b'A' + row as u8) as char, col + 1);
                (
                    format!(
                        "Seat {name}{}",
                        if self.example.disabled(cell) {
                            ", taken"
                        } else {
                            ""
                        }
                    ),
                    name,
                )
            }
            Example::Range => {
                let name = format!("{}{}", (b'A' + col as u8) as char, row + 1);
                (name.clone(), name)
            }
            Example::Reveal => {
                let minutes = 6 * 60 + row * 7;
                let label = match col {
                    0 => format!("{:02}:{:02}", minutes / 60, minutes % 60),
                    1 => STATIONS[row % STATIONS.len()].to_owned(),
                    _ => format!("Platform {}", row % 4 + 1),
                };
                (label.clone(), label)
            }
            Example::Month => {
                let date = date.unwrap_or("2026-06-13");
                let event = EVENTS
                    .iter()
                    .find(|(day, _)| date == *day)
                    .map(|(_, label)| *label);
                let title = format_date(date, Some("en-US"), None);
                (
                    event.map_or(title.clone(), |event| format!("{title}, {event}")),
                    date_parts(date).unwrap().day.to_string(),
                )
            }
            Example::Budget => {
                let amount: u32 = match (row, col) {
                    (6, 3) => self.amounts.iter().flatten().sum(),
                    (6, col) => self.amounts.iter().map(|line| line[col]).sum(),
                    (row, 3) => self.amounts[row].iter().sum(),
                    _ => self.amounts[row][col],
                };
                let line = LINES.get(row).copied().unwrap_or("Total");
                let month = ["Jan", "Feb", "Mar", "Total"][col];
                (format!("{line}, {month}, ${amount}"), amount.to_string())
            }
        }
    }
}

impl Render for Grid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.example;
        let (rows, cols) = kind.dimensions();
        let first = self.first.get();
        let end = if kind == Example::Reveal {
            (first + 6).min(rows)
        } else {
            rows
        };
        self.bound.retain(|(row, _), _| *row >= first && *row < end);
        let month = (kind == Example::Month).then(|| month_grid(&self.month, Default::default()));
        let active = self.focus.active();
        let anchor = self.anchors.get().or(active);
        let seats = matches!(kind, Example::Seat | Example::Disabled);
        let sheet = kind == Example::Range;
        let timetable = kind == Example::Reveal;
        let simple = seats || sheet || timetable;
        let mut grid = div()
            .id("grid-focus-fixture")
            .role(gpui::Role::Grid)
            .aria_label(kind.label())
            .flex()
            .flex_col()
            .when(!sheet && !timetable, |grid| grid.gap_1())
            .when(sheet, |grid| {
                grid.a11y_synthetic_children(|tree| tree.parent_node().set_multiselectable())
            })
            .when(timetable, |grid| {
                let cancel = || {
                    cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                        let before = this.focus.active();
                        this.focus.pointer_down(window, cx);
                        if this.focus.active() != before {
                            cx.notify();
                        }
                    })
                };
                grid.border_y_1()
                    .border_color(colors.line)
                    .a11y_synthetic_children(move |tree| tree.parent_node().set_row_count(rows))
                    .capture_any_mouse_down(cancel())
                    .on_mouse_down_out(cancel())
            })
            .when(kind == Example::Budget, |grid| {
                grid.capture_key_down(cx.listener(|this, key, window, cx| {
                    if this.budget_key(key, window, cx) {
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
            })
            .on_key_down(cx.listener(|this, key: &gpui::KeyDownEvent, window, cx| {
                if this.edit.is_some() {
                    return;
                }
                let handled = match (this.example, key.keystroke.key.as_str()) {
                    (Example::Month, "pageup" | "pagedown") => {
                        let delta = if key.keystroke.key == "pageup" { -1 } else { 1 };
                        this.month = add_months(&this.month, delta);
                        true
                    }
                    (Example::Month, "enter" | "space") => {
                        if let Some(cell) = this.focus.active() {
                            this.activate(cell);
                        }
                        true
                    }
                    _ => this.focus.keydown(key, false, window, cx),
                };
                if handled {
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            }));
        let tab_stop = self.focus.tab_stop();
        for row in first..end {
            let mut line = div()
                .id(("grid-row", row))
                .role(gpui::Role::Row)
                .flex()
                .when(!sheet && !timetable, |line| line.gap_1())
                .when(timetable, |line| {
                    line.when(row != first, |line| {
                        line.border_t_1().border_color(colors.line)
                    })
                    .a11y_synthetic_children(move |tree| tree.parent_node().set_row_index(row))
                });
            if kind == Example::Budget {
                let label = LINES.get(row).copied().unwrap_or("Total");
                line = line.child(div().w(px(42.)).text_xs().child(label));
            }
            for col in 0..cols {
                let cell = GridCell { row, col };
                let (label, text) =
                    self.label(cell, month.as_ref().map(|month| month[row][col].as_str()));
                let disabled = kind.disabled(cell);
                let (focus, _) = self.bound.entry((row, col)).or_insert_with(|| {
                    let focus = cx.focus_handle();
                    let lease = self.focus.bind(focus.clone(), cell, window);
                    (focus, lease)
                });
                let tab = tab_stop == Some(cell) && !disabled;
                let focused = active == Some(cell);
                let in_range = kind == Example::Range
                    && active.zip(anchor).is_some_and(|(active, anchor)| {
                        (active.row.min(anchor.row)..=active.row.max(anchor.row)).contains(&row)
                            && (active.col.min(anchor.col)..=active.col.max(anchor.col))
                                .contains(&col)
                    });
                let element = div()
                    .id(format!("grid-{row}-{col}"))
                    .debug_selector(move || format!("grid-{row}-{col}"))
                    .role(gpui::Role::Cell)
                    .aria_label(label)
                    .when(!disabled, |element| {
                        element
                            .track_focus(&focus.clone().tab_stop(tab))
                            .tab_stop(tab)
                    })
                    .when(disabled, |element| {
                        element
                            .opacity(0.4)
                            .a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    });
                if simple {
                    let element = element
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .bg(colors.surface_1)
                        .border_1()
                        .border_color(if seats && !disabled {
                            colors.ink
                        } else {
                            colors.line
                        })
                        .when(!timetable, |el| el.justify_center().text_xs())
                        .when(!sheet, |el| el.rounded_md())
                        .when(seats, |el| el.h(px(36.)))
                        .when(kind == Example::Disabled && focused, |el| {
                            el.bg(colors.tint)
                        })
                        .when(sheet, |el| {
                            el.h(px(32.))
                                .aria_selected(in_range)
                                .when(in_range, |el| el.bg(colors.surface_2))
                        })
                        .when(timetable, |el| {
                            el.h(px(32.)).px_2().border_color(gpui::transparent_black())
                        })
                        .focus_visible(move |el| {
                            let el = el.border_2().border_color(colors.ink);
                            if sheet { el } else { el.bg(colors.tint) }
                        })
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                window.prevent_default();
                                if this.focus.focus(
                                    cell,
                                    GridFocusMove {
                                        reason: GridFocusReason::ItemPress,
                                        event: Some(gpui_ui_sdk::kernel::InputEvent::MouseDown(
                                            event.clone(),
                                        )),
                                        shift: sheet && event.modifiers.shift,
                                        ..Default::default()
                                    },
                                    window,
                                    cx,
                                ) {
                                    cx.notify();
                                }
                            }),
                        )
                        .child(text);
                    line = line.child(element);
                    continue;
                }
                let hit = cx.weak_entity();
                let write = cx.weak_entity();
                let draft = self.edit.as_ref().filter(|(target, _)| *target == cell);
                line = line.child(
                    element
                        .aria_selected(focused)
                        .when(focused, |element| element.bg(colors.surface_2))
                        .flex_1()
                        .p_1()
                        .text_xs()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .when(draft.is_none(), |element| element.child(text))
                        .when_some(draft, |element, (_, value)| {
                            element.child(
                                Field::new()
                                    .child(FieldLabel::new().child("Edit amount"))
                                    .child(
                                        Input::new()
                                            .name("amount")
                                            .controller(&self.editor)
                                            .value(value.clone())
                                            .on_value_change(move |value, details, _, cx| {
                                                if !value.is_empty()
                                                    && value.parse::<u32>().is_err()
                                                {
                                                    details.cancel();
                                                    return;
                                                }
                                                let _ = write.update(cx, |this, cx| {
                                                    if let Some((_, draft)) = &mut this.edit {
                                                        *draft = value.clone();
                                                        cx.notify();
                                                    }
                                                });
                                            }),
                                    ),
                            )
                        })
                        .on_click(move |event, window, cx| {
                            if !disabled {
                                let _ = hit.update(cx, |this, cx| {
                                    if this
                                        .edit
                                        .as_ref()
                                        .is_some_and(|(target, _)| *target == cell)
                                    {
                                        return;
                                    }
                                    this.edit = None;
                                    this.focus.focus(
                                        cell,
                                        GridFocusMove {
                                            reason: GridFocusReason::ItemPress,
                                            shift: event.modifiers().shift,
                                            event: Some(gpui_ui_sdk::kernel::InputEvent::Click(
                                                event.clone(),
                                            )),
                                            ..Default::default()
                                        },
                                        window,
                                        cx,
                                    );
                                    if kind == Example::Budget && event.click_count() == 2 {
                                        this.edit_amount(cell, None, window);
                                    }
                                    this.activate(cell);
                                    cx.notify();
                                });
                            }
                        }),
                );
            }
            grid = grid.child(line);
        }

        if simple {
            return styles::stack().child(grid);
        }
        let mut shell = styles::stack().child(kind.label());
        if kind == Example::Month {
            shell = shell
                .child(
                    styles::row().children([(-1, "Previous month"), (1, "Next month")].map(
                        |(delta, label)| {
                            let view = cx.weak_entity();
                            styles::button(Button::new(), false)
                                .aria_label(label)
                                .child(if delta == -1 { "‹" } else { "›" })
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.month = add_months(&this.month, delta);
                                        cx.notify();
                                    });
                                })
                        },
                    )),
                )
                .child(format_date(&self.month, Some("en-US"), None));
        }
        if kind == Example::Budget {
            shell = shell.child("Jan · Feb · Mar · Total");
        }
        shell.child(grid).when(kind == Example::Month, |shell| {
            let event = self
                .selected_date
                .as_deref()
                .and_then(|date| {
                    EVENTS
                        .iter()
                        .find(|(day, _)| *day == date)
                        .map(|(_, title)| *title)
                })
                .unwrap_or("No events");
            shell.child(event)
        })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let (rows, cols) = example.dimensions();
        let active = Rc::new(Cell::new(
            (example == Example::Month).then_some(GridCell { row: 1, col: 6 }),
        ));
        let first = Rc::new(Cell::new(0usize));
        let anchors = Rc::new(Cell::new(None));
        let read = active.clone();
        let reveal = first.clone();
        let anchor = anchors.clone();
        let focus = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || read.get()),
                set: Rc::new(move |cell| active.set(cell)),
            },
            rows: Rc::new(move || rows),
            cols: Rc::new(move || cols),
            disabled: Some(Rc::new(move |cell| example.disabled(cell))),
            page_size: (example == Example::Reveal)
                .then(|| Rc::new(|| 6usize) as Rc<dyn Fn() -> usize>),
            reveal: (example == Example::Reveal).then(|| {
                Rc::new(move |cell: GridCell| {
                    let first = reveal.get();
                    if cell.row < first {
                        reveal.set(cell.row);
                    }
                    if cell.row >= first + 6 {
                        reveal.set(cell.row - 5);
                    }
                }) as Rc<dyn Fn(GridCell)>
            }),
            on_move: (example == Example::Range).then(|| {
                Rc::new(move |cell, details: GridFocusMove| {
                    if !details.shift {
                        anchor.set(Some(cell));
                    } else if anchor.get().is_none() {
                        anchor.set(details.from);
                    }
                }) as Rc<dyn Fn(GridCell, GridFocusMove)>
            }),
        });
        Grid {
            example,
            focus,
            anchors,
            first,
            bound: HashMap::new(),
            amounts: BUDGET,
            month: "2026-06-01".into(),
            selected_date: Some("2026-06-13".into()),
            edit: None,
            editor: InputController::new(),
        }
    })
}
