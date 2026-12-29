//! Rectangular grid selection from `foundation/selection/cell-range.ts`.

use crate::focus::{GridCell, GridFocus, GridFocusMove, GridFocusReason, navigation_key};
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "selection")))]
use crate::focus::{SpatialRect, nearest_in_direction, spatial_key};
use crate::kernel::{ChangeOptions, ChangeSource, EventDetails, InputEvent};
use crate::navigation::{GridNavigation, Item, NavigationKey};
use gpui::{App, ClipboardItem, FocusHandle, KeyDownEvent, MouseDownEvent, Subscription, Window};
use std::{cell::RefCell, rc::Rc};

/// Selection endpoints in gesture order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellRange {
    /// The fixed endpoint.
    pub anchor: GridCell,
    /// The moving endpoint.
    pub end: GridCell,
}

impl CellRange {
    /// Returns normalized, inclusive bounds.
    #[must_use]
    fn bounds(self) -> CellBounds {
        CellBounds {
            top: self.anchor.row.min(self.end.row),
            bottom: self.anchor.row.max(self.end.row),
            left: self.anchor.col.min(self.end.col),
            right: self.anchor.col.max(self.end.col),
        }
    }
}

/// A rectangle of zero-based inclusive indices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellBounds {
    /// First row.
    pub top: usize,
    /// First column.
    pub left: usize,
    /// Last row.
    pub bottom: usize,
    /// Last column.
    pub right: usize,
}

impl CellBounds {
    /// Checks whether a location lies in the rectangle.
    #[must_use]
    fn contains(self, cell: GridCell) -> bool {
        (self.top..=self.bottom).contains(&cell.row) && (self.left..=self.right).contains(&cell.col)
    }
}

/// Returns the default English accessibility message for the rectangle.
#[must_use]
#[doc(alias = "cellRangeMessage")]
pub fn cell_range_message(bounds: CellBounds) -> String {
    let rows = bounds.bottom.saturating_sub(bounds.top).saturating_add(1);
    let cols = bounds.right.saturating_sub(bounds.left).saturating_add(1);
    if rows == 1 && cols == 1 {
        return "1 cell selected".into();
    }
    let row_label = if rows == 1 { "row" } else { "rows" };
    let col_label = if cols == 1 { "column" } else { "columns" };
    format!("{rows} {row_label} by {cols} {col_label} selected")
}

/// Cell keys and affected cells for selecting range updates.
#[doc(alias = "byCellRange")]
pub const BY_CELL_RANGE: ByCellRange = ByCellRange;

/// Selects updates for cells that enter or leave a range or lie on moved edges.
#[derive(Clone, Copy, Debug)]
pub struct ByCellRange;

impl ByCellRange {
    /// Returns the key used to index a cell.
    #[must_use]
    pub fn values(self, cell: GridCell) -> [String; 1] {
        [format!("{}:{}", cell.row, cell.col)]
    }

    /// Reports the affected cell keys.
    pub fn moved(
        self,
        previous: Option<CellRange>,
        next: Option<CellRange>,
        mut notify: impl FnMut(String),
    ) {
        cell_range_moved(previous, next, |cell| {
            let [key] = self.values(cell);
            notify(key);
        });
    }
}

/// Reports cells entering or leaving the range, plus cells on moved edges.
/// Corner cells may be reported more than once.
pub(crate) fn cell_range_moved(
    previous: Option<CellRange>,
    next: Option<CellRange>,
    mut notify: impl FnMut(GridCell),
) {
    let before = previous.map(CellRange::bounds);
    let after = next.map(CellRange::bounds);
    if before == after {
        return;
    }
    for (bounds, other) in [(before, after), (after, before)] {
        let Some(bounds) = bounds else { continue };
        for row in bounds.top..=bounds.bottom {
            let mut emit = |col| notify(GridCell::new(row, col));
            match other.filter(|other| (other.top..=other.bottom).contains(&row)) {
                Some(other) => {
                    if bounds.left < other.left {
                        (bounds.left..=bounds.right.min(other.left - 1)).for_each(&mut emit);
                    }
                    if bounds.right > other.right {
                        (bounds.left.max(other.right + 1)..=bounds.right).for_each(&mut emit);
                    }
                }
                None => (bounds.left..=bounds.right).for_each(emit),
            }
        }
    }
    if let (Some(before), Some(after)) = (before, after) {
        let mut row = |bounds: CellBounds, row| {
            (bounds.left..=bounds.right).for_each(|col| notify(GridCell::new(row, col)));
        };
        if before.top != after.top {
            row(before, before.top);
            row(after, after.top);
        }
        if before.bottom != after.bottom {
            row(before, before.bottom);
            row(after, after.bottom);
        }
        let mut col = |bounds: CellBounds, col| {
            (bounds.top..=bounds.bottom).for_each(|row| notify(GridCell::new(row, col)));
        };
        if before.left != after.left {
            col(before, before.left);
            col(after, after.left);
        }
        if before.right != after.right {
            col(before, before.right);
            col(after, after.right);
        }
    }
}

