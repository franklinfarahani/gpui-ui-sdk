use super::*;
use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Point, Render, Role, ScrollHandle, StatefulInteractiveElement,
    Styled, Subscription, div, px, rgb,
};
use std::{cell::RefCell, collections::HashSet, ops::Range, rc::Rc};

/// A removed focus part, including its last bound properties.
#[derive(Debug)]
pub struct LostFocus<P> {
    /// Stable part key.
    pub key: String,
    /// The last properties supplied when binding the part.
    pub props: P,
    /// Focus handle for the removed subtree.
    pub handle: FocusHandle,
}

type FocusFallback<P> = dyn Fn(&LostFocus<P>, &Window, &App) -> Option<FocusHandle>;

struct RecoveryState<P> {
    parts: Vec<(LostFocus<P>, [Subscription; 2])>,
    holder: Option<FocusHandle>,
    fallback: Box<FocusFallback<P>>,
}

impl<P> std::fmt::Debug for RecoveryState<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecoveryState")
            .field("holder", &self.holder)
            .finish_non_exhaustive()
    }
}

/// Tracks focus ownership across removal and rebinding of native parts.
#[derive(Debug)]
pub struct FocusRecovery<P>(Rc<RefCell<RecoveryState<P>>>);

/// Creates a recovery group with a caller-supplied fallback resolver.
pub fn create_focus_recovery<P: 'static>(
    fallback: impl Fn(&LostFocus<P>, &Window, &App) -> Option<FocusHandle> + 'static,
) -> FocusRecovery<P> {
    FocusRecovery(Rc::new(RefCell::new(RecoveryState {
        parts: Vec::new(),
        holder: None,
        fallback: Box::new(fallback),
    })))
}

impl<P: 'static> FocusRecovery<P> {
    /// Registers a part or replaces its last properties.
    pub fn bind(
        &self,
        key: impl Into<String>,
        props: P,
        handle: FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focused = Rc::downgrade(&self.0);
        let blurred = focused.clone();
        let on_focus = window.on_focus_in(&handle, cx, move |window, cx| {
            if let Some(state) = focused.upgrade() {
                FocusRecovery(state).record_focus(window, cx);
            }
        });
        let on_blur = window.on_focus_out(&handle, cx, move |_, window, cx| {
            if !focus_lost(window, cx)
                && let Some(state) = blurred.upgrade()
            {
                FocusRecovery(state).record_focus(window, cx);
            }
        });
        let mut state = self.0.borrow_mut();
        state.parts.retain(|(part, _)| part.handle != handle);
        state.parts.push((
            LostFocus {
                key: key.into(),
                props,
                handle,
            },
            [on_focus, on_blur],
        ));
        drop(state);
        if !focus_lost(window, cx) {
            self.record_focus(window, cx);
        }
    }

    /// Samples the innermost bound focus owner. Call on focus transitions
    /// while the parts are still rendered.
    pub fn record_focus(&self, window: &Window, cx: &App) {
        let mut state = self.0.borrow_mut();
        let mut innermost: Option<FocusHandle> = None;
        for (part, _) in &state.parts {
            if part.handle.contains_focused(window, cx)
                && innermost
                    .as_ref()
                    .is_none_or(|parent| parent.contains(&part.handle, window))
            {
                innermost = Some(part.handle.clone());
            }
        }
        state.holder = innermost;
    }

    /// Removes a part and defers recovery. Rebinding the handle, or moving
    /// focus to another rendered item, takes precedence over the fallback.
    pub fn unbind(&self, handle: &FocusHandle, window: &Window, cx: &mut App) {
        let lost = {
            let mut state = self.0.borrow_mut();
            let Some(index) = state
                .parts
                .iter()
                .position(|(part, _)| &part.handle == handle)
            else {
                return;
            };
            let held = if focus_lost(window, cx) {
                state.holder.as_ref() == Some(handle)
            } else {
                handle.contains_focused(window, cx)
                    && state
                        .holder
                        .as_ref()
                        .is_none_or(|holder| holder == handle || !handle.contains(holder, window))
            };
            if state.holder.as_ref() == Some(handle) {
                state.holder = None;
            }
            let (lost, _) = state.parts.remove(index);
            if !held {
                return;
            }
            lost
        };
        let state = self.0.clone();
        after_redraw(window, move |window, cx| {
            let mut state = state.borrow_mut();
            let active = window.focused(cx);
            if state
                .parts
                .iter()
                .any(|(part, _)| part.handle == lost.handle)
                && lost.handle.contains_focused(window, cx)
            {
                state.holder = Some(lost.handle);
                return;
            }
            if active.is_some_and(|active| {
                active.is_rendered(window) && !lost.handle.contains(&active, window)
            }) {
                return;
            }
            let target = (state.fallback)(&lost, window, cx);
            drop(state);
            if let Some(target) = target.filter(|handle| handle.is_rendered(window)) {
                target.focus(window, cx);
            }
        });
    }
}

/// Reports whether GPUI focus has fallen off the rendered tree.
pub fn focus_lost(window: &Window, cx: &App) -> bool {
    window
        .focused(cx)
        .is_none_or(|handle| !handle.is_rendered(window))
}

/// Restores a resolved handle after the current update and after the next frame
/// if focus is missing or rests on an ancestor of the target.
pub fn keep_focus(
    target: impl Fn(&Window, &App) -> Option<FocusHandle> + 'static,
    window: &Window,
    cx: &mut App,
) {
    let restore = move |window: &mut Window, cx: &mut App| {
        let Some(target) = target(window, cx).filter(|handle| handle.is_rendered(window)) else {
            return;
        };
        if !target.is_focused(window)
            && (focus_lost(window, cx)
                || window
                    .focused(cx)
                    .is_some_and(|active| active.contains(&target, window)))
        {
            target.focus(window, cx);
        }
    };
    let restore = Rc::new(restore);
    let deferred = restore.clone();
    window.defer(cx, move |window, cx| deferred(window, cx));
    after_redraw(window, move |window, cx| restore(window, cx));
}

fn after_redraw(window: &Window, callback: impl FnOnce(&mut Window, &mut App) + 'static) {
    window.on_next_frame(move |window, _| window.on_next_frame(callback));
}

/// Events emitted by the native range grid.
#[derive(Debug)]
pub enum CellRangeEvent {
    /// The active cell or explicit range changed.
    Changed {
        /// The active cell after the change.
        active: Option<GridCell>,
        /// The selected rectangle, when explicitly selected.
        range: Option<CellRange>,
    },
    /// A keyboard selection announcement.
    Announcement(String),
    /// A paste request for the active cell.
    Paste {
        /// Starting cell.
        at: GridCell,
        /// Decoded clipboard data.
        cells: Vec<Vec<String>>,
    },
}

