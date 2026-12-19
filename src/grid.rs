//! Rectangular grid selection, clipboard text, and focus helpers.

use crate::navigation::{GridFocus, Item, NavigationKey};
use gpui::{App, Bounds, ClipboardItem, FocusHandle, Keystroke, Pixels, Window};

mod native;
pub use native::*;

/// A zero-based grid location.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct GridCell {
    /// Row index.
    pub row: usize,
    /// Column index.
    pub col: usize,
}

impl GridCell {
    /// Creates a zero-based location.
    #[must_use]
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }
}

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
    pub fn bounds(self) -> CellBounds {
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
    pub fn contains(self, cell: GridCell) -> bool {
        (self.top..=self.bottom).contains(&cell.row) && (self.left..=self.right).contains(&cell.col)
    }
}

/// Returns the default English accessibility message for the rectangle.
#[must_use]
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

/// Returns the selector key for a cell.
#[must_use]
pub fn by_cell_range(cell: GridCell) -> String {
    format!("{}:{}", cell.row, cell.col)
}

/// Reports cells entering or leaving the range, plus cells on moved edges.
/// Corner cells may be reported more than once.
pub fn cell_range_moved(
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
    ListNavigation,
    /// A pointer press.
    ItemPress,
    /// A drag across cells.
    Drag,
    /// A programmatic request.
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

type RangeChange = dyn FnMut(Option<CellRange>, CellRangeReason) -> bool;

/// Rectangle selection and active cell for a row-major grid.
pub struct CellRangeSelection {
    grid: GridFocus,
    rows: usize,
    active: Option<GridCell>,
    range: Option<CellRange>,
    drag_anchor: Option<GridCell>,
    on_change: Option<Box<RangeChange>>,
    message: Box<dyn Fn(CellBounds) -> String>,
}

impl std::fmt::Debug for CellRangeSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CellRangeSelection")
            .field("grid", &self.grid)
            .field("rows", &self.rows)
            .field("active", &self.active)
            .field("range", &self.range)
            .field("drag_anchor", &self.drag_anchor)
            .finish_non_exhaustive()
    }
}

/// Creates a selection model with the supplied grid navigation and row count.
pub fn create_cell_range(grid: GridFocus, rows: usize) -> CellRangeSelection {
    CellRangeSelection {
        grid,
        rows,
        active: None,
        range: None,
        drag_anchor: None,
        on_change: None,
        message: Box::new(cell_range_message),
    }
}

impl CellRangeSelection {
    /// Sets a callback that can veto a proposed selection.
    pub fn on_change(
        &mut self,
        callback: impl FnMut(Option<CellRange>, CellRangeReason) -> bool + 'static,
    ) {
        self.on_change = Some(Box::new(callback));
    }

    /// Overrides the announcement text used after accepted keyboard changes.
    pub fn set_message(&mut self, message: impl Fn(CellBounds) -> String + 'static) {
        self.message = Box::new(message);
    }

    /// Returns the explicitly selected range.
    #[must_use]
    pub fn range(&self) -> Option<CellRange> {
        self.range
    }

    /// Returns the active cell.
    #[must_use]
    pub fn active(&self) -> Option<GridCell> {
        self.active
    }

    /// Updates the active cell without changing the range.
    pub fn set_active(&mut self, cell: Option<GridCell>) {
        self.active = cell.filter(|&cell| self.clamp(cell) == Some(cell));
    }

    /// Updates the dimensions, clipping selections and clearing a removed active cell.
    pub fn resize(&mut self, rows: usize, columns: usize) {
        self.rows = rows;
        self.grid.columns = columns;
        self.set_active(self.active);
        self.range = self.range.and_then(|range| self.clamp_range(range));
        self.drag_anchor = None;
    }