/// Encodes rows in spreadsheet clipboard format.
#[must_use]
#[doc(alias = "cellsToText")]
pub fn cells_to_text(rows: &[Vec<impl AsRef<str>>]) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    let cell = cell.as_ref();
                    if cell.contains(['\t', '\n', '\r', '"']) {
                        format!("\"{}\"", cell.replace('"', "\"\""))
                    } else {
                        cell.to_owned()
                    }
                })
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Decodes spreadsheet clipboard text, accepting CRLF, LF, and CR row endings.
#[must_use]
#[doc(alias = "textToCells")]
pub fn text_to_cells(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.next_if_eq(&'"').is_some() => cell.push('"'),
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\t' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' | '\r' if !quoted => {
                if ch == '\r' {
                    chars.next_if_eq(&'\n');
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(ch),
        }
    }
    if rows.is_empty() || !row.is_empty() || !cell.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Reads spreadsheet cells from the native clipboard.
pub fn read_cells_from_clipboard(cx: &App) -> Option<Vec<Vec<String>>> {
    cx.read_from_clipboard()?
        .text()
        .map(|text| text_to_cells(&text))
}

/// Why a selection changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellRangeReason {
    /// Keyboard navigation.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// A pointer press.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A drag across cells.
    #[doc(alias = "drag")]
    Drag,
    /// A programmatic request.
    #[doc(alias = "imperative")]
    Imperative,
}

/// One side of the selected rectangle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellRangeEdge {
    /// Top side.
    Top,
    /// Right side.
    Right,
    /// Bottom side.
    Bottom,
    /// Left side.
    Left,
}

/// Accessibility and styling state for a grid cell.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CellRangeAttrs {
    /// Whether the cell belongs to an explicit range.
    pub selected: bool,
    /// Range sides occupied by the cell, in clockwise order starting at the top.
    pub edges: Vec<CellRangeEdge>,
}

/// Result of handling a selection keystroke.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CellRangeKeyResult {
    /// Whether to consume the key.
    pub handled: bool,
    /// Cell to reveal, even when a selection change is refused.
    pub reveal: Option<GridCell>,
    /// Accessibility message after an accepted selection change.
    pub announcement: Option<String>,
}

type RangeChange = dyn FnMut(Option<CellRange>, EventDetails<CellRangeReason, InputEvent>) -> bool;

impl From<CellRangeReason> for ChangeOptions<CellRangeReason> {
    fn from(reason: CellRangeReason) -> Self {
        Self {
            reason: Some(reason),
            event: None,
        }
    }
}

/// Reads and writes the store field that contains the current range.
#[derive(Clone)]
pub struct CellRangeKey {
    /// Reads the current range.
    pub get: Rc<dyn Fn() -> Option<CellRange>>,
    /// Writes an accepted range.
    pub set: Rc<dyn Fn(Option<CellRange>)>,
}

impl std::fmt::Debug for CellRangeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CellRangeKey").finish_non_exhaustive()
    }
}

/// Rectangle selection and active cell for a row-major grid.
pub struct CellRangeSelection {
    pub(crate) grid: GridNavigation,
    pub(crate) rows: usize,
    active: Option<GridCell>,
    focus: RefCell<Option<GridFocus>>,
    range: Option<CellRange>,
    key: Option<CellRangeKey>,
    drag: Option<(GridCell, MouseDownEvent)>,
    reveal: Option<Box<dyn Fn(GridCell)>>,
    on_change: Option<Box<RangeChange>>,
    message: Box<dyn Fn(CellBounds) -> String>,
}

impl std::fmt::Debug for CellRangeSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CellRangeSelection")
            .field("grid", &self.grid)
            .field("rows", &self.rows)
            .field("active", &self.active())
            .field("range", &self.range)
            .field("drag", &self.drag)
            .finish_non_exhaustive()
    }
}

/// Settings for a rectangular native grid selection.
pub struct CellRangeOptions {
    /// Reads and writes the range in a primitive store. Omit to keep local state.
    pub key: Option<CellRangeKey>,
    /// Native grid navigation settings, including page size and direction.
    pub grid: GridNavigation,
    /// How many rows the range can reach.
    pub rows: usize,
    /// How many columns the range can reach.
    pub cols: usize,
    /// Reveals an unmounted cell when keyboard selection extends to it.
    pub reveal: Option<Box<dyn Fn(GridCell)>>,
    /// May veto a proposed change. Omit to accept it.
    pub set: Option<Box<RangeChange>>,
    /// Formats the announcement used for keyboard selection.
    pub message: Option<Box<dyn Fn(CellBounds) -> String>>,
}

impl CellRangeOptions {
    /// Uses the supplied grid navigation and row count.
    #[must_use]
    pub fn new(grid: GridNavigation, rows: usize) -> Self {
        Self {
            key: None,
            grid,
            rows,
            cols: grid.columns,
            reveal: None,
            set: None,
            message: None,
        }
    }
}

impl std::fmt::Debug for CellRangeOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CellRangeOptions")
            .field("grid", &self.grid)
            .field("rows", &self.rows)
            .field("cols", &self.cols)
            .finish_non_exhaustive()
    }
}

