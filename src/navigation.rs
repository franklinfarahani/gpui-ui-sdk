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
pub enum NavigationKey {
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
pub struct RovingNavigation {
    /// Which arrow keys move focus.
    pub orientation: Orientation,
    /// Whether movement wraps at the ends.
    pub wrap: bool,
    /// Whether horizontal movement follows right-to-left order.
    pub rtl: bool,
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
    pub fn tab_stop(
        items: &[Item],
        remembered: Option<usize>,
        preferred: Option<usize>,
    ) -> Option<usize> {
        Self::tab_stop_where(items, remembered, preferred, |_| true)
    }

    /// Chooses a tab stop from the items that can receive focus.
    pub fn tab_stop_where(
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

    /// Moves among items that can take focus. Disabled items may still be
    /// focusable when the caller's eligibility rule allows them.
    pub fn navigate_focusable(
        self,
        items: &[Item],
        current: usize,
        key: NavigationKey,
        can_focus: impl Fn(&Item) -> bool,
    ) -> Option<usize> {
        match key {
            NavigationKey::Home => return items.iter().position(can_focus),
            NavigationKey::End => return items.iter().rposition(can_focus),
            _ => {}
        }
        let mut from = current;
        for _ in items {
            let next = self.navigate(items, from, key)?;
            if next == from || next == current {
                break;
            }
            if can_focus(&items[next]) {
                return Some(next);
            }
            from = next;
        }
        items
            .get(current)
            .filter(|item| can_focus(item))
            .map(|_| current)
    }

    /// Returns the destination for a handled key. Disabled items can receive
    /// focus. A bounded move at either end returns the current index.
    #[must_use]
    pub fn navigate(self, items: &[Item], current: usize, key: NavigationKey) -> Option<usize> {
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
    pub fn tab_stop(self, items: &[Item], current: Option<usize>) -> Option<usize> {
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
    pub fn navigate(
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

/// How many items a selection can hold.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SelectionMode {
    /// At most one item.
    #[default]
    Single,
    /// Any number of items.
    Multiple,
}

/// Selection and the saved base for an in-progress Shift range.
///
/// The caller owns item ordering. Reset selection and anchor when indices
/// change identity after reordering or replacing the collection.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    mode: SelectionMode,
    selected: Vec<usize>,
    anchor: Option<(usize, Vec<usize>)>,
}

impl Selection {
    /// Starts with an empty selection in the given mode.
    #[must_use]
    pub fn new(mode: SelectionMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    /// Returns whether this selection allows multiple items.
    #[must_use]
    pub fn mode(&self) -> SelectionMode {
        self.mode
    }

    /// Returns selected indices in selection order.
    #[must_use]
    pub fn selected(&self) -> &[usize] {
        &self.selected
    }

    /// Reports whether an index is selected.
    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    /// Returns the starting index of the next Shift range.
    #[must_use]
    pub fn anchor(&self) -> Option<usize> {
        self.anchor.as_ref().map(|(index, _)| *index)
    }

    /// Saves the selection as the range base, or clears the anchor with `None`.
    pub fn set_anchor(&mut self, index: Option<usize>) {
        self.anchor = index.map(|index| (index, self.selected.clone()));
    }

    /// Clears the selection and its anchor.
    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// Selects only the given item and sets the anchor there.
    pub fn choose(&mut self, items: &[Item], index: usize) {
        if enabled(items, index) {
            self.selected.clear();
            self.selected.push(index);
            self.set_anchor(Some(index));
        }
    }

    /// Applies Ctrl-click or Ctrl-Space. In single mode, selecting a new item
    /// replaces the previous selection, and toggling the selected item clears it.
    pub fn toggle(&mut self, items: &[Item], index: usize) {
        if !enabled(items, index) {
            return;
        }
        if let Some(position) = self.selected.iter().position(|&item| item == index) {
            self.selected.remove(position);
            self.set_anchor(Some(index));
        } else if self.mode == SelectionMode::Single {
            self.choose(items, index);
        } else {
            self.selected.push(index);
            self.set_anchor(Some(index));
        }
    }

    /// Selects the enabled items between the anchor and `to`, inclusive.
    /// Without an anchor, uses `from` or `to`. Additive ranges keep the saved
    /// base and replace the previous range. In single mode this chooses `to`.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: an anchor is set just before it's read.
    pub fn extend(&mut self, items: &[Item], to: usize, from: Option<usize>, additive: bool) {
        if self.mode == SelectionMode::Single {
            self.choose(items, to);
            return;
        }
        if to >= items.len() {
            return;
        }
        if self.anchor().is_none_or(|index| index >= items.len()) {
            self.set_anchor(from.filter(|&index| index < items.len()).or(Some(to)));
        }
        let (start, base) = self.anchor.as_ref().unwrap();
        self.selected.clear();
        if additive {
            self.selected.extend_from_slice(base);
        }
        let mut members: std::collections::HashSet<_> = self.selected.iter().copied().collect();
        self.selected.extend(
            ((*start).min(to)..=(*start).max(to))
                .filter(|&index| enabled(items, index) && members.insert(index)),
        );
    }

    pub(crate) fn extend_visible(
        &mut self,
        items: &[Item],
        order: &[usize],
        to: usize,
        from: Option<usize>,
        additive: bool,
    ) {
        let position = |index: usize| order.iter().position(|&i| i == index);
        let Some(end) = position(to) else { return };
        let start = self.anchor().and_then(position).unwrap_or_else(|| {
            let start = from.and_then(position).unwrap_or(end);
            self.set_anchor(Some(order[start]));
            start
        });
        let base = &self.anchor.as_ref().unwrap().1;
        self.selected.clear();
        if additive {
            self.selected.extend_from_slice(base);
        }
        let mut included: std::collections::HashSet<_> = self.selected.iter().copied().collect();
        self.selected.extend(
            order[start.min(end)..=start.max(end)]
                .iter()
                .copied()
                .filter(|&key| enabled(items, key) && included.insert(key)),
        );
    }

    pub(crate) fn toggle_visible(&mut self, items: &[Item], order: &[usize]) {
        let selectable = order.iter().copied().filter(|&index| enabled(items, index));
        let visible: std::collections::HashSet<_> = selectable.clone().collect();
        let mut selected: std::collections::HashSet<_> = self.selected.iter().copied().collect();
        if visible.is_subset(&selected) {
            self.selected.retain(|i| !visible.contains(i));
        } else {
            self.selected
                .extend(selectable.filter(|i| selected.insert(*i)));
        }
    }

    /// Selects every enabled item in multiple mode, preserving existing selections.
    pub fn select_all(&mut self, items: &[Item]) {
        if self.mode == SelectionMode::Multiple {
            let members: std::collections::HashSet<_> = self.selected.iter().copied().collect();
            self.selected
                .extend(items.iter().enumerate().filter_map(|(index, item)| {
                    (!item.disabled && !members.contains(&index)).then_some(index)
                }));
        }
    }

    /// Applies Ctrl+A in multiple mode. If all enabled items are selected,
    /// deselects them. Any selected disabled items keep their selection.
    pub fn toggle_all(&mut self, items: &[Item]) {
        if self.mode != SelectionMode::Multiple {
            return;
        }
        let count = items.iter().filter(|item| !item.disabled).count();
        if count > 0
            && self
                .selected
                .iter()
                .filter(|&&index| enabled(items, index))
                .count()
                == count
        {
            self.selected.retain(|&index| !enabled(items, index));
        } else {
            self.select_all(items);
        }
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

    #[test]
    fn multiple_selection_ranges_replace_the_previous_range_and_keep_the_base() {
        let list = items(&["0", "1", "2", "3", "4", "5"], &[3]);
        let mut selection = Selection::new(SelectionMode::Multiple);
        selection.choose(&list, 0);
        selection.toggle(&list, 2);
        assert_eq!(selection.anchor(), Some(2));
        selection.extend(&list, 5, None, true);
        assert_eq!(selection.selected(), &[0, 2, 4, 5]);
        selection.extend(&list, 4, None, true);
        assert_eq!(selection.selected(), &[0, 2, 4]);
        selection.extend(&list, 1, None, false);
        assert_eq!(selection.selected(), &[1, 2]);
        selection.toggle(&list, 2);
        assert!(!selection.is_selected(2));
        selection.set_anchor(None);
        selection.extend(&list, 0, Some(4), false);
        assert_eq!(selection.selected(), &[0, 1, 2, 4]);
        assert_eq!(selection.anchor(), Some(4));
    }

    #[test]
    fn select_all_toggles_enabled_items_and_preserves_selected_disabled_items() {
        let mut list = items(&["0", "1", "2"], &[]);
        let mut selection = Selection::new(SelectionMode::Multiple);
        selection.choose(&list, 1);
        list[1].disabled = true;
        selection.select_all(&list);
        assert_eq!(selection.selected(), &[1, 0, 2]);
        selection.toggle_all(&list);
        assert_eq!(selection.selected(), &[1]);
        selection.toggle_all(&list);
        assert_eq!(selection.selected(), &[1, 0, 2]);
    }

    #[test]
    fn single_selection_replaces_or_clears_and_ignores_disabled_items() {
        let list = items(&["0", "1", "2"], &[1]);
        let mut selection = Selection::default();
        selection.choose(&list, 0);
        selection.toggle(&list, 1);
        assert_eq!(selection.selected(), &[0]);
        selection.extend(&list, 2, Some(0), true);
        assert_eq!(selection.selected(), &[2]);
        selection.toggle_all(&list);
        assert_eq!(selection.selected(), &[2]);
        selection.toggle(&list, 2);
        assert!(selection.selected().is_empty());
    }
}
