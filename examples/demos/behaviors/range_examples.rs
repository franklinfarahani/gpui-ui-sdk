// Adapted from UI SDK's Create Cell Range examples (Apache-2.0).
use gpui::{
    App, ClipboardItem, Context, FocusHandle, MouseButton, Render, Role, Window, div, prelude::*,
    px, rgb,
};
use gpui_ui_sdk::{
    button::Button,
    focus::{GridCell, GridNavigation, Item},
    selection::{
        CellRange, CellRangeOptions, CellRangeReason, CellRangeSelection, cells_to_text,
        create_cell_range, read_cells_from_clipboard,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Example {
    Sheet,
    Select,
    Clipboard,
    Hours,
    Pixels,
}

const SALES: [[&str; 5]; 7] = [
    ["Item", "Q1", "Q2", "Q3", "Q4"],
    ["Coffee", "4210", "3980", "3640", "4470"],
    ["Tea", "1320", "1180", "960", "1410"],
    ["Pastries", "2150", "2240", "2090", "2380"],
    ["Bagels", "1780", "1920", "2010", "1850"],
    ["Juice", "640", "890", "1240", "720"],
    ["Beans", "510", "480", "450", "690"],
];
const LEDGER: [[&str; 4]; 3] = [
    ["4", "8", "15", "16"],
    ["23", "42", "7", "1"],
    ["9", "3", "12", "5"],
];
const PRICES: [[&str; 3]; 4] = [
    ["Tea", "3", "12"],
    ["Coffee", "4", "9"],
    ["Cake", "5", "4"],
    ["", "", ""],
];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const FREE: [&[usize]; 7] = [
    &[9, 10, 11],
    &[13, 14, 15, 16],
    &[9, 10],
    &[14, 15, 16, 17],
    &[9],
    &[10, 11, 12, 13],
    &[],
];
const ART: [&str; 9] = [
    "................",
    "............yy..",
    "......w.....yy..",
    ".....fw.........",
    "....ffw.........",
    "...fffw......l..",
    "..cccccccc..lll.",
    "ssscccccccssssss",
    "ssssssssssssssss",
];
const PALETTE: [(&str, &str, u32); 6] = [
    ("s", "Sky", 0x7cc4f8),
    ("y", "Sun", 0xf5c542),
    ("c", "Coral", 0xf0766a),
    ("l", "Leaf", 0x8fd694),
    ("w", "Wood", 0xc89b6d),
    ("f", "Foam", 0xf4f1ea),
];
fn stringify<const R: usize, const C: usize>(cells: [[&str; C]; R]) -> Vec<Vec<String>> {
    cells
        .into_iter()
        .map(|row| row.into_iter().map(str::to_owned).collect())
        .collect()
}
impl Example {
    fn title(self) -> &'static str {
        match self {
            Self::Sheet => "Sales by quarter",
            Self::Select => "Ledger",
            Self::Clipboard => "Prices",
            Self::Hours => "Hours you are free this week",
            Self::Pixels => "Pixel art",
        }
    }
    fn cells(self) -> Vec<Vec<String>> {
        match self {
            Self::Sheet => stringify(SALES),
            Self::Select => stringify(LEDGER),
            Self::Clipboard => stringify(PRICES),
            Self::Hours => (9..=17)
                .map(|hour| {
                    FREE.iter()
                        .map(|hours| if hours.contains(&hour) { "Free" } else { "" }.to_owned())
                        .collect()
                })
                .collect(),
            Self::Pixels => ART
                .iter()
                .map(|row| row.chars().map(|ch| ch.to_string()).collect())
                .collect(),
        }
    }
}

struct Grid {
    example: Example,
    cells: Vec<Vec<String>>,
    range: CellRangeSelection,
    handles: Vec<FocusHandle>,
    hours_stroke: Option<(Vec<Vec<String>>, String)>,
}
impl Grid {
    fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(cell) = self.range.active() {
            self.handles[cell.row * self.cells[0].len() + cell.col].focus(window, cx);
        }
    }
    fn fill(&mut self, value: &str) {
        if let Some(bounds) = self.range.bounds() {
            for row in &mut self.cells[bounds.top..=bounds.bottom] {
                row[bounds.left..=bounds.right].fill(value.to_owned());
            }
        }
    }
    fn press(
        &mut self,
        event: &gpui::MouseDownEvent,
        cell: GridCell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.range.pointerdown(event, cell);
        self.focus(window, cx);
        if self.example == Example::Hours {
            let value = if self.cells[cell.row][cell.col].is_empty() {
                "Free"
            } else {
                ""
            };
            self.hours_stroke = Some((self.cells.clone(), value.to_owned()));
            self.cells[cell.row][cell.col] = value.to_owned();
        }
        cx.notify();
    }
    fn drag(&mut self, cell: GridCell, event: &gpui::MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.release();
            return;
        }
        if self.range.pointer_move(cell) {
            if let Some((before, value)) = self.hours_stroke.clone() {
                self.cells = before;
                self.fill(&value);
            }
            cx.notify();
        }
    }
    fn release(&mut self) {
        self.range.pointer_up();
        self.hours_stroke = None;
    }
    fn key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        if self.example == Example::Clipboard
            && (stroke.modifiers.control || stroke.modifiers.platform)
        {
            match key {
                "c" => {
                    let text = self
                        .range
                        .text(|cell| self.cells[cell.row][cell.col].clone());
                    crate::shared::log(format!("Copied {text:?}"));
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    return true;
                }
                "v" => {
                    if let (Some(from), Some(rows)) =
                        (self.range.active(), read_cells_from_clipboard(cx))
                    {
                        for (dy, row) in rows.into_iter().enumerate() {
                            if let Some(destination) = self.cells.get_mut(from.row + dy) {
                                for (dx, cell) in row.into_iter().enumerate() {
                                    if let Some(value) = destination.get_mut(from.col + dx) {
                                        *value = cell;
                                    }
                                }
                            }
                        }
                    }
                    return true;
                }
                _ => {}
            }
        }
        if self.example == Example::Pixels {
            if key == "delete" || key == "backspace" {
                self.fill(".");
                return true;
            }
            if let Ok(digit) = key.parse::<usize>()
                && let Some((value, _, _)) =
                    digit.checked_sub(1).and_then(|index| PALETTE.get(index))
            {
                self.fill(value);
                return true;
            }
        }
        if self.example == Example::Hours && key == "space" {
            if let Some(cell) = self.range.active() {
                let value = if self.cells[cell.row][cell.col].is_empty() {
                    "Free"
                } else {
                    ""
                };
                self.fill(value);
            }
            return true;
        }
        let items = self
            .cells
            .iter()
            .flatten()
            .map(|label| Item {
                label: label.clone(),
                disabled: false,
            })
            .collect::<Vec<_>>();
        if self.range.keydown(event, &items).handled {
            self.focus(window, cx);
            return true;
        }
        false
    }

    fn select(&mut self, action: Select) {
        let reason = CellRangeReason::Imperative;
        match action {
            Select::Column(col) => {
                self.range.select_columns(col, col, reason);
            }
            Select::Rows(from, to) => {
                self.range.select_rows(from, to, reason);
            }
            Select::Block => {
                self.range.select(
                    Some(CellRange {
                        anchor: GridCell::new(1, 1),
                        end: GridCell::new(2, 2),
                    }),
                    reason,
                );
            }
            Select::All => {
                self.range.select_all(reason);
            }
        }
    }

    fn summary(&self) -> String {
        let label = |row, col| format!("{}{}", char::from(b'A' + col as u8), row + 1);
        match self.example {
            Example::Sheet | Example::Select => {
                let Some(bounds) = self.range.bounds() else {
                    return "Select cells".to_owned();
                };
                let numbers = (bounds.top..=bounds.bottom)
                    .flat_map(|row| {
                        (bounds.left..=bounds.right)
                            .filter_map(move |col| self.cells[row][col].parse::<f64>().ok())
                    })
                    .collect::<Vec<_>>();
                let address = format!(
                    "{}:{}",
                    label(bounds.top, bounds.left),
                    label(bounds.bottom, bounds.right)
                );
                if self.example == Example::Sheet {
                    let sum = numbers.iter().sum::<f64>();
                    let average = sum / numbers.len().max(1) as f64;
                    format!("{address}  Sum {sum:.1}  Average {average:.1}")
                } else {
                    let over = numbers.iter().filter(|value| **value > 10.).count();
                    format!("{address}  {over} over 10")
                }
            }
            Example::Hours => format!(
                "{} hours free",
                self.cells
                    .iter()
                    .flatten()
                    .filter(|cell| !cell.is_empty())
                    .count()
            ),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Copy)]