/// Creates a selection model with the supplied native grid dimensions.
#[must_use]
#[doc(alias = "createCellRange")]
pub fn create_cell_range(options: CellRangeOptions) -> CellRangeSelection {
    CellRangeSelection {
        grid: GridNavigation {
            columns: options.cols,
            ..options.grid
        },
        rows: options.rows,
        active: None,
        focus: RefCell::default(),
        range: None,
        key: options.key,
        drag: None,
        reveal: options.reveal,
        on_change: options.set,
        message: options
            .message
            .unwrap_or_else(|| Box::new(cell_range_message)),
    }
}

impl CellRangeSelection {
    /// Joins a rendered cell to the native focus grid.
    ///
    /// Keep the returned subscription until the cell unmounts. The adapter
    /// forwards pointer hits to the range using the same cell coordinates.
    /// Bind every cell of a selection to the same grid, which owns its active cell.
    pub fn bind(
        &self,
        grid: &GridFocus,
        handle: FocusHandle,
        cell: GridCell,
        window: &mut Window,
    ) -> Subscription {
        self.focus.replace(Some(grid.clone()));
        grid.bind(handle, cell, window)
    }

    /// Returns the explicitly selected range.
    #[must_use]
    pub fn range(&self) -> Option<CellRange> {
        self.key
            .as_ref()
            .map_or_else(|| self.range, |key| (key.get)())
    }

    fn write_range(&mut self, range: Option<CellRange>) {
        if let Some(key) = &self.key {
            (key.set)(range);
        } else {
            self.range = range;
        }
    }

    /// Returns the active cell.
    #[must_use]
    pub fn active(&self) -> Option<GridCell> {
        let cell = match self.focus.borrow().as_ref() {
            Some(grid) => grid.active(),
            None => self.active,
        };
        cell.filter(|&cell| self.clamp(cell) == Some(cell))
    }

    /// Updates the active cell without changing the range.
    pub fn set_active(&mut self, cell: Option<GridCell>) {
        let cell = cell.filter(|&cell| self.clamp(cell) == Some(cell));
        if let Some(grid) = self.focus.get_mut() {
            grid.set_active(cell);
        } else {
            self.active = cell;
        }
    }

    /// Updates the dimensions, clipping selections and clearing a removed active cell.
    pub fn resize(&mut self, rows: usize, columns: usize) {
        if self.rows == rows && self.grid.columns == columns {
            return;
        }
        let active = self.active();
        self.rows = rows;
        self.grid.columns = columns;
        self.set_active(active);
        self.drag = None;
        self.select(self.range(), CellRangeReason::Imperative);
    }

    fn last(&self) -> Option<GridCell> {
        let grid = self.focus.borrow().clone();
        let (rows, cols) = grid
            .as_ref()
            .map_or((self.rows, self.grid.columns), GridFocus::dimensions);
        Some(GridCell::new(rows.checked_sub(1)?, cols.checked_sub(1)?))
    }

    fn clamp(&self, cell: GridCell) -> Option<GridCell> {
        let last = self.last()?;
        Some(GridCell::new(
            cell.row.min(last.row),
            cell.col.min(last.col),
        ))
    }

    fn clamp_range(&self, range: CellRange) -> Option<CellRange> {
        Some(CellRange {
            anchor: self.clamp(range.anchor)?,
            end: self.clamp(range.end)?,
        })
    }

    fn bounds_for(&self, range: Option<CellRange>) -> Option<CellBounds> {
        range
            .or_else(|| {
                self.active().map(|cell| CellRange {
                    anchor: cell,
                    end: cell,
                })
            })
            .map(CellRange::bounds)
    }

    /// Returns the explicit range bounds or the active cell alone.
    #[must_use]
    pub fn bounds(&self) -> Option<CellBounds> {
        self.bounds_for(self.range())
    }

    /// Whether the location lies in the effective selection.
    #[must_use]
    pub fn contains(&self, cell: GridCell) -> bool {
        self.bounds().is_some_and(|bounds| bounds.contains(cell))
    }

    /// Returns the explicit selection attributes for a cell.
    #[doc(alias = "cellAttrs")]
    pub fn cell_attrs(&self, cell: GridCell) -> CellRangeAttrs {
        let Some(bounds) = self
            .range()
            .map(CellRange::bounds)
            .filter(|bounds| bounds.contains(cell))
        else {
            return CellRangeAttrs::default();
        };
        let edges = [
            (cell.row == bounds.top, CellRangeEdge::Top),
            (cell.col == bounds.right, CellRangeEdge::Right),
            (cell.row == bounds.bottom, CellRangeEdge::Bottom),
            (cell.col == bounds.left, CellRangeEdge::Left),
        ]
        .into_iter()
        .filter_map(|(on_edge, edge)| on_edge.then_some(edge))
        .collect();
        CellRangeAttrs {
            selected: true,
            edges,
        }
    }

    /// Selects a clipped range, returning whether it changed.
    pub fn select(
        &mut self,
        range: Option<CellRange>,
        details: impl Into<ChangeOptions<CellRangeReason>>,
    ) -> bool {
        let next = range.and_then(|range| self.clamp_range(range));
        if self.range() == next {
            return false;
        }
        if let Some(callback) = &mut self.on_change {
            let ChangeOptions { reason, event } = details.into();
            let source = event
                .as_ref()
                .map_or(ChangeSource::Programmatic, InputEvent::source);
            let accepted = callback(
                next,
                EventDetails {
                    reason: reason.unwrap_or(CellRangeReason::Imperative),
                    event,
                    source,
                },
            );
            if !accepted || self.key.is_some() {
                return accepted;
            }
        }
        self.write_range(next);
        true
    }