#[derive(Debug)]
struct PendingCellFocus {
    target: GridCell,
    previous: Option<GridCell>,
    source: Option<FocusHandle>,
}

#[derive(Default, PartialEq, Eq)]
struct CellPresentation {
    range: CellRangeAttrs,
    tab_stop: bool,
}

/// A scrollable GPUI grid using the selection model and native focus handles.
#[derive(Debug)]
pub struct CellRangeGrid {
    selection: CellRangeSelection,
    items: Vec<Item>,
    cells: Vec<Entity<CellPresentation>>,
    handles: Vec<FocusHandle>,
    root_focus: FocusHandle,
    scroll: ScrollHandle,
    bounds: Rc<RefCell<Vec<Vec<Bounds<Pixels>>>>>,
    measured_offset: Rc<std::cell::Cell<gpui::Point<Pixels>>>,
    dragging: bool,
    scroll_frame_pending: bool,
    rendered_rows: Range<usize>,
    pending_focus: Option<PendingCellFocus>,
    focus_watch: Option<[Subscription; 2]>,
}

impl CellRangeGrid {
    /// Creates a row-major grid. The last row may be partial.
    pub fn new(grid: GridFocus, items: Vec<Item>, cx: &mut Context<Self>) -> Self {
        let rows = if grid.columns == 0 {
            0
        } else {
            items.len().div_ceil(grid.columns)
        };
        let mut selection = create_cell_range(grid, rows);
        let tab_stop = grid.tab_stop(&items, None);
        if let Some(index) = tab_stop {
            selection.set_active(Some(GridCell::new(
                index / grid.columns,
                index % grid.columns,
            )));
        }
        let handles = items.iter().map(|_| cx.focus_handle()).collect();
        let cells = (0..items.len())
            .map(|index| {
                cx.new(|_| CellPresentation {
                    tab_stop: tab_stop == Some(index),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            selection,
            items,
            cells,
            handles,
            root_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            bounds: Rc::new(RefCell::new(vec![Vec::new(); rows])),
            measured_offset: Default::default(),
            dragging: false,
            scroll_frame_pending: false,
            rendered_rows: 0..rows,
            pending_focus: None,
            focus_watch: None,
        }
    }

    /// Returns the range model.
    #[must_use]
    pub fn selection(&self) -> &CellRangeSelection {
        &self.selection
    }

    /// Updates the range programmatically and emits a change when accepted.
    pub fn select(&mut self, range: Option<CellRange>, cx: &mut Context<Self>) -> bool {
        let before = self.selection_state();
        if !self.selection.select(range, CellRangeReason::Imperative) {
            return false;
        }
        self.changed(before, cx);
        true
    }

    fn index(&self, cell: GridCell) -> Option<usize> {
        cell.row
            .checked_mul(self.selection.grid.columns)?
            .checked_add(cell.col)
    }

    fn selection_state(&self) -> (Option<GridCell>, Option<CellRange>) {
        (self.selection.active(), self.selection.range())
    }

    fn tab_stop(&self, active: Option<GridCell>) -> Option<usize> {
        self.selection
            .grid
            .tab_stop(&self.items, active.and_then(|cell| self.index(cell)))
    }

    fn update_cell(&self, index: usize, tab_stop: Option<usize>, cx: &mut Context<Self>) {
        let Some(entity) = self.cells.get(index) else {
            return;
        };
        let columns = self.selection.grid.columns;
        let cell = GridCell::new(index / columns, index % columns);
        let next = CellPresentation {
            range: self.selection.cell_attrs(cell),
            tab_stop: tab_stop == Some(index),
        };
        if entity.read(cx) != &next {
            entity.update(cx, |state, cx| {
                *state = next;
                cx.notify();
            });
        }
    }

    fn changed(
        &self,
        (active, range): (Option<GridCell>, Option<CellRange>),
        cx: &mut Context<Self>,
    ) {
        let tab_stop = self.tab_stop(self.selection.active());
        let mut affected = HashSet::new();
        cell_range_moved(range, self.selection.range(), |cell| {
            if let Some(index) = self.index(cell) {
                affected.insert(index);
            }
        });
        affected.extend([self.tab_stop(active), tab_stop].into_iter().flatten());
        for index in affected {
            self.update_cell(index, tab_stop, cx);
        }

        cx.emit(CellRangeEvent::Changed {
            active: self.selection.active(),
            range: self.selection.range(),
        });
        cx.notify();
    }

    /// Changes which logical rows have mounted cells.
    pub fn set_rendered_rows(&mut self, rows: Range<usize>, cx: &mut Context<Self>) {
        let rows = rows.start.min(self.selection.rows)..rows.end.min(self.selection.rows);
        if rows != self.rendered_rows {
            self.rendered_rows = rows;
            self.bounds.borrow_mut().iter_mut().for_each(Vec::clear);
            cx.notify();
        }
    }

    /// Reorders logical cells by their previous indices, retaining their native handles.
    pub fn reorder_cells(&mut self, order: &[usize], cx: &mut Context<Self>) -> bool {
        let mut seen = vec![false; self.items.len()];
        if order.len() != seen.len()
            || order.iter().any(|&index| {
                seen.get_mut(index)
                    .is_none_or(|entry| std::mem::replace(entry, true))
            })
        {
            return false;
        }
        let old_stop = self.tab_stop(self.selection.active());
        self.items = order
            .iter()
            .map(|&index| self.items[index].clone())
            .collect();
        self.handles = order
            .iter()
            .map(|&index| self.handles[index].clone())
            .collect();
        let tab_stop = self.tab_stop(self.selection.active());
        for index in [old_stop, tab_stop].into_iter().flatten() {
            self.update_cell(index, tab_stop, cx);
        }
        cx.notify();
        true
    }

    /// Assigns the handle used when rendering this cell. A later assignment supersedes it.
    pub fn bind_cell_handle(
        &mut self,
        cell: GridCell,
        handle: FocusHandle,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self
            .index(cell)
            .filter(|&index| cell.col < self.selection.grid.columns && index < self.handles.len())
        else {
            return false;
        };
        if let Some(old_index) = self.handles.iter().position(|old| old == &handle)
            && old_index != index
        {
            self.handles[old_index] = cx.focus_handle();
        }
        self.handles[index] = handle;
        cx.notify();
        true
    }

    /// Activates a cell and focuses it as soon as its row is mounted.
    pub fn focus_cell(
        &mut self,
        cell: GridCell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if cell.col >= self.selection.grid.columns
            || self
                .index(cell)
                .and_then(|index| self.items.get(index))
                .is_none_or(|item| item.disabled)
        {
            return false;
        }
        let before = self.selection_state();
        let previous = before.0;
        self.selection.set_active(Some(cell));
        if self.rendered_rows.contains(&cell.row) {
            self.reveal_cell(cell);
            cx.notify();
        }
        self.focus_active(previous, window, cx);
        if previous != Some(cell) {
            self.changed(before, cx);
        }
        true
    }

    fn cell_handle(&self, cell: GridCell) -> Option<&FocusHandle> {
        if !self.rendered_rows.contains(&cell.row) {
            return None;
        }
        self.index(cell).and_then(|index| self.handles.get(index))
    }

    fn focus_active(
        &mut self,
        previous: Option<GridCell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending_focus = None;
        let Some(target) = self.selection.active() else {
            return;
        };
        if let Some(handle) = self
            .cell_handle(target)
            .filter(|handle| handle.is_rendered(window))
        {
            handle.focus(window, cx);
        } else {
            self.pending_focus = Some(PendingCellFocus {
                target,
                previous,
                source: window.focused(cx),
            });
            cx.notify();
        }
    }

    fn cancel_pending_focus(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending_focus.take() {
            let previous = pending.previous.filter(|cell| {
                self.cell_handle(*cell)
                    .is_some_and(|handle| handle.is_rendered(window))
            });
            if self.selection.active() != previous {
                let before = self.selection_state();
                self.selection.set_active(previous);
                self.changed(before, cx);
            }
        }
    }

    fn settle_pending_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = &self.pending_focus else {
            return;
        };
        if let Some(focus) = window
            .focused(cx)
            .filter(|focus| focus.is_rendered(window) && Some(focus) != pending.source.as_ref())
        {
            if self.handles.contains(&focus) {
                self.pending_focus = None;
            } else {
                self.cancel_pending_focus(window, cx);
            }
        } else if let Some(handle) = self
            .cell_handle(pending.target)
            .filter(|handle| handle.is_rendered(window))
            .cloned()
        {
            self.reveal_cell(pending.target);
            self.pending_focus = None;
            handle.focus(window, cx);
            cx.notify();
        }
    }

    fn drag_at(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = self
            .bounds
            .borrow()
            .iter()
            .enumerate()
            .find_map(|(row, columns)| {
                columns
                    .iter()
                    .position(|bounds| bounds.contains(&point))
                    .map(|col| GridCell::new(row, col))
            });
        let before = self.selection_state();
        if let Some(cell) = hit
            && self.selection.pointer_move(cell)
        {
            self.changed(before, cx);
        }
    }

    fn schedule_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && !self.scroll_frame_pending {
            self.scroll_frame_pending = true;
            cx.on_next_frame(window, Self::auto_scroll);
        }
    }

    fn auto_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll_frame_pending = false;
        if !self.dragging {
            return;
        }
        let viewport = self.scroll.bounds();
        let point = window.mouse_position();
        let edge = px(24.);
        let step = |value: Pixels, start: Pixels, end: Pixels| {
            let edge = edge.min((end - start) / 2.);
            if value < start + edge {
                px(8.)
            } else if value > end - edge {
                px(-8.)
            } else {
                px(0.)
            }
        };
        let offset = self.scroll.offset();
        let max = self.scroll.max_offset();
        let next = gpui::point(
            (offset.x + step(point.x, viewport.left(), viewport.right()))
                .max(-max.x)
                .min(px(0.)),
            (offset.y + step(point.y, viewport.top(), viewport.bottom()))
                .max(-max.y)
                .min(px(0.)),
        );
        if next != offset {
            self.scroll.set_offset(next);
            cx.notify();
            self.schedule_scroll(window, cx);
        }
        let hit = gpui::point(
            point
                .x
                .max(viewport.left())
                .min((viewport.right() - px(1.)).max(viewport.left())),
            point
                .y
                .max(viewport.top())
                .min((viewport.bottom() - px(1.)).max(viewport.top())),
        );
        self.drag_at(hit, cx);
    }