    fn last(&self) -> Option<GridCell> {
        Some(GridCell::new(
            self.rows.checked_sub(1)?,
            self.grid.columns.checked_sub(1)?,
        ))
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
                self.active.map(|cell| CellRange {
                    anchor: cell,
                    end: cell,
                })
            })
            .map(CellRange::bounds)
    }

    /// Returns the explicit range bounds or the active cell alone.
    #[must_use]
    pub fn bounds(&self) -> Option<CellBounds> {
        self.bounds_for(self.range)
    }

    /// Whether the location lies in the effective selection.
    #[must_use]
    pub fn contains(&self, cell: GridCell) -> bool {
        self.bounds().is_some_and(|bounds| bounds.contains(cell))
    }

    /// Returns the explicit selection attributes for a cell.
    pub fn cell_attrs(&self, cell: GridCell) -> CellRangeAttrs {
        let Some(bounds) = self
            .range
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
    pub fn select(&mut self, range: Option<CellRange>, reason: CellRangeReason) -> bool {
        let next = range.and_then(|range| self.clamp_range(range));
        if self.range == next
            || self
                .on_change
                .as_mut()
                .is_some_and(|callback| !callback(next, reason))
        {
            return false;
        }
        self.range = next;
        true
    }

    /// Selects all cells while retaining the active cell.
    pub fn select_all(&mut self, reason: CellRangeReason) -> bool {
        self.select(
            self.last().map(|end| CellRange {
                anchor: GridCell::default(),
                end,
            }),
            reason,
        )
    }

    /// Selects whole rows in the supplied order.
    pub fn select_rows(&mut self, from: usize, to: usize, reason: CellRangeReason) -> bool {
        self.select(
            self.last().map(|edge| CellRange {
                anchor: GridCell::new(from, 0),
                end: GridCell::new(to, edge.col),
            }),
            reason,
        )
    }

    /// Selects whole columns in the supplied order.
    pub fn select_columns(&mut self, from: usize, to: usize, reason: CellRangeReason) -> bool {
        self.select(
            self.last().map(|edge| CellRange {
                anchor: GridCell::new(0, from),
                end: GridCell::new(edge.row, to),
            }),
            reason,
        )
    }

    /// Handles range shortcuts and delegates plain navigation to the grid.
    pub fn keydown(&mut self, key: &Keystroke, items: &[Item]) -> CellRangeKeyResult {
        let Some(last) = self.last().filter(|_| !key.modifiers.alt) else {
            return CellRangeKeyResult::default();
        };
        let active = self.active.unwrap_or_default();
        let range = self.range.unwrap_or(CellRange {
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
            ("escape", _, _) if self.range.is_some() => None,
            _ => {
                if let Some(end) = navigation
                    .filter(|_| shift)
                    .and_then(|nav| self.extend(nav, range.end, last, control))
                {
                    result.reveal = Some(end);
                    (end != range.anchor).then_some(CellRange {
                        anchor: range.anchor,
                        end,
                    })
                } else {
                    let active = self.active.and_then(|cell| {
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
                    self.select(None, CellRangeReason::ListNavigation);
                    result.reveal = self.active;
                    return result;
                }
            }
        };
        if self.select(next, CellRangeReason::ListNavigation) {
            result.announcement = self.bounds().map(&self.message);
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

    /// Handles a primary press and starts a drag unless Shift stretches the range.
    pub fn pointer_down(&mut self, cell: GridCell, shift: bool) {
        self.drag_anchor = None;
        let Some(cell) = self.clamp(cell) else { return };
        if let Some(active) = self.active.filter(|_| shift) {
            let anchor = self.range.map_or(active, |range| range.anchor);
            self.select(
                Some(CellRange { anchor, end: cell }),
                CellRangeReason::ItemPress,
            );
            return;
        }
        self.active = Some(cell);
        self.select(None, CellRangeReason::ItemPress);
        self.drag_anchor = Some(cell);
    }

    /// Extends the live drag to a hit-tested cell.
    pub fn pointer_move(&mut self, end: GridCell) -> bool {
        let Some(anchor) = self.drag_anchor else {
            return false;
        };
        let Some(end) = self.clamp(end) else {
            return false;
        };
        self.select(
            (anchor != end).then_some(CellRange { anchor, end }),
            CellRangeReason::Drag,
        )
    }

    /// Ends the live drag.
    pub fn pointer_up(&mut self) {
        self.drag_anchor = None;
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

fn navigation_key(key: &str) -> Option<NavigationKey> {
    use NavigationKey::*;
    Some(match key {
        "up" => Up,
        "down" => Down,
        "left" => Left,
        "right" => Right,
        "home" => Home,
        "end" => End,
        "pageup" => PageUp,
        "pagedown" => PageDown,
        _ => return None,
    })
}

/// Physical bounds for spatial navigation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialRect {
    /// Left edge.
    pub left: f64,
    /// Top edge.
    pub top: f64,
    /// Right edge.
    pub right: f64,
    /// Bottom edge.
    pub bottom: f64,
}

impl From<Bounds<Pixels>> for SpatialRect {
    fn from(bounds: Bounds<Pixels>) -> Self {
        Self {
            left: f32::from(bounds.left()).into(),
            top: f32::from(bounds.top()).into(),
            right: f32::from(bounds.right()).into(),
            bottom: f32::from(bounds.bottom()).into(),
        }
    }
}

/// Finds the nearest candidate in the given direction vector, preferring the
/// 45-degree cone and then forward distance plus twice the sideways distance.
pub fn nearest_in_direction<K>(
    from: SpatialRect,
    candidates: impl IntoIterator<Item = (K, SpatialRect)>,
    [dx, dy]: [f64; 2],
) -> Option<K> {
    let cx = (from.left + from.right) / 2.;
    let cy = (from.top + from.bottom) / 2.;
    let mut best = None;
    for (key, rect) in candidates {
        let x = (rect.left + rect.right) / 2. - cx;
        let y = (rect.top + rect.bottom) / 2. - cy;
        let ahead = x * dx + y * dy;
        if ahead <= 0. {
            continue;
        }
        let aside = if dx != 0. { y.abs() } else { x.abs() };
        let rank = (aside > ahead, ahead + 2. * aside);
        if best.as_ref().is_none_or(|(_, score)| rank < *score) {
            best = Some((key, rank));
        }
    }
    best.map(|(key, _)| key)
}

/// Resolves a GPUI keystroke against items in document order using physical bounds.
pub fn spatial_move<'a, K: PartialEq>(
    key: &Keystroke,
    from: &K,
    items: &'a [(K, SpatialRect)],
) -> Option<&'a K> {
    let modifiers = key.modifiers;
    if modifiers.alt || modifiers.control || modifiers.platform {
        return None;
    }
    let direction = match navigation_key(&key.key)? {
        NavigationKey::Home => return items.first().map(|(key, _)| key),
        NavigationKey::End => return items.last().map(|(key, _)| key),
        NavigationKey::Left => [-1., 0.],
        NavigationKey::Right => [1., 0.],
        NavigationKey::Up => [0., -1.],
        NavigationKey::Down => [0., 1.],
        _ => return None,
    };
    let rect = items.iter().find(|(key, _)| key == from)?.1;
    nearest_in_direction(
        rect,
        items
            .iter()
            .filter(|(key, _)| key != from)
            .map(|(key, rect)| (key, *rect)),
        direction,
    )
}

/// Focuses the nearest registered handle for a spatial keystroke.
pub fn focus_spatial_move(
    key: &Keystroke,
    from: &FocusHandle,
    items: &[(FocusHandle, SpatialRect)],
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(handle) = spatial_move(key, from, items) else {
        return false;
    };
    handle.focus(window, cx);
    true
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "grid")))]
mod tests {
    use super::*;

    fn cell(row: usize, col: usize) -> GridCell {
        GridCell::new(row, col)
    }

    fn range(anchor: GridCell, end: GridCell) -> CellRange {
        CellRange { anchor, end }
    }

    fn setup() -> (CellRangeSelection, Vec<Item>) {
        let mut selection = create_cell_range(GridFocus::new(4), 5);
        selection.set_active(Some(cell(1, 1)));
        (
            selection,
            (0..20).map(|index| Item::new(index.to_string())).collect(),
        )
    }

    #[test]
    fn keyboard_extension_keeps_the_active_cell_and_can_flip_or_jump() {
        let (mut selection, items) = setup();
        for key in ["shift-right", "shift-down", "shift-left", "shift-left"] {
            assert!(
                selection
                    .keydown(&Keystroke::parse(key).unwrap(), &items)
                    .handled
            );
        }
        assert_eq!(selection.active(), Some(cell(1, 1)));
        assert_eq!(selection.range(), Some(range(cell(1, 1), cell(2, 0))));
        let jump = selection.keydown(&Keystroke::parse("ctrl-shift-down").unwrap(), &items);
        assert_eq!(jump.reveal, Some(cell(4, 0)));
        assert_eq!(
            jump.announcement.as_deref(),
            Some("4 rows by 2 columns selected")
        );
    }

    #[test]
    fn plain_arrow_and_escape_clear_the_range() {
        let (mut selection, items) = setup();
        selection.keydown(&Keystroke::parse("shift-right").unwrap(), &items);
        selection.keydown(&Keystroke::parse("down").unwrap(), &items);
        assert_eq!(selection.active(), Some(cell(2, 1)));
        assert_eq!(selection.range(), None);
        selection.keydown(&Keystroke::parse("shift-right").unwrap(), &items);
        assert!(
            selection
                .keydown(&Keystroke::parse("escape").unwrap(), &items)
                .handled
        );
        assert_eq!(
            selection.bounds(),
            Some(range(cell(2, 1), cell(2, 1)).bounds())
        );
        assert!(
            !selection
                .keydown(&Keystroke::parse("escape").unwrap(), &items)
                .handled
        );
    }

    #[test]
    fn row_column_all_and_veto_keep_the_active_cell() {
        let (mut selection, items) = setup();
        selection.keydown(&Keystroke::parse("shift-down").unwrap(), &items);
        for (key, wanted) in [
            ("shift-space", range(cell(1, 0), cell(2, 3))),
            ("escape", range(cell(1, 1), cell(1, 1))),
            ("ctrl-space", range(cell(0, 1), cell(4, 1))),
            ("cmd-a", range(cell(0, 0), cell(4, 3))),
        ] {
            assert!(
                selection
                    .keydown(&Keystroke::parse(key).unwrap(), &items)
                    .handled
            );
            assert_eq!(selection.bounds(), Some(wanted.bounds()));
        }
        selection.on_change(|_, reason| reason != CellRangeReason::ListNavigation);
        assert!(
            selection
                .keydown(&Keystroke::parse("escape").unwrap(), &items)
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
        selection.pointer_down(cell(0, 0), false);
        selection.pointer_move(cell(2, 2));
        selection.pointer_up();
        assert!(!selection.pointer_move(cell(3, 3)));
        selection.pointer_down(cell(4, 1), true);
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
                cells.insert(by_cell_range(cell));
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
            ("start", rect(0., 0.)),
            ("side", rect(1., 3.)),
            ("right", rect(10., 0.)),
            ("tie", rect(10., 0.)),
        ];
        assert_eq!(
            nearest_in_direction(items[0].1, items, [1., 0.]),
            Some("right")
        );
        assert_eq!(
            spatial_move(&Keystroke::parse("ctrl-right").unwrap(), &"start", &items),
            None
        );
        assert_eq!(
            spatial_move(&Keystroke::parse("end").unwrap(), &"start", &items),
            Some(&"tie")
        );
        assert_eq!(
            spatial_move(&Keystroke::parse("up").unwrap(), &"start", &items),
            None
        );
    }

    #[gpui::test]
    fn native_grid_keeps_focus_while_shift_extends(cx: &mut gpui::TestAppContext) {
        use gpui::VisualContext;
        let (view, cx) = cx.add_window_view(|_, cx| {
            CellRangeGrid::new(
                GridFocus::new(3),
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