    /// Selects all cells while retaining the active cell.
    #[doc(alias = "selectAll")]
    pub fn select_all(&mut self, details: impl Into<ChangeOptions<CellRangeReason>>) -> bool {
        self.select(
            self.last().map(|end| CellRange {
                anchor: GridCell::default(),
                end,
            }),
            details,
        )
    }

    /// Selects whole rows in the supplied order.
    #[doc(alias = "selectRows")]
    pub fn select_rows(
        &mut self,
        from: usize,
        to: usize,
        details: impl Into<ChangeOptions<CellRangeReason>>,
    ) -> bool {
        self.select(
            self.last().map(|edge| CellRange {
                anchor: GridCell::new(from, 0),
                end: GridCell::new(to, edge.col),
            }),
            details,
        )
    }

    /// Selects whole columns in the supplied order.
    #[doc(alias = "selectColumns")]
    pub fn select_columns(
        &mut self,
        from: usize,
        to: usize,
        details: impl Into<ChangeOptions<CellRangeReason>>,
    ) -> bool {
        self.select(
            self.last().map(|edge| CellRange {
                anchor: GridCell::new(0, from),
                end: GridCell::new(edge.row, to),
            }),
            details,
        )
    }

    /// Handles shortcuts for a standalone, slice-backed range.
    /// For a range joined to a focus grid, use [`Self::keydown_in_window`].
    pub fn keydown(&mut self, event: &KeyDownEvent, items: &[Item]) -> CellRangeKeyResult {
        self.handle_keydown(event, items, None)
    }