    fn reveal_cell(&self, cell: GridCell) {
        if !self.rendered_rows.contains(&cell.row) {
            return;
        }
        let geometry = self.bounds.borrow();
        let Some(bounds) = geometry.get(cell.row).and_then(|row| row.get(cell.col)) else {
            self.scroll
                .scroll_to_item(cell.row - self.rendered_rows.start);
            return;
        };

        let viewport = self.scroll.bounds();
        let offset = self.scroll.offset();
        let mut bounds = *bounds;
        bounds.origin += offset - self.measured_offset.get();
        let max = self.scroll.max_offset();
        let reveal_axis = |start, end, view_start, view_end, offset: Pixels, max: Pixels| {
            let delta = if start < view_start {
                view_start - start
            } else if end > view_end {
                view_end - end
            } else {
                px(0.)
            };
            (offset + delta).clamp(-max, px(0.))
        };
        self.scroll.set_offset(gpui::point(
            reveal_axis(
                bounds.left(),
                bounds.right(),
                viewport.left(),
                viewport.right(),
                offset.x,
                max.x,
            ),
            reveal_axis(
                bounds.top(),
                bounds.bottom(),
                viewport.top(),
                viewport.bottom(),
                offset.y,
                max.y,
            ),
        ));
    }

    fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_focus = None;
        let control = key.modifiers.control || key.modifiers.platform;
        if control && !key.modifiers.alt && !key.modifiers.shift {
            if key.key.eq_ignore_ascii_case("c")
                && self.selection.copy(
                    |cell| {
                        self.index(cell)
                            .and_then(|index| self.items.get(index))
                            .map_or_else(String::new, |item| item.label.clone())
                    },
                    cx,
                )
            {
                cx.stop_propagation();
                return;
            }
            if key.key.eq_ignore_ascii_case("v")
                && let (Some(at), Some(cells)) =
                    (self.selection.active(), read_cells_from_clipboard(cx))
            {
                cx.emit(CellRangeEvent::Paste { at, cells });
                cx.stop_propagation();
                return;
            }
        }
        let before = self.selection_state();
        let result = self.selection.keydown(key, &self.items);
        if !result.handled {
            return;
        }
        if let Some(cell) = result.reveal {
            self.reveal_cell(cell);
            cx.notify();
        }
        if before.0 != self.selection.active() || (result.reveal.is_some() && !key.modifiers.shift)
        {
            self.focus_active(before.0, window, cx);
        }
        if before != self.selection_state() {
            self.changed(before, cx);
        }
        if let Some(message) = result.announcement {
            cx.emit(CellRangeEvent::Announcement(message));
        }
        cx.stop_propagation();
    }
}

