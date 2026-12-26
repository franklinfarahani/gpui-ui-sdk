// Adapted from UI SDK's Create Lasso examples (Apache-2.0).
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

use gpui::{
    App, Context, FocusHandle, MouseButton, Render, Role, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::{PartBounds, Pointer, Rect},
    platform::{AnnounceOptions, announce},
    selection::{Lasso, LassoOptions, create_lasso},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Desktop,
    Photos,
    Seats,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Photos => "Photos",
            Self::Seats => "Choose your seats",
        }
    }
    fn dimensions(self) -> (f32, f32, f32, f32, usize) {
        match self {
            Self::Desktop => (366., 235., 76., 42., 4),
            Self::Photos => (348., 174., 94., 56., 3),
            Self::Seats => (376., 235., 32., 23., 8),
        }
    }
    fn positions(self) -> Vec<(String, usize, usize)> {
        match self {
            Self::Desktop => [
                ("Projects", 0, 0),
                ("Photos", 1, 0),
                ("Invoices", 2, 0),
                ("Notes.txt", 0, 1),
                ("Budget.csv", 1, 1),
                ("Cover.png", 0, 3),
                ("Demo.mp3", 1, 3),
                ("Backup.zip", 3, 3),
            ]
            .map(|(name, col, row)| (name.to_owned(), col, row))
            .into(),
            Self::Photos => ["Beach", "Forest", "City", "Desert", "Lake", "Snow"]
                .iter()
                .enumerate()
                .map(|(i, name)| ((*name).to_owned(), i % 3, i / 3))
                .collect(),
            Self::Seats => ('A'..='F')
                .enumerate()
                .flat_map(|(row, letter)| {
                    (1..=8).map(move |number| (format!("{letter}{number}"), number - 1, row))
                })
                .collect(),
        }
    }
}

struct Item {
    name: String,
    rect: Rect,
    col: usize,
    row: usize,
}

struct Board {
    kind: Kind,
    items: Vec<Item>,
    lasso: Lasso,
    unavailable: Rc<RefCell<HashSet<String>>>,
    surface: Rc<Cell<Rect>>,
    focus: FocusHandle,
    active: usize,
}

impl Board {
    fn item_at(&self, event: Pointer) -> Option<usize> {
        let surface = self.surface.get();
        let x = event.position.x - surface.left;
        let y = event.position.y - surface.top;
        self.items.iter().position(|item| {
            (item.rect.left..=item.rect.right).contains(&x)
                && (item.rect.top..=item.rect.bottom).contains(&y)
        })
    }

