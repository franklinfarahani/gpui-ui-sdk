// Adapted from UI SDK's grid-focus examples (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::focus::{
    GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
    create_grid_focus,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Seat,
    Disabled,
    Range,
    Reveal,
}

const STATIONS: [&str; 5] = ["Leeds", "York", "Bath", "Hull", "Ely"];
const TAKEN: [(usize, usize); 5] = [(0, 1), (0, 2), (1, 3), (2, 0), (2, 4)];
impl Example {
    fn dimensions(self) -> (usize, usize) {
        match self {
            Self::Seat | Self::Disabled => (3, 6),
            Self::Range => (4, 4),
            Self::Reveal => (100, 3),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Seat => "Seats",
            Self::Disabled => "Theater",
            Self::Range => "Sheet",
            Self::Reveal => "Departures",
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
}

impl Grid {
    fn label(&self, cell: GridCell) -> (String, String) {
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
        let active = self.focus.active();
        let anchor = self.anchors.get().or(active);
        let seats = matches!(kind, Example::Seat | Example::Disabled);
        let sheet = kind == Example::Range;
        let timetable = kind == Example::Reveal;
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
            .on_key_down(cx.listener(|this, key: &gpui::KeyDownEvent, window, cx| {
                if this.focus.keydown(key, false, window, cx) {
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
            for col in 0..cols {
                let cell = GridCell { row, col };
                let (label, text) = self.label(cell);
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
            }
            grid = grid.child(line);
        }
        styles::stack().child(grid)
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| {
        let (rows, cols) = example.dimensions();
        let active = Rc::new(Cell::new(None));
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
        }
    })
}