impl EventEmitter<CellRangeEvent> for CellRangeGrid {}

impl Focusable for CellRangeGrid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.selection
            .active()
            .and_then(|cell| self.index(cell))
            .and_then(|index| self.handles.get(index))
            .unwrap_or(&self.root_focus)
            .clone()
    }
}

const CELL_MIN_WIDTH: f32 = 80.;

impl Render for CellRangeGrid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.focus_watch.is_none() {
            let entity = cx.weak_entity();
            let focus_out = window.on_focus_out(&self.root_focus, cx, move |_, window, cx| {
                let _ = entity.update(cx, |grid, cx| grid.settle_pending_focus(window, cx));
            });
            let entity = cx.weak_entity();
            let owner = window.window_handle();
            let keys = cx.intercept_keystrokes(move |_, window, cx| {
                if window.window_handle() == owner {
                    let _ = entity.update(cx, |grid, cx| {
                        if !grid.root_focus.contains_focused(window, cx) {
                            grid.cancel_pending_focus(window, cx);
                        }
                    });
                }
            });
            self.focus_watch = Some([focus_out, keys]);
        }
        if self.pending_focus.is_some() {
            let entity = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = entity.update(cx, |grid, cx| grid.settle_pending_focus(window, cx));
            });
        }
        let columns = self.selection.grid.columns;
        let finish_drag = cx.listener(|this, _, _, _| {
            this.dragging = false;
            this.selection.pointer_up();
        });
        let finish_outside = cx.listener(|this, _, _, _| {
            this.dragging = false;
            this.selection.pointer_up();
        });
        div()
            .id("cell-range-grid")
            .track_focus(&self.root_focus)
            .role(Role::Grid)
            .aria_row_count(self.selection.rows)
            .aria_column_count(columns)
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                this.key(&event.keystroke, window, cx)
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                this.cancel_pending_focus(window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.cancel_pending_focus(window, cx);
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                    if this.dragging {
                        this.drag_at(event.position, cx);
                        this.schedule_scroll(window, cx);
                    }
                }),
            )
            .on_mouse_exit(cx.listener(|this, _, window, cx| this.schedule_scroll(window, cx)))
            .on_mouse_up(MouseButton::Left, finish_drag)
            .on_mouse_up_out(MouseButton::Left, finish_outside)
            .children(
                self.items
                    .chunks(columns.max(1))
                    .enumerate()
                    .skip(self.rendered_rows.start)
                    .take(self.rendered_rows.len())
                    .map(|(row, items)| {
                        let geometry = self.bounds.clone();
                        let measured = self.measured_offset.clone();
                        let scroll = self.scroll.clone();
                        div()
                            .on_children_prepainted(move |children, _, _| {
                                measured.set(scroll.offset());
                                geometry.borrow_mut()[row] = children.to_vec()
                            })
                            .id(("grid-row", row))
                            .role(Role::Row)
                            .aria_row_index(row + 1)
                            .min_w(px(items.len() as f32 * CELL_MIN_WIDTH))
                            .flex()
                            .when(self.selection.grid.rtl, |d| d.flex_row_reverse())
                            .flex_none()
                            .children(items.iter().enumerate().map(|(col, item)| {
                                let cell = GridCell::new(row, col);
                                let index = row * columns + col;
                                let presentation = self.cells[index].read(cx);
                                let attrs = &presentation.range;
                                let mut element = div()
                                    .id(&self.handles[index])
                                    .track_focus(
                                        &self.handles[index]
                                            .clone()
                                            .tab_stop(presentation.tab_stop),
                                    )
                                    .role(Role::GridCell)
                                    .aria_column_index(col + 1)
                                    .aria_selected(attrs.selected)
                                    .flex_none()
                                    .min_w(px(CELL_MIN_WIDTH))
                                    .p_1()
                                    .focus(|style| style.bg(rgb(palette.selection)))
                                    .child(item.label.clone());
                                if attrs.selected {
                                    element = element
                                        .bg(rgb(palette.highlight))
                                        .border_color(rgb(palette.accent));
                                    for edge in &attrs.edges {
                                        element = match edge {
                                            CellRangeEdge::Top => element.border_t_1(),
                                            CellRangeEdge::Right if self.selection.grid.rtl => {
                                                element.border_l_1()
                                            }
                                            CellRangeEdge::Left if self.selection.grid.rtl => {
                                                element.border_r_1()
                                            }
                                            CellRangeEdge::Right => element.border_r_1(),
                                            CellRangeEdge::Bottom => element.border_b_1(),
                                            CellRangeEdge::Left => element.border_l_1(),
                                        };
                                    }
                                }
                                if item.disabled {
                                    element = element.aria_description("Unavailable");
                                } else {
                                    element = element.on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |this,
                                                  event: &gpui::MouseDownEvent,
                                                  window,
                                                  cx| {
                                                let before = this.selection_state();
                                                this.selection
                                                    .pointer_down(cell, event.modifiers.shift);
                                                if !event.modifiers.shift || before.0.is_none() {
                                                    this.focus_active(before.0, window, cx);
                                                }
                                                this.dragging =
                                                    this.selection.drag_anchor.is_some();
                                                this.schedule_scroll(window, cx);
                                                if before != this.selection_state() {
                                                    this.changed(before, cx);
                                                }
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            },
                                        ),
                                    );
                                }
                                element
                            }))
                    }),
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid")))]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext};

    struct FocusParts {
        source: FocusHandle,
        fallback: FocusHandle,
        other: FocusHandle,
        show_source: bool,
        recovery: FocusRecovery<()>,
    }

    impl Render for FocusParts {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(div().id("fallback").track_focus(&self.fallback))
                .child(div().id("other").track_focus(&self.other))
                .children(
                    self.show_source
                        .then(|| div().id("source").track_focus(&self.source)),
                )
        }
    }

    fn render_grid_frame(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
    }

    #[gpui::test]
    fn virtual_grid_lands_after_mount_and_arrows_advance_while_waiting(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(
                GridFocus::new(1),
                (0..10).map(|i| Item::new(i.to_string())).collect(),
                cx,
            )
        });
        cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_rendered_rows(0..1, cx)));
        render_grid_frame(cx);
        let observed = Rc::new(RefCell::new(Vec::new()));
        let events = observed.clone();
        let _subscription = cx.update(|window, cx| {
            let subscription = cx.subscribe(&grid, move |_, event: &CellRangeEvent, _| {
                if let CellRangeEvent::Changed { active, .. } = event {
                    events.borrow_mut().push(*active);
                }
            });
            grid.update(cx, |grid, cx| {
                grid.handles[0].focus(window, cx);
                assert!(grid.focus_cell(GridCell::new(1, 0), window, cx));
                assert!(grid.handles[0].is_focused(window));
            });
            subscription
        });
        assert_eq!(*observed.borrow(), [Some(GridCell::new(1, 0))]);
        cx.simulate_keystrokes("down");
        assert_eq!(
            *observed.borrow(),
            [Some(GridCell::new(1, 0)), Some(GridCell::new(2, 0))]
        );
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.handles[0].is_focused(window));
                grid.set_rendered_rows(0..3, cx);
                assert!(grid.handles[0].is_focused(window));
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            assert!(grid.read(cx).handles[2].is_focused(window));
        });
        assert_eq!(observed.borrow().len(), 2);
    }

    #[gpui::test]
    fn native_destroyed_grid_leaves_focus_on_its_source(cx: &mut TestAppContext) {
        struct Host {
            grid: Option<gpui::Entity<CellRangeGrid>>,
            source: FocusHandle,
            target: FocusHandle,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .children(self.grid.clone())
                    .children(self.grid.is_none().then(|| {
                        div()
                            .child(div().id("source").track_focus(&self.source))
                            .child(div().id("late-target").track_focus(&self.target))
                    }))
            }
        }

        let (host, cx) = cx.add_window_view(|_, cx| {
            let source = cx.focus_handle();
            let target = cx.focus_handle();
            let grid = cx.new(|cx| {
                let mut grid =
                    CellRangeGrid::new(GridFocus::new(1), ["a", "b"].map(Item::new).into(), cx);
                grid.set_rendered_rows(0..1, cx);
                assert!(grid.bind_cell_handle(GridCell::new(0, 0), source.clone(), cx));
                assert!(grid.bind_cell_handle(GridCell::new(1, 0), target.clone(), cx));
                grid
            });
            Host {
                grid: Some(grid),
                source,
                target,
            }
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            let grid = host.read(cx).grid.clone().unwrap();
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(1, 0), window, cx));
            });
            let host = host.read(cx);
            assert!(host.source.is_focused(window));
            assert!(!host.target.is_rendered(window));
        });
        let destroyed = cx.update(|_, cx| {
            host.update(cx, |host, cx| {
                let grid = host.grid.take().unwrap().downgrade();
                cx.notify();
                grid
            })
        });
        render_grid_frame(cx);
        cx.simulate_keystrokes("pagedown");
        render_grid_frame(cx);
        cx.update(|window, cx| {
            let host = host.read(cx);
            assert!(destroyed.upgrade().is_none());
            assert!(host.target.is_rendered(window));
            assert!(host.source.is_focused(window));
        });
    }

    #[gpui::test]
    fn virtual_grid_new_rendered_move_supersedes_a_wait(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(
                GridFocus::new(1),
                (0..3).map(|i| Item::new(i.to_string())).collect(),
                cx,
            )
        });
        cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_rendered_rows(0..2, cx)));
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(2, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(1, 0), window, cx));
                assert!(grid.handles[1].is_focused(window));
                grid.set_rendered_rows(0..3, cx);
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| assert!(grid.read(cx).handles[1].is_focused(window)));
    }

    struct VirtualGridHost {
        grid: gpui::Entity<CellRangeGrid>,
        other: FocusHandle,
    }

    impl Render for VirtualGridHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w(px(100.))
                        .h(px(50.))
                        .child(self.grid.clone()),
                )
                .child(div().id("other").track_focus(&self.other))
        }
    }

    #[gpui::test]
    fn native_grid_reveals_late_mounted_focus(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(|_, cx| VirtualGridHost {
            grid: cx.new(|cx| {
                let mut grid = CellRangeGrid::new(
                    GridFocus::new(1),
                    (0..10).map(|row| Item::new(row.to_string())).collect(),
                    cx,
                );
                grid.set_rendered_rows(0..1, cx);
                grid
            }),
            other: cx.focus_handle(),
        });
        let grid = cx.update(|_, cx| host.read(cx).grid.clone());
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(9, 0), window, cx));
                assert!(grid.handles[0].is_focused(window));
                grid.set_rendered_rows(0..10, cx);
            })
        });
        render_grid_frame(cx);
        render_grid_frame(cx);
        cx.update(|window, cx| {
            let grid = grid.read(cx);
            assert!(grid.handles[9].is_focused(window));
            let target = grid.bounds.borrow()[9][0];
            let viewport = grid.scroll.bounds();
            assert!(grid.scroll.offset().y < px(0.));
            assert!(target.top() >= viewport.top() && target.bottom() <= viewport.bottom());
        });
    }

    #[gpui::test]
    fn native_grid_reveals_a_late_cell_on_both_axes(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(|_, cx| VirtualGridHost {
            grid: cx.new(|cx| {
                let mut grid =
                    CellRangeGrid::new(GridFocus::new(3), vec![Item::new("cell"); 6], cx);
                grid.set_rendered_rows(0..1, cx);
                grid
            }),
            other: cx.focus_handle(),
        });
        let grid = cx.update(|_, cx| host.read(cx).grid.clone());
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(1, 2), window, cx));
                assert!(grid.handles[0].is_focused(window));
                grid.set_rendered_rows(0..2, cx);
            })
        });
        render_grid_frame(cx);
        render_grid_frame(cx);
        cx.update(|window, cx| {
            let grid = grid.read(cx);
            assert!(grid.handles[5].is_focused(window));
            assert!(
                grid.scroll.offset().x < px(0.),
                "viewport {:?}, max offset {:?}, cell {:?}",
                grid.scroll.bounds(),
                grid.scroll.max_offset(),
                grid.bounds.borrow()[1][2],
            );
            assert!(grid.scroll.offset().y < px(0.));
            let target = grid.bounds.borrow()[1][2];
            let viewport = grid.scroll.bounds();
            assert!(target.right() <= viewport.right() && target.bottom() <= viewport.bottom());
        });
        grid.update_in(cx, |grid, window, cx| {
            assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
            assert_eq!(grid.scroll.offset(), gpui::Point::default());
            assert!(grid.focus_cell(GridCell::new(1, 2), window, cx));
            assert!(grid.scroll.offset().y < px(0.) && grid.scroll.offset().x < px(0.));
        });
    }

    #[gpui::test]
    fn virtual_grid_external_focus_cancels_wait_and_restores_tab_stop(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(|_, cx| VirtualGridHost {
            grid: cx.new(|cx| {
                CellRangeGrid::new(GridFocus::new(1), ["a", "b"].map(Item::new).into(), cx)
            }),
            other: cx.focus_handle(),
        });
        let (grid, other) = cx.update(|_, cx| {
            let host = host.read(cx);
            (host.grid.clone(), host.other.clone())
        });
        cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_rendered_rows(0..1, cx)));
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                grid.focus_cell(GridCell::new(0, 0), window, cx);
                grid.focus_cell(GridCell::new(1, 0), window, cx);
                assert_eq!(grid.selection.active(), Some(GridCell::new(1, 0)));
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| other.focus(window, cx));
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert_eq!(grid.selection.active(), Some(GridCell::new(0, 0)));
                assert!(other.is_focused(window));
                grid.set_rendered_rows(0..2, cx);
            })
        });
        render_grid_frame(cx);
        cx.update(|window, _| assert!(other.is_focused(window)));
    }

    #[gpui::test]
    fn native_grid_last_cell_handle_assignment_wins(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(GridFocus::new(1), ["a", "b"].map(Item::new).into(), cx)
        });
        let cell = GridCell::new(1, 0);
        let newest = cx.update(|_, cx| {
            grid.update(cx, |grid, cx| {
                let first = cx.focus_handle();
                let second = cx.focus_handle();
                assert!(grid.bind_cell_handle(cell, first.clone(), cx));
                assert!(grid.bind_cell_handle(cell, second, cx));
                assert!(grid.bind_cell_handle(cell, first.clone(), cx));
                first
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(cell, window, cx));
                assert!(newest.is_focused(window));
            })
        });
    }

    fn assert_page_input_cancels_virtual_grid_wait(
        cx: &mut TestAppContext,
        input: impl FnOnce(&mut gpui::VisualTestContext),
    ) {
        let (host, cx) = cx.add_window_view(|_, cx| VirtualGridHost {
            grid: cx.new(|cx| {
                CellRangeGrid::new(GridFocus::new(1), ["a", "b", "c"].map(Item::new).into(), cx)
            }),
            other: cx.focus_handle(),
        });
        let grid = cx.update(|_, cx| host.read(cx).grid.clone());
        cx.update(|_, cx| grid.update(cx, |grid, cx| grid.set_rendered_rows(0..1, cx)));
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(grid.focus_cell(GridCell::new(2, 0), window, cx));
                grid.set_rendered_rows(1..1, cx);
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| assert!(focus_lost(window, cx)));
        input(cx);
        cx.update(|_, cx| {
            grid.update(cx, |grid, cx| {
                assert_eq!(grid.selection.active(), None);
                grid.set_rendered_rows(2..3, cx);
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| assert!(focus_lost(window, cx)));
    }

    #[gpui::test]
    fn native_page_key_cancels_virtual_grid_wait(cx: &mut TestAppContext) {
        assert_page_input_cancels_virtual_grid_wait(cx, |cx| cx.simulate_keystrokes("pagedown"));
    }

    #[gpui::test]
    fn native_page_press_cancels_virtual_grid_wait(cx: &mut TestAppContext) {
        assert_page_input_cancels_virtual_grid_wait(cx, |cx| {
            cx.simulate_mouse_down(
                gpui::point(px(150.), px(100.)),
                MouseButton::Left,
                Default::default(),
            );
        });
    }

    #[gpui::test]
    fn native_arrow_navigation_follows_reordered_cell_handles(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(GridFocus::new(1), ["a", "b", "c"].map(Item::new).into(), cx)
        });
        render_grid_frame(cx);
        let handles = cx.update(|window, cx| {
            let handles = grid.read(cx).handles.clone();
            handles[0].focus(window, cx);
            handles
        });
        cx.simulate_keystrokes("down");
        cx.update(|window, _| assert!(handles[1].is_focused(window)));
        cx.update(|_, cx| grid.update(cx, |grid, cx| assert!(grid.reorder_cells(&[2, 1, 0], cx))));
        render_grid_frame(cx);
        cx.update(|window, cx| {
            grid.update(cx, |grid, cx| {
                assert!(grid.focus_cell(GridCell::new(0, 0), window, cx));
                assert!(handles[2].is_focused(window));
            })
        });
        cx.simulate_keystrokes("down");
        cx.update(|window, _| assert!(handles[1].is_focused(window)));
        cx.simulate_keystrokes("down");
        cx.update(|window, _| assert!(handles[0].is_focused(window)));
    }

    #[gpui::test]
    fn native_pointer_paints_across_cells(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(
                GridFocus::new(3),
                (0..9).map(|index| Item::new(index.to_string())).collect(),
                cx,
            )
        });
        cx.run_until_parked();
        let (start, end, extend) = cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let bounds = grid.read(cx).bounds.borrow();
            (
                gpui::point(bounds[0][0].left() + px(6.), bounds[0][0].center().y),
                bounds[2][2].center(),
                bounds[1][1].center(),
            )
        });
        let history = Rc::new(RefCell::new(Vec::new()));
        let observed = history.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&grid, move |_, event: &CellRangeEvent, _| {
                if let CellRangeEvent::Changed { active, range } = event {
                    observed.borrow_mut().push((*active, *range));
                }
            })
        });
        let anchor = GridCell::new(0, 0);
        cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::default());
        assert!(history.borrow().is_empty());
        cx.simulate_mouse_move(end, MouseButton::Left, gpui::Modifiers::default());
        assert_eq!(
            history.borrow().as_slice(),
            &[(
                Some(anchor),
                Some(CellRange {
                    anchor,
                    end: GridCell::new(2, 2),
                })
            )]
        );
        cx.simulate_mouse_up(end, MouseButton::Left, gpui::Modifiers::default());
        assert_eq!(history.borrow().len(), 1);
        cx.simulate_mouse_down(
            extend,
            MouseButton::Left,
            gpui::Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        cx.update(|window, cx| {
            let grid = grid.read(cx);
            let expected = Some(CellRange {
                anchor,
                end: GridCell::new(1, 1),
            });
            assert_eq!(grid.selection().range(), expected);
            assert!(grid.handles[0].is_focused(window));
            assert_eq!(history.borrow().last(), Some(&(Some(anchor), expected)));
        });
    }

    fn assert_control_corners(
        cx: &mut TestAppContext,
        count: usize,
        first: usize,
        keys: &[(&str, usize)],
    ) {
        use gpui::VisualContext;
        let (grid, cx) = cx.add_window_view(|_, cx| {
            let items = (0..count)
                .map(|index| {
                    let mut item = Item::new(index.to_string());
                    item.disabled = index < first;
                    item
                })
                .collect();
            CellRangeGrid::new(GridFocus::new(3), items, cx)
        });
        cx.focus(&grid);
        for &(key, index) in keys {
            cx.simulate_keystrokes(key);
            cx.update(|window, cx| {
                let grid = grid.read(cx);
                assert_eq!(
                    grid.selection().active(),
                    Some(GridCell::new(index / 3, index % 3))
                );
                assert!(grid.handles[index].is_focused(window));
            });
        }
    }

    #[gpui::test]
    fn native_grid_enters_at_first_enabled_cell(cx: &mut TestAppContext) {
        let (grid, cx) = cx.add_window_view(|_, cx| {
            let mut items = ["disabled", "first", "next"].map(Item::new);
            items[0].disabled = true;
            CellRangeGrid::new(GridFocus::new(3), items.into(), cx)
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            window.focus_next(cx);
            assert!(grid.read(cx).handles[1].is_focused(window));
        });
        cx.simulate_keystrokes("left");
        cx.update(|window, cx| {
            let grid = grid.read(cx);
            assert!(grid.handles[1].is_focused(window));
            assert_eq!(grid.selection.active(), Some(GridCell::new(0, 1)));
        });
        cx.simulate_keystrokes("right");
        cx.update(|window, cx| {
            let grid = grid.read(cx);
            assert!(grid.handles[2].is_focused(window));
            assert_eq!(grid.selection.active(), Some(GridCell::new(0, 2)));
        });
    }

    #[gpui::test]
    fn native_control_end_reaches_the_partial_last_row(cx: &mut TestAppContext) {
        assert_control_corners(cx, 13, 0, &[("ctrl-end", 12)]);
    }

    #[gpui::test]
    fn native_control_home_skips_disabled_leading_cells(cx: &mut TestAppContext) {
        assert_control_corners(cx, 12, 2, &[("ctrl-end", 11), ("ctrl-home", 2)]);
    }

    #[gpui::test]
    fn native_control_corners_in_a_full_grid(cx: &mut TestAppContext) {
        assert_control_corners(
            cx,
            9,
            0,
            &[("right", 1), ("ctrl-end", 8), ("left", 7), ("ctrl-home", 0)],
        );
    }

    #[gpui::test]
    fn native_spatial_focus_uses_screen_positions(cx: &mut TestAppContext) {
        let (parts, cx) = cx.add_window_view(|_, cx| FocusParts {
            source: cx.focus_handle(),
            fallback: cx.focus_handle(),
            other: cx.focus_handle(),
            show_source: true,
            recovery: create_focus_recovery(|_, _, _| None),
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            let parts = parts.read(cx);
            let rect = |left, top| SpatialRect {
                left,
                top,
                right: left + 50.,
                bottom: top + 50.,
            };
            let items = [
                (parts.source.clone(), rect(0., 0.)),
                (parts.fallback.clone(), rect(200., 0.)),
                (parts.other.clone(), rect(20., 150.)),
            ];
            items[0].0.focus(window, cx);
            assert!(focus_spatial_move(
                &Keystroke::parse("down").unwrap(),
                &items[0].0,
                &items,
                window,
                cx
            ));
            assert!(items[2].0.is_focused(window));
            assert!(focus_spatial_move(
                &Keystroke::parse("right").unwrap(),
                &items[2].0,
                &items,
                window,
                cx
            ));
            assert!(items[1].0.is_focused(window));
        });
    }

    #[gpui::test]
    fn native_grid_notifies_only_the_old_and_new_tab_stops(cx: &mut TestAppContext) {
        for rows in [10, 500, 2000] {
            let (grid, cx) = cx.add_window_view(|_, cx| {
                let items = (0..rows * 10).map(|_| Item::new("cell")).collect();
                let mut grid = CellRangeGrid::new(GridFocus::new(10), items, cx);
                grid.set_rendered_rows(0..4, cx);
                grid
            });
            let changed = Rc::new(RefCell::new(HashSet::new()));
            let _subscriptions = cx.update(|window, cx| {
                grid.update(cx, |grid, cx| {
                    grid.focus_cell(GridCell::new(0, 0), window, cx)
                });
                grid.read(cx)
                    .cells
                    .clone()
                    .iter()
                    .enumerate()
                    .map(|(index, cell)| {
                        let changed = changed.clone();
                        cx.observe(cell, move |_, _| {
                            changed.borrow_mut().insert(index);
                        })
                    })
                    .collect::<Vec<_>>()
            });
            render_grid_frame(cx);
            cx.simulate_keystrokes("down");
            assert_eq!(*changed.borrow(), HashSet::from([0, 10]), "{rows} rows");
            cx.update(|window, cx| {
                let grid = grid.read(cx);
                assert!(!grid.cells[0].read(cx).tab_stop);
                assert!(grid.cells[10].read(cx).tab_stop);
                assert!(grid.handles[10].is_focused(window));
            });
        }
    }

    #[gpui::test]
    fn native_grid_notifies_only_the_new_row_and_former_edge(cx: &mut TestAppContext) {
        for rows in [10, 500, 2000] {
            let (grid, cx) = cx.add_window_view(|_, cx| {
                let items = (0..rows * 10).map(|_| Item::new("cell")).collect();
                let mut grid = CellRangeGrid::new(GridFocus::new(10), items, cx);
                grid.set_rendered_rows(0..4, cx);
                grid
            });
            let changed = Rc::new(RefCell::new(HashSet::new()));
            let anchor = GridCell::new(1, 0);
            let _subscriptions = cx.update(|window, cx| {
                grid.update(cx, |grid, cx| {
                    grid.focus_cell(anchor, window, cx);
                    grid.select(
                        Some(CellRange {
                            anchor,
                            end: GridCell::new(2, 4),
                        }),
                        cx,
                    );
                });
                grid.read(cx)
                    .cells
                    .clone()
                    .iter()
                    .enumerate()
                    .map(|(index, cell)| {
                        let changed = changed.clone();
                        cx.observe(cell, move |_, _| {
                            changed.borrow_mut().insert(index);
                        })
                    })
                    .collect::<Vec<_>>()
            });
            cx.update(|_, cx| {
                grid.update(cx, |grid, cx| {
                    assert!(grid.select(
                        Some(CellRange {
                            anchor,
                            end: GridCell::new(3, 4)
                        }),
                        cx
                    ));
                })
            });
            assert_eq!(
                *changed.borrow(),
                (20..25).chain(30..35).collect(),
                "{rows} rows"
            );
            cx.update(|_, cx| {
                let grid = grid.read(cx);
                assert!(
                    !grid.cells[22]
                        .read(cx)
                        .range
                        .edges
                        .contains(&CellRangeEdge::Bottom)
                );
                assert!(
                    grid.cells[32]
                        .read(cx)
                        .range
                        .edges
                        .contains(&CellRangeEdge::Bottom)
                );
            });
        }
    }

    #[gpui::test]
    fn native_grid_announces_an_accepted_select_all(cx: &mut TestAppContext) {
        use gpui::VisualContext;
        let (grid, cx) = cx.add_window_view(|_, cx| {
            let mut grid = CellRangeGrid::new(GridFocus::new(4), vec![Item::new("cell"); 20], cx);
            grid.selection.on_change(|_, _| true);
            grid
        });
        let heard = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let heard = heard.clone();
            cx.subscribe(&grid, move |_, event: &CellRangeEvent, _| {
                if let CellRangeEvent::Announcement(message) = event {
                    heard.borrow_mut().push(message.clone());
                }
            })
        });
        cx.focus(&grid);
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(*heard.borrow(), ["5 rows by 4 columns selected"]);
    }

    #[gpui::test]
    fn native_copy_paste_reports_the_active_cell_and_decoded_values(cx: &mut TestAppContext) {
        use gpui::VisualContext;
        let (grid, cx) = cx.add_window_view(|_, cx| {
            let items = ["00", "01", "10", "a \"b\"\tc"]
                .into_iter()
                .map(Item::new)
                .collect();
            CellRangeGrid::new(GridFocus::new(2), items, cx)
        });
        let observed = Rc::new(RefCell::new(Vec::new()));
        let events = observed.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&grid, move |_, event: &CellRangeEvent, _| {
                if let CellRangeEvent::Paste { at, cells } = event {
                    events.borrow_mut().push((*at, cells.clone()));
                }
            })
        });
        cx.focus(&grid);
        cx.simulate_keystrokes("ctrl-a ctrl-c");
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard()
                    .and_then(|item| item.text())
                    .as_deref(),
                Some("00\t01\n10\t\"a \"\"b\"\"\tc\"")
            );
        });
        assert!(observed.borrow().is_empty());
        cx.simulate_keystrokes("down ctrl-v");
        assert_eq!(
            &*observed.borrow(),
            &[(
                GridCell::new(1, 0),
                vec![
                    vec!["00".to_owned(), "01".to_owned()],
                    vec!["10".to_owned(), "a \"b\"\tc".to_owned()]
                ]
            )]
        );
        cx.update(|_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string("1\t2\r\n3\t4\r\n".into()));
        });
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(
            observed.borrow().last(),
            Some(&(
                GridCell::new(1, 0),
                vec![
                    vec!["1".to_owned(), "2".to_owned()],
                    vec!["3".to_owned(), "4".to_owned()],
                ],
            ))
        );
        assert_eq!(cells_to_text(&[vec!["one"]]), "one");
    }

    #[gpui::test]
    fn focus_recovery_waits_for_removal_and_preserves_other_focus(cx: &mut TestAppContext) {
        let recoveries = Rc::new(std::cell::Cell::new(0));
        let observed = recoveries.clone();
        let (parts, cx) = cx.add_window_view(|_, cx| {
            let fallback = cx.focus_handle();
            let target = fallback.clone();
            FocusParts {
                source: cx.focus_handle(),
                fallback,
                other: cx.focus_handle(),
                show_source: true,
                recovery: create_focus_recovery(move |lost, _, _| {
                    assert_eq!(lost.key, "source");
                    observed.set(observed.get() + 1);
                    Some(target.clone())
                }),
            }
        });
        cx.update(|window, cx| {
            parts.update(cx, |parts, cx| {
                parts.source.focus(window, cx);
                parts
                    .recovery
                    .bind("source", (), parts.source.clone(), window, cx);
                parts.recovery.unbind(&parts.source, window, cx);
                parts
                    .recovery
                    .bind("source", (), parts.source.clone(), window, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(parts.read(cx).source.is_focused(window));
            assert_eq!(recoveries.get(), 0);
        });
        cx.update(|_, cx| {
            parts.update(cx, |parts, cx| {
                parts.show_source = false;
                cx.notify();
            });
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            assert!(focus_lost(window, cx));
            parts.update(cx, |parts, cx| {
                parts.recovery.unbind(&parts.source, window, cx);
                assert_eq!(recoveries.get(), 0);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(parts.read(cx).fallback.is_focused(window));
            assert_eq!(recoveries.get(), 1);
        });
        cx.update(|window, cx| {
            parts.update(cx, |parts, cx| {
                parts.other.focus(window, cx);
                let target = parts.fallback.clone();
                keep_focus(move |_, _| Some(target.clone()), window, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(parts.read(cx).other.is_focused(window));
        });
    }
    #[gpui::test]
    fn focus_recovery_preserves_focus_that_left_before_removal(cx: &mut TestAppContext) {
        let (parts, cx) = cx.add_window_view(|_, cx| FocusParts {
            source: cx.focus_handle(),
            fallback: cx.focus_handle(),
            other: cx.focus_handle(),
            show_source: true,
            recovery: create_focus_recovery(|_, _, _| panic!("focus already moved elsewhere")),
        });
        cx.update(|window, cx| {
            parts.update(cx, |parts, cx| {
                parts
                    .recovery
                    .bind("source", (), parts.source.clone(), window, cx);
                parts.source.focus(window, cx);
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            let other = parts.read(cx).other.clone();
            other.focus(window, cx);
        });
        render_grid_frame(cx);
        cx.update(|_, cx| {
            parts.update(cx, |parts, cx| {
                parts.show_source = false;
                cx.notify();
            })
        });
        render_grid_frame(cx);
        cx.update(|window, cx| {
            parts.update(cx, |parts, cx| {
                parts.recovery.unbind(&parts.source, window, cx);
                assert!(parts.other.is_focused(window));
            })
        });
        render_grid_frame(cx);
        render_grid_frame(cx);
        cx.update(|window, cx| assert!(parts.read(cx).other.is_focused(window)));
    }
}
