// Adapted from UI SDK's grid-focus-access example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, MouseButton, Render, Role, Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    checkbox::Checkbox,
    focus::{
        GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
        create_grid_focus,
    },
    forms::CheckedState,
    kernel::InputEvent,
};
use std::{cell::Cell, rc::Rc};

const ROLES: &[&str] = &["Viewer", "Editor", "Admin", "Owner"];
const PERMISSIONS: &[(&str, &str)] = &[
    ("View", "Open pages and files"),
    ("Comment", "Reply and leave notes"),
    ("Edit", "Change pages and files"),
    ("Publish", "Make pages public"),
    ("Invite", "Add people to the team"),
    ("Billing", "Change the plan"),
];

struct Access {
    grid: GridFocus,
    handles: Vec<(FocusHandle, Subscription)>,
    grants: [[bool; ROLES.len()]; PERMISSIONS.len()],
}

impl Access {
    fn row(&self, row: Option<usize>, wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let active = self.grid.active();
        let (name, hint) = row.map_or(("Permission", ""), |r| PERMISSIONS[r]);
        let header = div()
            .id(name)
            .role(if row.is_none() {
                Role::ColumnHeader
            } else {
                Role::RowHeader
            })
            .aria_label(name)
            .flex()
            .flex_col()
            .justify_center()
            .min_w_0()
            .flex_1()
            .flex_grow(if wide { 2. } else { 1.5 })
            .pl_2()
            .child(
                div()
                    .when(active.is_some_and(|a| Some(a.row) == row), |d| {
                        d.font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .child(name),
            )
            .when(wide && row.is_some(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .truncate()
                        .text_color(colors.muted)
                        .child(hint),
                )
            });
        let mut line = div()
            .id(name)
            .role(Role::Row)
            .flex()
            .h(px(48.))
            .flex_none()
            .when_else(
                row.is_none(),
                |d| d.bg(colors.tint).text_xs(),
                |d| d.border_t_1().border_color(colors.line),
            )
            .child(header);
        let stop = self.grid.tab_stop();
        for (col, &role) in ROLES.iter().enumerate() {
            let cell = div()
                .id(role)
                .min_w_0()
                .flex_1()
                .flex()
                .items_center()
                .justify_center();
            line = line.child(if let Some(row) = row {
                let place = GridCell::new(row, col);
                let label = format!("{role}, {name}");
                let selector = label.clone();
                cell.role(Role::Cell)
                    .debug_selector(move || selector.clone())
                    .hover(move |s| s.bg(colors.tint))
                    .child(self.toggle(place, label, stop == Some(place), cx))
            } else {
                cell.role(Role::ColumnHeader)
                    .aria_label(role)
                    .when(active.is_some_and(|a| a.col == col), |d| {
                        d.font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .child(role)
            });
        }
        line
    }

    fn toggle(&self, cell: GridCell, label: String, tab: bool, cx: &mut Context<Self>) -> Checkbox {
        let handle = self.handles[cell.row * ROLES.len() + cell.col].0.clone();
        let owner = cell.col == ROLES.len() - 1;
        let colors = styles::colors();
        let view = cx.weak_entity();
        let pointer = cx.weak_entity();
        Checkbox::new()
            .id(label.clone())
            .aria_label(label)
            .checked(self.grants[cell.row][cell.col])
            .read_only(owner)
            .on_checked_change(move |next, _, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.grants[cell.row][cell.col] = *next == CheckedState::Checked;
                    cx.notify();
                });
            })
            .render(move |props, state, _, _| {
                let fill = if owner {
                    colors.muted
                } else if state.checked {
                    colors.ink
                } else {
                    colors.surface_1
                };
                let check = div()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(fill)
                    .border_1()
                    .border_color(if state.checked { fill } else { colors.line })
                    .text_color(colors.paper)
                    .when(state.checked, |d| d.child(styles::check_icon()));
                props
                    .apply(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(check),
                    )
                    .track_focus(&handle.tab_stop(tab))
                    .tab_stop(tab)
                    .focus_visible(move |s| s.border_2().border_color(colors.ink))
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        let _ = pointer.update(cx, |this, cx| {
                            this.grid.focus(
                                cell,
                                GridFocusMove {
                                    reason: GridFocusReason::ItemPress,
                                    event: Some(InputEvent::MouseDown(event.clone())),
                                    shift: event.modifiers.shift,
                                    ..Default::default()
                                },
                                window,
                                cx,
                            );
                            cx.notify();
                        });
                    })
            })
    }
}

impl Render for Access {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = window.viewport_size().width >= px(480.);
        let mut grid = div()
            .id("permissions")
            .role(Role::Grid)
            .aria_label("Permissions by role")
            .flex()
            .flex_col()
            .w_full()
            .bg(styles::colors().surface_1)
            .text_sm()
            .on_key_down(cx.listener(|this, event, window, cx| {
                if this.grid.keydown(event, false, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(self.row(None, wide, cx));
        for row in 0..PERMISSIONS.len() {
            grid = grid.child(self.row(Some(row), wide, cx));
        }
        grid
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let active = Rc::new(Cell::new(None));
        let read = active.clone();
        let grid = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || read.get()),
                set: Rc::new(move |place| active.set(place)),
            },
            rows: Rc::new(|| PERMISSIONS.len()),
            cols: Rc::new(|| ROLES.len()),
            disabled: None,
            page_size: None,
            reveal: None,
            on_move: None,
        });
        let mut handles = Vec::new();
        for row in 0..PERMISSIONS.len() {
            for col in 0..ROLES.len() {
                let focus = cx.focus_handle();
                let binding = grid.bind(focus.clone(), GridCell::new(row, col), window);
                handles.push((focus, binding));
            }
        }
        Access {
            grid,
            handles,
            grants: [
                [true, true, true, true],
                [false, true, true, true],
                [false, true, true, true],
                [false, false, true, true],
                [false, false, true, true],
                [false, false, false, true],
            ],
        }
    })
}
