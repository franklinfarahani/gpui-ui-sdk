//! Keyboard navigation and selection over ordered, zero-based item slices.

/// An item in a list or row-major grid.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Item {
    /// The text used by typeahead.
    pub label: String,
    /// Whether the item is unavailable for selection or grid focus.
    pub disabled: bool,
}

impl AsRef<str> for Item {
    fn as_ref(&self) -> &str {
        &self.label
    }
}

/// A key with a navigation meaning.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NavigationKey {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
    /// Home key.
    Home,
    /// End key.
    End,
    /// Page Up key.
    PageUp,
    /// Page Down key.
    PageDown,
}

/// The arrow keys handled by a roving group.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Orientation {
    /// Up and Down.
    #[default]
    Vertical,
    /// Left and Right.
    Horizontal,
    /// Both axes.
    Both,
}

/// Settings for moving a roving tab stop.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct RovingNavigation {
    /// Which arrow keys move focus.
    pub(crate) orientation: Orientation,
    /// Whether movement wraps at the ends.
    pub(crate) wrap: bool,
    /// Whether horizontal movement follows right-to-left order.
    pub(crate) rtl: bool,
}

impl Item {
    /// Creates an enabled option.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
        }
    }
}

impl RovingNavigation {
    /// Returns the remembered stop, the enabled preferred item, the first enabled
    /// item, or the first item, in that order.
    #[must_use]
    pub(crate) fn tab_stop(
        items: &[Item],
        remembered: Option<usize>,
        preferred: Option<usize>,
    ) -> Option<usize> {
        Self::tab_stop_where(items, remembered, preferred, |_| true)
    }

    /// Chooses a tab stop from the items that can receive focus.
    fn tab_stop_where(
        items: &[Item],
        remembered: Option<usize>,
        preferred: Option<usize>,
        can_focus: impl Fn(&Item) -> bool,
    ) -> Option<usize> {
        let focusable = |&index: &usize| items.get(index).is_some_and(&can_focus);
        remembered
            .filter(focusable)
            .or_else(|| preferred.filter(|index| focusable(index) && !items[*index].disabled))
            .or_else(|| {
                items
                    .iter()
                    .position(|item| can_focus(item) && !item.disabled)
            })
            .or_else(|| items.iter().position(can_focus))
    }

    /// Returns the destination for a handled key. Disabled items can receive
    /// focus. A bounded move at either end returns the current index.
    #[cfg(all(
        test,
        any(not(sdk_focus), sdk_focus = "navigation", sdk_focus = "drag_and_drop")
    ))]
    #[must_use]
    pub(crate) fn navigate(
        self,
        items: &[Item],
        current: usize,
        key: NavigationKey,
    ) -> Option<usize> {
        self.destination(items.len(), current, key)
    }

    pub(crate) fn destination(
        self,
        len: usize,
        current: usize,
        key: NavigationKey,
    ) -> Option<usize> {
        use NavigationKey::*;

        let last = len.checked_sub(1)?;
        if current > last {
            return None;
        }
        let forward = match key {
            Home => return Some(0),
            End => return Some(last),
            Down | Up if self.orientation != Orientation::Horizontal => key == Down,
            Left | Right if self.orientation != Orientation::Vertical => (key == Right) ^ self.rtl,
            _ => return None,
        };
        Some(match (forward, self.wrap) {
            (true, true) if current == last => 0,
            (false, true) if current == 0 => last,
            (true, _) => (current + 1).min(last),
            (false, _) => current.saturating_sub(1),
        })
    }
}

/// Focus navigation for a row-major grid with an optional partial final row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GridNavigation {
    /// Number of columns. Zero columns make the grid empty.
    pub columns: usize,
    /// Number of rows moved by Page Up and Page Down.
    pub page_size: usize,
    /// Whether Left and Right are reversed.
    pub rtl: bool,
}

impl GridNavigation {
    /// Creates a left-to-right grid with a page size of ten rows.
    #[must_use]
    pub const fn new(columns: usize) -> Self {
        Self {
            columns,
            page_size: 10,
            rtl: false,
        }
    }

    /// Returns the current stop if enabled, or the first enabled cell.
    #[must_use]
    pub(crate) fn tab_stop(self, items: &[Item], current: Option<usize>) -> Option<usize> {
        if self.columns == 0 {
            return None;
        }
        current
            .filter(|&index| enabled(items, index))
            .or_else(|| items.iter().position(|item| !item.disabled))
    }

    /// Returns an enabled destination. Arrows stay on their axis and keep the
    /// current cell at a boundary. Home and End
    /// use the row ends, and Ctrl or Command with Home and End uses the grid
    /// ends. Pass either shortcut modifier as `control`. Page keys skip disabled
    /// cells in the direction of movement after reaching the target row.
    #[must_use]
    pub(crate) fn navigate(
        self,
        items: &[Item],
        current: Option<usize>,
        key: NavigationKey,
        control: bool,
    ) -> Option<usize> {
        let current = current
            .filter(|&index| index < items.len())
            .or_else(|| self.tab_stop(items, None))?;
        let cols = self.columns;
        if cols == 0 {
            return None;
        }
        let from = crate::focus::GridCell::new(current / cols, current % cols);
        self.destination(items.len().div_ceil(cols), from, key, control, |cell| {
            cell.row
                .checked_mul(cols)
                .and_then(|row| row.checked_add(cell.col))
                .is_some_and(|index| enabled(items, index))
        })
        .map(|cell| cell.row * cols + cell.col)
    }
}