    /// Handles range shortcuts in a window and delegates plain navigation to the bound grid.
    pub fn keydown_in_window(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> CellRangeKeyResult {
        if window.default_prevented() {
            return CellRangeKeyResult::default();
        }
        self.handle_keydown(event, &[], Some((window, cx)))
    }

    fn handle_keydown(
        &mut self,
        event: &KeyDownEvent,
        items: &[Item],
        mut context: Option<(&mut Window, &mut App)>,
    ) -> CellRangeKeyResult {
        let key = &event.keystroke;
        let details = || ChangeOptions {
            reason: Some(CellRangeReason::ListNavigation),
            event: Some(InputEvent::Key(event.clone())),
        };
        let Some(last) = self.last().filter(|_| !key.modifiers.alt) else {
            return CellRangeKeyResult::default();
        };
        let active = self.active().unwrap_or_default();
        let range = self.range().unwrap_or(CellRange {
            anchor: active,
            end: active,
        });
        let bounds = range.bounds();
        let shift = key.modifiers.shift;
        let control = key.modifiers.control || key.modifiers.platform;
        let navigation = navigation_key(&key.key);
        let mut result = CellRangeKeyResult {
            handled: true,
            ..Default::default()
        };
        let next = match (key.key.as_str(), shift, control) {
            ("a" | "A", false, true) => Some(CellRange {
                anchor: GridCell::default(),
                end: last,
            }),
            ("space" | " ", true, false) => Some(CellRange {
                anchor: GridCell::new(bounds.top, 0),
                end: GridCell::new(bounds.bottom, last.col),
            }),
            ("space" | " ", false, true) => Some(CellRange {
                anchor: GridCell::new(0, bounds.left),
                end: GridCell::new(last.row, bounds.right),
            }),
            ("escape", _, _) if self.range().is_some() => None,
            _ => {
                if let Some(end) = navigation
                    .filter(|_| shift)
                    .and_then(|nav| self.extend(nav, range.end, last, control))
                {
                    result.reveal = Some(end);
                    if let Some(reveal) = &self.reveal {
                        reveal(end);
                    }
                    (end != range.anchor).then_some(CellRange {
                        anchor: range.anchor,
                        end,
                    })
                } else {
                    if let Some((window, cx)) = context {
                        let grid = self.focus.get_mut().clone();
                        if let Some(grid) = grid
                            && grid.keydown(event, self.grid.rtl, window, cx)
                        {
                            self.select(None, details());
                            result.reveal = self.active();
                            return result;
                        }
                        return CellRangeKeyResult::default();
                    }
                    let active = self.active().and_then(|cell| {
                        cell.row
                            .checked_mul(self.grid.columns)?
                            .checked_add(cell.col)
                    });
                    let Some(index) =
                        navigation.and_then(|nav| self.grid.navigate(items, active, nav, control))
                    else {
                        return CellRangeKeyResult::default();
                    };
                    self.set_active(Some(GridCell::new(
                        index / self.grid.columns,
                        index % self.grid.columns,
                    )));
                    self.select(None, details());
                    result.reveal = self.active();
                    return result;
                }
            }
        };
        if let Some((window, _)) = context.as_mut() {
            window.prevent_default();
        }
        if self.select(next, details()) {
            result.announcement = self.bounds_for(next).map(&self.message);
        }
        result
    }

    fn extend(
        &self,
        key: NavigationKey,
        end: GridCell,
        last: GridCell,
        control: bool,
    ) -> Option<GridCell> {
        use NavigationKey::*;
        let choose = |step, edge| if control { edge } else { step };
        let result = match key {
            Up => GridCell::new(choose(end.row.saturating_sub(1), 0), end.col),
            Down => GridCell::new(choose(end.row.saturating_add(1), last.row), end.col),
            Left | Right if (key == Right) ^ self.grid.rtl => {
                GridCell::new(end.row, choose(end.col.saturating_add(1), last.col))
            }
            Left | Right => GridCell::new(end.row, choose(end.col.saturating_sub(1), 0)),
            Home => GridCell::new(choose(end.row, 0), 0),
            End => GridCell::new(choose(end.row, last.row), last.col),
            PageUp | PageDown => return None,
        };
        self.clamp(result)
    }

    /// Handles a primary press on a standalone range.
    /// For a range joined to a focus grid, use [`Self::pointerdown_in_window`].
    pub fn pointerdown(&mut self, event: &MouseDownEvent, cell: GridCell) {
        self.handle_pointerdown(event, cell, None);
    }

    /// Handles a primary press and focuses the pressed cell through the bound grid.
    pub fn pointerdown_in_window(
        &mut self,
        event: &MouseDownEvent,
        cell: GridCell,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.handle_pointerdown(event, cell, Some((window, cx)));
    }

    fn handle_pointerdown(
        &mut self,
        event: &MouseDownEvent,
        cell: GridCell,
        mut context: Option<(&mut Window, &mut App)>,
    ) {
        if !crate::drag_and_drop::is_drag_press(event) {
            return;
        }
        self.drag = None;
        let details = ChangeOptions {
            reason: Some(CellRangeReason::ItemPress),
            event: Some(InputEvent::MouseDown(event.clone())),
        };
        let grid = self.focus.get_mut().clone();
        if let (Some(grid), Some((window, cx))) = (&grid, context.as_mut()) {
            grid.pointer_down(window, cx);
        }
        let Some(cell) = self.clamp(cell) else { return };
        if let Some(active) = self.active().filter(|_| event.modifiers.shift) {
            if let Some((window, _)) = context.as_mut() {
                window.prevent_default();
            }
            let anchor = self.range().map_or(active, |range| range.anchor);
            self.select(Some(CellRange { anchor, end: cell }), details);
            return;
        }
        if let (Some(grid), Some((window, cx))) = (grid, context) {
            grid.focus(
                cell,
                GridFocusMove {
                    reason: GridFocusReason::ItemPress,
                    event: Some(InputEvent::MouseDown(event.clone())),
                    ..Default::default()
                },
                window,
                cx,
            );
        } else {
            self.set_active(Some(cell));
        }
        self.select(None, details);
        self.drag = Some((cell, event.clone()));
    }

    /// Extends the live drag to a hit-tested cell.
    pub fn pointer_move(&mut self, end: GridCell) -> bool {
        let Some((anchor, event)) = self.drag.clone() else {
            return false;
        };
        let Some(end) = self.clamp(end) else {
            return false;
        };
        self.select(
            (anchor != end).then_some(CellRange { anchor, end }),
            ChangeOptions {
                reason: Some(CellRangeReason::Drag),
                event: Some(InputEvent::MouseDown(event)),
            },
        )
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid", sdk_focus = "selection")))]
    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Ends the live drag.
    pub fn pointer_up(&mut self) {
        self.drag = None;
    }

    /// Encodes the effective selection using the supplied cell reader.
    pub fn text(&self, mut read: impl FnMut(GridCell) -> String) -> String {
        let Some(bounds) = self.bounds() else {
            return String::new();
        };
        let rows = (bounds.top..=bounds.bottom)
            .map(|row| {
                (bounds.left..=bounds.right)
                    .map(|col| read(GridCell::new(row, col)))
                    .collect()
            })
            .collect::<Vec<_>>();
        cells_to_text(&rows)
    }

    /// Writes the effective selection to the system clipboard.
    pub fn copy(&self, read: impl FnMut(GridCell) -> String, cx: &App) -> bool {
        if self.bounds().is_none() {
            return false;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.text(read)));
        true
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "selection")))]
mod tests {
    use super::*;
    use crate::grid::CellRangeGrid;
    use gpui::Keystroke;

    fn cell(row: usize, col: usize) -> GridCell {
        GridCell::new(row, col)
    }

    fn key(input: &'static str) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: Keystroke::parse(input).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }
    }

    fn range(anchor: GridCell, end: GridCell) -> CellRange {
        CellRange { anchor, end }
    }

    fn setup() -> (CellRangeSelection, Vec<Item>) {
        let mut selection = create_cell_range(CellRangeOptions::new(GridNavigation::new(4), 5));
        selection.set_active(Some(cell(1, 1)));
        (
            selection,
            (0..20).map(|index| Item::new(index.to_string())).collect(),
        )
    }