    fn start(&mut self, event: Pointer) -> bool {
        let surface = self.surface.get();
        if let Some(index) = self.item_at(event) {
            if self.kind == Kind::Photos {
                return false;
            }
            self.active = index;
            self.toggle(index);
            return true;
        }
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| PartBounds {
                key: item.name.clone(),
                rect: Rect {
                    left: surface.left + item.rect.left,
                    top: surface.top + item.rect.top,
                    right: surface.left + item.rect.right,
                    bottom: surface.top + item.rect.bottom,
                },
            })
            .collect();
        self.lasso.pointer_down(event, surface, &items)
    }

    fn toggle(&mut self, index: usize) {
        let name = &self.items[index].name;
        if self.unavailable.borrow().contains(name) {
            return;
        }
        let mut keys = self.lasso.selection().to_vec();
        if let Some(index) = keys.iter().position(|key| key == name) {
            keys.remove(index);
        } else {
            keys.push(name.clone());
        }
        self.lasso.sync_selection(keys);
    }

    fn key(&mut self, event: &gpui::KeyDownEvent) -> bool {
        if self.lasso.key_down(&event.keystroke) {
            return true;
        }
        if self.kind == Kind::Photos {
            return false;
        }
        let current = &self.items[self.active];
        let (dx, dy): (isize, isize) = match event.keystroke.key.as_str() {
            "space" | "enter" if !event.is_held => {
                self.toggle(self.active);
                return true;
            }
            "right" => (1, 0),
            "left" => (-1, 0),
            "down" => (0, 1),
            "up" => (0, -1),
            _ => return false,
        };
        let col = current.col;
        let row = current.row;
        if let Some((next, _)) = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if dx > 0 {
                    item.col > col && item.row == row
                } else if dx < 0 {
                    item.col < col && item.row == row
                } else if dy > 0 {
                    item.row > row && item.col == col
                } else {
                    item.row < row && item.col == col
                }
            })
            .min_by_key(|(_, item)| item.col.abs_diff(col) + item.row.abs_diff(row))
        {
            self.active = next;
        }
        true
    }
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let surface = self.surface.clone();
        let (width, height, _, _, _) = self.kind.dimensions();
        let selected = self.lasso.selection();
        let count = selected.len();
        let focus = self.focus.is_focused(window);
        let board = div()
            .id("lasso-board")
            .role(Role::Group)
            .aria_label(self.kind.label())
            .track_focus(&self.focus)
            .relative()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .bg(colors.surface_2)
            .rounded_md()
            .child(
                canvas(
                    move |bounds, _, _| surface.set(bounds.into()),
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when(self.kind == Kind::Seats, |root| {
                root.child(
                    div()
                        .absolute()
                        .top_1()
                        .w_full()
                        .text_center()
                        .child("Screen"),
                )
            })
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let disabled = self.unavailable.borrow().contains(&item.name);
                let active = selected.contains(&item.name) || self.lasso.touches(&item.name);
                div()
                    .id(item.name.clone())
                    .role(Role::ListBoxOption)
                    .aria_selected(active)
                    .when(disabled, |item| {
                        item.a11y_synthetic_children(|builder| builder.parent_node().set_disabled())
                    })
                    .absolute()
                    .left(px(item.rect.left as f32))
                    .top(px(item.rect.top as f32))
                    .w(px(item.rect.width() as f32))
                    .h(px(item.rect.height() as f32))
                    .rounded_sm()
                    .border_1()
                    .border_color(if index == self.active && focus {
                        colors.ink
                    } else {
                        colors.line
                    })
                    .bg(if active {
                        colors.ink
                    } else if disabled {
                        colors.surface_2
                    } else {
                        colors.paper
                    })
                    .text_color(if active {
                        colors.paper
                    } else if disabled {
                        colors.muted
                    } else {
                        colors.ink
                    })
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .text_xs()
                    .child(item.name.clone())
                    .when(disabled && self.kind == Kind::Photos, |item| {
                        item.child("Locked")
                    })
            }))
            .children(self.lasso.style().map(|rect| {
                div()
                    .absolute()
                    .left(px(rect.left as f32))
                    .top(px(rect.top as f32))
                    .w(px(rect.width() as f32))
                    .h(px(rect.height() as f32))
                    .bg(colors.ink.opacity(0.12))
                    .border_1()
                    .border_color(colors.ink)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|board, event: &gpui::MouseDownEvent, window, cx| {
                    if board.start(event.into()) {
                        board.focus.focus(window, cx);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|board, event: &gpui::MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    board.lasso.pointer_move(event.into());
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|board, event: &gpui::MouseUpEvent, _, cx| {
                    if board.lasso.pointer_up(event.into()) {
                        let count = board.lasso.selection().len();
                        let noun = match board.kind {
                            Kind::Photos => "photo",
                            Kind::Seats => "seat",
                            Kind::Desktop => "file",
                        };
                        announce(
                            format!(
                                "{count} {noun}{} selected",
                                if count == 1 { "" } else { "s" }
                            ),
                            AnnounceOptions::default(),
                            cx,
                        );
                    }
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|board, event: &gpui::MouseUpEvent, _, cx| {
                    board.lasso.pointer_up(event.into());
                    cx.notify();
                }),
            )
            .on_key_down(
                cx.listener(|board, event: &gpui::KeyDownEvent, window, cx| {
                    if board.key(event) {
                        window.prevent_default();
                        cx.notify();
                    }
                }),
            );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(board)
            .when(self.kind == Kind::Seats, |root| {
                let price = if count > 0 {
                    format!("{count} × $12 = ${}", count * 12)
                } else {
                    "$12 a seat".to_owned()
                };
                root.child(div().text_sm().child("Free      Selected      Taken"))
                    .child(div().text_sm().child(price))
                    .child(
                        crate::shared::styles::button(Button::new(), true)
                            .disabled(count == 0)
                            .child("Book Seats")
                            .on_click(cx.listener(|board, _, _, cx| {
                                board
                                    .unavailable
                                    .borrow_mut()
                                    .extend(board.lasso.selection().iter().cloned());
                                board.lasso.sync_selection(Vec::new());
                                cx.notify();
                            })),
                    )
            })
    }
}

pub(super) fn example(kind: Kind, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state(kind.label(), cx, |_, cx| {
        let unavailable: &[&str] = match kind {
            Kind::Desktop => &[],
            Kind::Photos => &["City", "Lake"],
            Kind::Seats => &["A4", "A5", "B7", "C1", "C2", "D5", "D6", "E3", "F6", "F7"],
        };
        let unavailable = Rc::new(RefCell::new(
            unavailable
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<HashSet<_>>(),
        ));
        let allowed = unavailable.clone();
        let (_, _, width, height, columns) = kind.dimensions();
        let gap = if columns == 8 { 7. } else { 14. };
        let items = kind
            .positions()
            .into_iter()
            .map(|(name, col, row)| {
                let left = 13. + col as f32 * (width + gap);
                let top = if kind == Kind::Seats { 28. } else { 12. } + row as f32 * (height + gap);
                Item {
                    name,
                    col,
                    row,
                    rect: Rect {
                        left: f64::from(left),
                        top: f64::from(top),
                        right: f64::from(left + width),
                        bottom: f64::from(top + height),
                    },
                }
            })
            .collect();
        Board {
            kind,
            items,
            unavailable,
            lasso: create_lasso(
                Vec::new(),
                LassoOptions {
                    selectable: Some(Box::new(move |name| !allowed.borrow().contains(name))),
                    ..Default::default()
                },
            ),
            surface: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            active: 0,
        }
    })
}