fn enabled(items: &[Item], index: usize) -> bool {
    items.get(index).is_some_and(|item| !item.disabled)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "navigation")))]
mod tests {
    use super::*;
    use NavigationKey::*;

    fn items(labels: &[&str], disabled: &[usize]) -> Vec<Item> {
        labels
            .iter()
            .enumerate()
            .map(|(index, label)| Item {
                label: (*label).to_owned(),
                disabled: disabled.contains(&index),
            })
            .collect()
    }

    #[test]
    fn roving_prefers_enabled_but_can_focus_disabled() {
        let list = items(&["One", "Two", "Three"], &[0, 2]);
        let focus = RovingNavigation::default();
        assert_eq!(RovingNavigation::tab_stop(&list, None, Some(2)), Some(1));
        assert_eq!(RovingNavigation::tab_stop(&list, Some(2), None), Some(2));
        assert_eq!(RovingNavigation::tab_stop(&list[..1], None, None), Some(0));
        let enabled_only = |item: &Item| !item.disabled;
        assert_eq!(
            RovingNavigation::tab_stop_where(&list, Some(2), None, enabled_only),
            Some(1)
        );
        assert_eq!(
            RovingNavigation::tab_stop_where(&list[..1], None, None, enabled_only),
            None
        );
        assert_eq!(RovingNavigation::tab_stop(&list, None, Some(1)), Some(1));
        assert_eq!(RovingNavigation::tab_stop(&list, Some(99), None), Some(1));
        assert_eq!(focus.navigate(&list, 1, Down), Some(2));
        assert_eq!(focus.navigate(&list, 2, Down), Some(2));
        assert_eq!(focus.navigate(&list, 1, Home), Some(0));
        assert_eq!(focus.navigate(&list, 0, End), Some(2));
        assert_eq!(focus.navigate(&list, 0, Left), None);
        assert_eq!(focus.navigate(&[], 0, Home), None);
    }

    #[test]
    fn roving_wraps_in_both_directions_and_mirrors_horizontal_keys() {
        let list = items(&["One", "Two", "Three"], &[]);
        let focus = RovingNavigation {
            orientation: Orientation::Both,
            wrap: true,
            rtl: true,
        };
        assert_eq!(focus.navigate(&list, 2, Left), Some(0));
        assert_eq!(focus.navigate(&list, 0, Right), Some(2));
        assert_eq!(focus.navigate(&list, 2, Down), Some(0));
    }

    #[test]
    fn grid_skips_disabled_cells_on_axis_and_handles_row_and_grid_bounds() {
        let list = items(&["0", "1", "2", "3", "4", "5", "6"], &[1, 3]);
        let grid = GridNavigation::new(3);
        assert_eq!(grid.tab_stop(&list, Some(1)), Some(0));
        assert_eq!(grid.navigate(&list, Some(0), Right, false), Some(2));
        assert_eq!(grid.navigate(&list, Some(0), Down, false), Some(6));
        assert_eq!(grid.navigate(&list, Some(2), Right, false), Some(2));
        assert_eq!(grid.navigate(&list, Some(5), Home, false), Some(4));
        assert_eq!(grid.navigate(&list, Some(4), End, false), Some(5));
        assert_eq!(grid.navigate(&list, Some(5), Home, true), Some(0));
        assert_eq!(grid.navigate(&list, Some(4), End, true), Some(6));
        assert_eq!(grid.navigate(&list, Some(4), Down, false), Some(4));
        assert_eq!(
            GridNavigation::new(0).navigate(&list, None, Home, false),
            None
        );
    }

    #[test]
    fn grid_control_ends_skip_empty_edges() {
        let list = items(&["0", "1", "2", "3", "4", "5", "6"], &[0, 1]);
        let grid = GridNavigation::new(3);
        assert_eq!(grid.navigate(&list, Some(4), Home, true), Some(2));
        assert_eq!(grid.navigate(&list, Some(4), End, true), Some(6));

        let full = items(&["0", "1", "2", "3", "4", "5"], &[]);
        assert_eq!(grid.navigate(&full, Some(4), Home, true), Some(0));
        assert_eq!(grid.navigate(&full, Some(1), End, true), Some(5));
    }

    #[test]
    fn grid_page_keys_seek_from_target_row_and_horizontal_keys_mirror() {
        let list = items(&["0", "1", "2", "3", "4", "5", "6", "7"], &[2]);
        let grid = GridNavigation {
            columns: 2,
            page_size: 1,
            rtl: true,
        };
        assert_eq!(grid.navigate(&list, Some(0), PageDown, false), Some(4));
        assert_eq!(grid.navigate(&list, Some(4), PageUp, false), Some(0));
        assert_eq!(grid.navigate(&list, Some(4), Left, false), Some(5));
        assert_eq!(grid.navigate(&list, Some(4), Left, true), None);
    }
}