    #[test]
    fn range_follows_the_typed_field_and_can_route_changes_through_set() {
        use std::cell::Cell;

        let field = Rc::new(Cell::new(None));
        let get = field.clone();
        let set = field.clone();
        let mut options = CellRangeOptions::new(GridNavigation::new(4), 5);
        options.key = Some(CellRangeKey {
            get: Rc::new(move || get.get()),
            set: Rc::new(move |value| set.set(value)),
        });
        let mut selection = create_cell_range(CellRangeOptions {
            key: options.key.clone(),
            ..CellRangeOptions::new(GridNavigation::new(4), 5)
        });
        let first = range(cell(0, 0), cell(2, 2));
        field.set(Some(first));
        assert_eq!(selection.range(), Some(first));
        assert!(selection.contains(cell(2, 1)));
        let second = range(cell(1, 1), cell(3, 3));
        assert!(selection.select(Some(second), CellRangeReason::Imperative));
        assert_eq!(field.get(), Some(second));

        options.set = Some(Box::new(|_, _| true));
        let mut selection = create_cell_range(options);
        assert!(selection.select(None, CellRangeReason::Imperative));
        assert_eq!(selection.range(), Some(second));
    }

    #[test]
    fn resize_proposes_clipping_without_overwriting_a_rejected_bound_range() {
        use std::cell::Cell;

        let original = range(cell(0, 0), cell(3, 3));
        let proposals = Rc::new(Cell::new(0));
        let calls = proposals.clone();
        let mut options = CellRangeOptions::new(GridNavigation::new(4), 5);
        options.key = Some(CellRangeKey {
            get: Rc::new(move || Some(original)),
            set: Rc::new(|_| panic!("resize bypassed the owner")),
        });
        options.set = Some(Box::new(move |next, _| {
            calls.set(calls.get() + 1);
            assert_eq!(next, Some(range(cell(0, 0), cell(1, 1))));
            false
        }));
        let mut selection = create_cell_range(options);
        selection.resize(5, 4);
        assert_eq!(proposals.get(), 0);
        selection.resize(2, 2);
        assert_eq!(proposals.get(), 1);
        assert_eq!(selection.range(), Some(original));
        selection.resize(2, 2);
        assert_eq!(proposals.get(), 1);
    }