enum Select {
    Column(usize),
    Rows(usize, usize),
    Block,
    All,
}

fn button(label: impl Into<gpui::SharedString>) -> Button {
    crate::shared::styles::button(Button::new(), false).child(label.into())
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let columns = self.cells[0].len();
        let has_header = matches!(self.example, Example::Sheet | Example::Hours);
        let pixel = self.example == Example::Pixels;
        let hours = self.example == Example::Hours;
        let width = px(if pixel {
            19.
        } else if hours {
            41.
        } else {
            66.
        });
        let height = px(if pixel { 19. } else { 27. });
        let active = self.range.active();
        let mut rows = Vec::new();
        if has_header {
            let mut header = div().flex().items_center();
            if hours {
                header = header.child(div().w(width));
            } else {
                header = header.child(button("↖").aria_label("Select all").w(width).on_click(
                    cx.listener(|grid, _, _, cx| {
                        grid.select(Select::All);
                        cx.notify();
                    }),
                ));
            }
            for (col, day) in DAYS.iter().take(columns).enumerate() {
                header = if hours {
                    header.child(div().w(width).text_center().child(*day))
                } else {
                    header.child(
                        button(char::from(b'A' + col as u8).to_string())
                            .w(width)
                            .on_click(cx.listener(move |grid, _, _, cx| {
                                grid.select(Select::Column(col));
                                cx.notify();
                            })),
                    )
                };
            }
            rows.push(header.into_any_element());
        }
        for (row, values) in self.cells.iter().enumerate() {
            let mut line = div().id(("range-row", row)).role(Role::Row).flex();
            if has_header {
                if hours {
                    let hour = row + 9;
                    let meridiem = if hour < 12 { "AM" } else { "PM" };
                    let hour = (hour + 11) % 12 + 1;
                    line = line.child(div().w(width).text_xs().child(format!("{hour} {meridiem}")));
                } else {
                    line = line.child(button((row + 1).to_string()).w(width).on_click(
                        cx.listener(move |grid, _, _, cx| {
                            grid.select(Select::Rows(row, row));
                            cx.notify();
                        }),
                    ));
                }
            }
            for (col, value) in values.iter().enumerate() {
                let cell = GridCell::new(row, col);
                let selected = self.range.contains(cell);
                let focus = self.handles[row * columns + col]
                    .clone()
                    .tab_stop(active == Some(cell));
                let fill = if pixel {
                    PALETTE
                        .iter()
                        .find_map(|(key, _, color)| (*key == value).then(|| rgb(*color)))
                        .unwrap_or(colors.paper)
                } else if selected || (hours && !value.is_empty()) {
                    colors.surface_2
                } else {
                    colors.paper
                };
                line = line.child(
                    div()
                        .id(("range-cell", row * columns + col))
                        .role(Role::GridCell)
                        .aria_selected(selected)
                        .track_focus(&focus)
                        .border_1()
                        .border_color(if active == Some(cell) || (pixel && selected) {
                            colors.ink
                        } else {
                            colors.line
                        })
                        .bg(fill)
                        .w(width)
                        .h(height)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .when(!pixel, |node| node.child(value.clone()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |grid, event: &gpui::MouseDownEvent, window, cx| {
                                grid.press(event, cell, window, cx)
                            }),
                        )
                        .on_mouse_move(cx.listener(
                            move |grid, event: &gpui::MouseMoveEvent, _, cx| {
                                grid.drag(cell, event, cx)
                            },
                        )),
                );
            }
            rows.push(line.into_any_element());
        }
        let summary = self.summary();
        let release = |view: &mut Self,
                       _: &gpui::MouseUpEvent,
                       _: &mut Window,
                       _: &mut Context<Self>| view.release();
        let controls = div().flex().flex_wrap().gap_1();
        let controls = match self.example {
            Example::Select => controls.children(
                [
                    ("Column B", Select::Column(1)),
                    ("Rows 1 and 2", Select::Rows(0, 1)),
                    ("B2 to C3", Select::Block),
                    ("All", Select::All),
                ]
                .map(|(label, action)| {
                    button(label).on_click(cx.listener(move |grid, _, _, cx| {
                        grid.select(action);
                        cx.notify();
                    }))
                }),
            ),
            Example::Clipboard => controls.child(button("Copy Whole Sheet").on_click(cx.listener(
                |grid, _, _, cx| {
                    let text = cells_to_text(&grid.cells);
                    crate::shared::log(format!("Copied {text:?}"));
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                },
            ))),
            Example::Pixels => controls
                .children(PALETTE.into_iter().map(|(key, name, color)| {
                    button(name)
                        .bg(rgb(color))
                        .on_click(cx.listener(move |grid, _, _, cx| {
                            grid.fill(key);
                            cx.notify();
                        }))
                }))
                .child(button("Erase").on_click(cx.listener(|grid, _, _, cx| {
                    grid.fill(".");
                    cx.notify();
                }))),
            _ => controls,
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(controls)
            .child(
                div()
                    .id("range-grid")
                    .role(Role::Grid)
                    .aria_label(self.example.title())
                    .flex()
                    .flex_col()
                    .children(rows)
                    .on_mouse_up(MouseButton::Left, cx.listener(release))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(release))
                    .on_key_down(cx.listener(|grid, event: &gpui::KeyDownEvent, window, cx| {
                        if grid.key(event, window, cx) {
                            window.prevent_default();
                            cx.notify();
                        }
                    })),
            )
            .when(!summary.is_empty(), |root| {
                root.child(
                    div()
                        .id("range-summary")
                        .role(Role::Status)
                        .text_sm()
                        .child(summary),
                )
            })
    }
}

pub(super) fn example(example: Example, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state(example.title(), cx, |_, cx| {
        let cells = example.cells();
        let columns = cells[0].len();
        let mut range = create_cell_range(CellRangeOptions::new(
            GridNavigation::new(columns),
            cells.len(),
        ));
        range.set_active(Some(GridCell::default()));
        Grid {
            example,
            handles: cells.iter().flatten().map(|_| cx.focus_handle()).collect(),
            cells,
            range,
            hours_stroke: None,
        }
    })
}