    #[gpui::test]
    fn bound_range_reveals_extends_and_moves_focus_through_the_grid(cx: &mut gpui::TestAppContext) {
        use crate::focus::{GridFocusKey, GridFocusOptions, create_grid_focus};
        use gpui::{
            Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, div, px,
        };
        use std::cell::Cell;

        struct Sheet {
            grid: GridFocus,
            selection: CellRangeSelection,
            handles: [FocusHandle; 2],
            bindings: [Option<Subscription>; 2],
            show_destination: bool,
        }

        impl Render for Sheet {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let mut root = div().on_key_down(cx.listener(|this, event, window, cx| {
                    this.selection.keydown_in_window(event, window, cx);
                }));
                for (index, col) in [(0, 0), (1, 2)] {
                    if index == 1 && !self.show_destination {
                        continue;
                    }
                    let cell = cell(0, col);
                    self.bindings[index].get_or_insert_with(|| {
                        self.selection
                            .bind(&self.grid, self.handles[index].clone(), cell, window)
                    });
                    root = root.child(
                        div()
                            .w(px(40.))
                            .h(px(40.))
                            .track_focus(&self.handles[index])
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, event, window, cx| {
                                    this.selection
                                        .pointerdown_in_window(event, cell, window, cx);
                                }),
                            ),
                    );
                }
                root
            }
        }

        let active = Rc::new(Cell::new(Some(cell(0, 0))));
        let columns = Rc::new(Cell::new(3));
        let trace = Rc::new(RefCell::new(Vec::new()));
        let get = active.clone();
        let set = active.clone();
        let grid_reveal = trace.clone();
        let grid_move = trace.clone();
        let grid = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || get.get()),
                set: Rc::new(move |cell| set.set(cell)),
            },
            rows: Rc::new(|| 1),
            cols: Rc::new({
                let columns = columns.clone();
                move || columns.get()
            }),
            disabled: Some(Rc::new(|cell| cell.col == 1)),
            page_size: None,
            reveal: Some(Rc::new(move |cell| {
                assert_eq!(active.get(), Some(cell));
                grid_reveal.borrow_mut().push(("grid reveal", Some(cell)));
            })),
            on_move: Some(Rc::new(move |target, details| {
                let reason = match details.reason {
                    GridFocusReason::ListNavigation => {
                        assert_eq!(details.from, Some(cell(0, 0)));
                        assert!(
                            matches!(details.event, Some(InputEvent::Key(event)) if event.keystroke.key == "right")
                        );
                        "move key"
                    }
                    GridFocusReason::ItemPress => {
                        assert_eq!(details.from, Some(cell(0, 2)));
                        assert!(
                            matches!(details.event, Some(InputEvent::MouseDown(event)) if event.button == gpui::MouseButton::Left)
                        );
                        "move press"
                    }
                    GridFocusReason::Imperative => unreachable!(),
                };
                grid_move.borrow_mut().push((reason, Some(target)));
            })),
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut options = CellRangeOptions::new(GridNavigation::new(3), 1);
            let range_reveal = trace.clone();
            let proposal = trace.clone();
            options.reveal = Some(Box::new(move |cell| {
                range_reveal.borrow_mut().push(("range reveal", Some(cell)));
            }));
            options.set = Some(Box::new(move |next, _| {
                proposal
                    .borrow_mut()
                    .push(("select", next.map(|range| range.end)));
                next.is_some()
            }));
            Sheet {
                grid,
                selection: create_cell_range(options),
                handles: std::array::from_fn(|_| cx.focus_handle()),
                bindings: [None, None],
                show_destination: false,
            }
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.read(cx).handles[0].clone().focus(window, cx);
        });
        columns.set(4);
        cx.simulate_keystrokes("ctrl-shift-end right");
        let selected = Some(range(cell(0, 0), cell(0, 3)));
        cx.update(|window, cx| {
            view.update(cx, |sheet, cx| {
                assert_eq!(sheet.selection.range(), selected);
                assert_eq!(sheet.selection.active(), Some(cell(0, 2)));
                assert!(sheet.handles[0].is_focused(window));
                sheet.show_destination = true;
                cx.notify();
            });
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(view.read(cx).handles[1].is_focused(window));
        });
        cx.simulate_click(gpui::point(px(10.), px(10.)), Default::default());
        cx.update(|window, cx| {
            let sheet = view.read(cx);
            assert_eq!(sheet.selection.range(), selected);
            assert_eq!(sheet.selection.active(), Some(cell(0, 0)));
            assert!(sheet.handles[0].is_focused(window));
        });
        assert_eq!(
            trace.borrow().as_slice(),
            [
                ("range reveal", Some(cell(0, 3))),
                ("select", Some(cell(0, 3))),
                ("grid reveal", Some(cell(0, 2))),
                ("move key", Some(cell(0, 2))),
                ("select", None),
                ("grid reveal", Some(cell(0, 0))),
                ("move press", Some(cell(0, 0))),
                ("select", None),
            ],
        );
    }

    #[test]
    fn accepted_controlled_range_announces_the_proposed_bounds_before_delivery() {
        let field = Rc::new(std::cell::Cell::new(None));
        let get = field.clone();
        let set = field.clone();
        let mut options = CellRangeOptions::new(GridNavigation::new(4), 5);
        options.key = Some(CellRangeKey {
            get: Rc::new(move || get.get()),
            set: Rc::new(move |value| set.set(value)),
        });
        options.set = Some(Box::new(|_, _| true));
        let mut selection = create_cell_range(options);
        selection.set_active(Some(cell(1, 1)));
        let result = selection.keydown(&key("shift-right"), &[]);
        assert_eq!(selection.range(), None);
        assert_eq!(
            result.announcement.as_deref(),
            Some("1 row by 2 columns selected")
        );
    }

    #[test]
    fn keyboard_extension_keeps_the_active_cell_and_can_flip_or_jump() {
        let (mut selection, items) = setup();
        for input in ["shift-right", "shift-down", "shift-left", "shift-left"] {
            assert!(selection.keydown(&key(input), &items).handled);
        }
        assert_eq!(selection.active(), Some(cell(1, 1)));
        assert_eq!(selection.range(), Some(range(cell(1, 1), cell(2, 0))));
        let jump = selection.keydown(&key("ctrl-shift-down"), &items);
        assert_eq!(jump.reveal, Some(cell(4, 0)));
        assert_eq!(
            jump.announcement.as_deref(),
            Some("4 rows by 2 columns selected")
        );
    }

    #[test]
    fn plain_arrow_and_escape_clear_the_range() {
        let (mut selection, items) = setup();
        selection.keydown(&key("shift-right"), &items);
        selection.keydown(&key("down"), &items);
        assert_eq!(selection.active(), Some(cell(2, 1)));
        assert_eq!(selection.range(), None);
        selection.keydown(&key("shift-right"), &items);
        assert!(selection.keydown(&key("escape"), &items).handled);
        assert_eq!(
            selection.bounds(),
            Some(range(cell(2, 1), cell(2, 1)).bounds())
        );
        assert!(!selection.keydown(&key("escape"), &items).handled);
    }

    #[test]
    fn row_column_all_and_veto_keep_the_active_cell() {
        let (mut selection, items) = setup();
        selection.keydown(&key("shift-down"), &items);
        for (input, wanted) in [
            ("shift-space", range(cell(1, 0), cell(2, 3))),
            ("escape", range(cell(1, 1), cell(1, 1))),
            ("ctrl-space", range(cell(0, 1), cell(4, 1))),
            ("cmd-a", range(cell(0, 0), cell(4, 3))),
        ] {
            assert!(selection.keydown(&key(input), &items).handled);
            assert_eq!(selection.bounds(), Some(wanted.bounds()));
        }
        let mut options = CellRangeOptions::new(GridNavigation::new(4), 5);
        options.set = Some(Box::new(|_, details| {
            details.reason != CellRangeReason::ListNavigation
        }));
        let mut selection = create_cell_range(options);
        selection.set_active(Some(cell(1, 1)));
        assert!(selection.select_all(CellRangeReason::Imperative));
        assert!(
            selection
                .keydown(&key("escape"), &items)
                .announcement
                .is_none()
        );
        assert_eq!(selection.range(), Some(range(cell(0, 0), cell(4, 3))));
        assert_eq!(selection.active(), Some(cell(1, 1)));
    }

    #[test]
    fn drag_shift_press_and_cell_attributes_match_the_rectangle() {
        let (mut selection, _) = setup();
        assert!(selection.contains(cell(1, 1)));
        assert!(!selection.cell_attrs(cell(1, 1)).selected);
        selection.pointerdown(
            &MouseDownEvent {
                button: gpui::MouseButton::Left,
                ..Default::default()
            },
            cell(0, 0),
        );
        selection.pointer_move(cell(2, 2));
        selection.pointer_up();
        assert!(!selection.pointer_move(cell(3, 3)));
        selection.pointerdown(
            &MouseDownEvent {
                button: gpui::MouseButton::Left,
                modifiers: gpui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            cell(4, 1),
        );
        assert_eq!(selection.range(), Some(range(cell(0, 0), cell(4, 1))));
        assert_eq!(selection.active(), Some(cell(0, 0)));
        assert_eq!(
            selection.cell_attrs(cell(0, 0)).edges,
            [CellRangeEdge::Top, CellRangeEdge::Left]
        );
        assert_eq!(
            selection.cell_attrs(cell(2, 1)).edges,
            [CellRangeEdge::Right]
        );
    }

    #[test]
    fn range_attributes_mark_both_edges_and_clip_overflow() {
        let (mut selection, _) = setup();
        let anchor = cell(1, 1);
        assert!(!selection.cell_attrs(anchor).selected);
        selection.select(Some(range(anchor, cell(3, 2))), CellRangeReason::Imperative);
        let corner = selection.cell_attrs(anchor);
        assert!(corner.selected);
        assert_eq!(corner.edges, [CellRangeEdge::Top, CellRangeEdge::Left]);
        assert_eq!(
            selection.cell_attrs(cell(2, 2)).edges,
            [CellRangeEdge::Right]
        );
        assert_eq!(
            selection.cell_attrs(cell(2, 1)).edges,
            [CellRangeEdge::Left]
        );
        assert!(!selection.cell_attrs(cell(0, 1)).selected);
        selection.select(
            Some(range(cell(0, 1), cell(9, 9))),
            CellRangeReason::Imperative,
        );
        assert_eq!(
            selection.bounds(),
            Some(range(cell(0, 1), cell(4, 3)).bounds())
        );
    }

    #[test]
    fn moved_cells_include_the_old_and_new_edge_but_leave_the_middle_alone() {
        let mut cells = std::collections::HashSet::new();
        cell_range_moved(
            Some(range(cell(0, 0), cell(3, 2))),
            Some(range(cell(0, 0), cell(4, 2))),
            |cell| {
                cells.extend(BY_CELL_RANGE.values(cell));
            },
        );
        assert_eq!(cells.len(), 6);
        assert!(cells.contains("3:1"));
        assert!(cells.contains("4:1"));
        assert!(!cells.contains("2:1"));
    }

    #[test]
    fn clipboard_round_trips_tabs_quotes_and_multiline_unicode() {
        let cells = vec![vec!["00", "01"], vec!["10", "a \"β\"\tc\n次"]];
        let (mut selection, _) = setup();
        selection.select(
            Some(range(cell(0, 0), cell(1, 1))),
            CellRangeReason::Imperative,
        );
        let text = selection.text(|cell| cells[cell.row][cell.col].to_owned());
        assert_eq!(text, "00\t01\n10\t\"a \"\"β\"\"\tc\n次\"");
        assert_eq!(text_to_cells(&text), cells);
        assert_eq!(
            text_to_cells("1\t2\r\n3\t4\r\n"),
            [vec!["1", "2"], vec!["3", "4"]]
        );
    }

    #[test]
    fn spatial_prefers_the_cone_keeps_ties_stable_and_ignores_shortcuts() {
        let rect = |x, y| SpatialRect {
            left: x,
            right: x,
            top: y,
            bottom: y,
        };
        let items = [
            ("start", Some(rect(0., 0.))),
            ("side", Some(rect(1., 3.))),
            ("right", Some(rect(10., 0.))),
            ("tie", Some(rect(10., 0.))),
        ];
        assert_eq!(
            nearest_in_direction(
                rect(0., 0.),
                items
                    .into_iter()
                    .filter_map(|(key, rect)| Some((key, rect?))),
                [1., 0.]
            ),
            Some("right")
        );
        assert_eq!(
            spatial_key(&key("ctrl-right").keystroke, &"start", &items),
            None
        );
        assert_eq!(
            spatial_key(&key("end").keystroke, &"start", &items),
            Some(&"tie")
        );
        assert_eq!(spatial_key(&key("up").keystroke, &"start", &items), None);
    }

    #[gpui::test]
    fn native_grid_keeps_focus_while_shift_extends(cx: &mut gpui::TestAppContext) {
        use gpui::VisualContext;
        let (view, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(
                GridNavigation::new(3),
                (0..9).map(|index| Item::new(index.to_string())).collect(),
                cx,
            )
        });
        cx.focus(&view);
        cx.simulate_keystrokes("shift-right shift-down");
        view.read_with(cx, |grid, _| {
            assert_eq!(grid.selection().active(), Some(cell(0, 0)));
            assert_eq!(
                grid.selection().range(),
                Some(range(cell(0, 0), cell(1, 1)))
            );
        });
        cx.simulate_keystrokes("right");
        view.read_with(cx, |grid, _| {
            assert_eq!(grid.selection().active(), Some(cell(0, 1)));
            assert_eq!(grid.selection().range(), None);
        });
    }
}
