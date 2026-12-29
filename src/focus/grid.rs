use super::{GridCell, fulfill_move, navigation_key};
use crate::{
    kernel::InputEvent,
    navigation::{GridNavigation, NavigationKey},
};
use gpui::{App, FocusHandle, KeyDownEvent, Subscription, Window};
use std::{cell::RefCell, rc::Rc};

/// The cell key and affected cells used to index grid focus updates.
#[doc(alias = "byCell")]
pub const BY_CELL: ByCell = ByCell;

/// Projection used by a cell slot to select grid focus changes.
#[derive(Clone, Copy, Debug)]
pub struct ByCell;

impl ByCell {
    /// The key used to index a cell.
    #[must_use]
    pub fn values(self, cell: GridCell) -> [String; 1] {
        [format!("{}:{}", cell.row, cell.col)]
    }

    /// Notifies just the two affected cells when both stops are known.
    /// Returns true when the caller must refresh all cells.
    #[must_use]
    pub fn moved(
        self,
        previous: Option<GridCell>,
        next: Option<GridCell>,
        mut notify: impl FnMut(String),
    ) -> bool {
        let (Some(previous), Some(next)) = (previous, next) else {
            return true;
        };
        for name in self.values(previous).into_iter().chain(self.values(next)) {
            notify(name);
        }
        false
    }
}

/// Why a cell took focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridFocusReason {
    /// A call from app code.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
    /// A pointer press on the cell.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A navigation key.
    #[doc(alias = "list-navigation")]
    ListNavigation,
}

/// Details passed to the grid focus listener.
#[derive(Clone, Debug, Default)]
pub struct GridFocusMove {
    /// Active cell before the move.
    pub from: Option<GridCell>,
    /// Cause of the move.
    pub reason: GridFocusReason,
    /// Native event associated with the move.
    pub event: Option<InputEvent>,
    /// Whether Shift was held.
    pub shift: bool,
}

/// Read and write accessors for a grid's active state field.
#[derive(Clone)]
pub struct GridFocusKey {
    /// Reads the active cell.
    pub get: Rc<dyn Fn() -> Option<GridCell>>,
    /// Writes the active cell.
    pub set: Rc<dyn Fn(Option<GridCell>)>,
}

impl std::fmt::Debug for GridFocusKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GridFocusKey").finish_non_exhaustive()
    }
}

type GridMoveListener = Rc<dyn Fn(GridCell, GridFocusMove)>;

/// Settings for native grid focus.
pub struct GridFocusOptions {
    /// Read and write the active field of the component's state.
    pub key: GridFocusKey,
    /// Number of rows, including headers that take focus.
    pub rows: Rc<dyn Fn() -> usize>,
    /// Number of columns.
    pub cols: Rc<dyn Fn() -> usize>,
    /// Whether focus skips this cell.
    pub disabled: Option<Rc<dyn Fn(GridCell) -> bool>>,
    /// Number of rows in a page. Defaults to ten.
    #[doc(alias = "pageSize")]
    pub page_size: Option<Rc<dyn Fn() -> usize>>,
    /// Reveals an unmounted cell.
    pub reveal: Option<Rc<dyn Fn(GridCell)>>,
    /// Hears changes to the active cell.
    #[doc(alias = "onMove")]
    pub on_move: Option<GridMoveListener>,
}

impl std::fmt::Debug for GridFocusOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GridFocusOptions")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Default)]
struct GridBindings {
    cells: Vec<(FocusHandle, GridCell)>,
    pending: Option<PendingGridMove>,
    blur: Option<Subscription>,
    keys: Option<Subscription>,
}

#[derive(Debug)]
struct PendingGridMove {
    cell: GridCell,
    origin: Option<FocusHandle>,
    before: Option<GridCell>,
}

/// Moves one tab stop between grid cells, including cells revealed on demand.
#[derive(Clone, Debug)]
pub struct GridFocus {
    options: Rc<GridFocusOptions>,
    bindings: Rc<RefCell<GridBindings>>,
}

/// Creates a grid focus group.
#[must_use]
#[doc(alias = "createGridFocus")]
pub fn create_grid_focus(options: GridFocusOptions) -> GridFocus {
    GridFocus {
        options: Rc::new(options),
        bindings: Rc::default(),
    }
}

impl GridFocus {
    /// The active cell, if one has been entered.
    #[must_use]
    pub fn active(&self) -> Option<GridCell> {
        (self.options.key.get)()
    }

    pub(crate) fn dimensions(&self) -> (usize, usize) {
        ((self.options.rows)(), (self.options.cols)())
    }

    pub(crate) fn set_active(&self, cell: Option<GridCell>) {
        if self.active() != cell {
            (self.options.key.set)(cell);
        }
    }

    /// Whether this is the active cell.
    #[must_use]
    #[doc(alias = "isActive")]
    pub fn is_active(&self, cell: GridCell) -> bool {
        self.active() == Some(cell)
    }

    /// The place registered for a handle.
    #[must_use]
    #[doc(alias = "placeOf")]
    pub fn place_of(&self, el: &FocusHandle) -> Option<GridCell> {
        self.bindings
            .borrow()
            .cells
            .iter()
            .rev()
            .find(|(handle, _)| handle == el)
            .map(|(_, cell)| *cell)
    }

    fn allowed(&self, cell: GridCell) -> bool {
        cell.row < (self.options.rows)()
            && cell.col < (self.options.cols)()
            && !self
                .options
                .disabled
                .as_ref()
                .is_some_and(|disabled| disabled(cell))
    }

    fn cells(&self) -> impl DoubleEndedIterator<Item = GridCell> + '_ {
        let cols = (self.options.cols)();
        (0..(self.options.rows)())
            .flat_map(move |row| (0..cols).map(move |col| GridCell::new(row, col)))
    }

    /// The active cell, or the first enabled cell before the grid has focus.
    /// Read this once when rendering a batch of cells. Each call samples the
    /// current options, including changes captured by the disabled predicate.
    #[must_use]
    pub fn tab_stop(&self) -> Option<GridCell> {
        self.active()
            .or_else(|| self.cells().find(|&cell| self.allowed(cell)))
    }

    /// The item's tab index. To render a whole grid use [`Self::tab_stop`] once.
    #[must_use]
    #[doc(alias = "tabIndex")]
    pub fn tab_index(&self, cell: GridCell) -> i32 {
        if self.tab_stop() == Some(cell) { 0 } else { -1 }
    }

    /// Registers a mounted cell and removes it when the subscription drops.
    pub fn bind(&self, el: FocusHandle, cell: GridCell, window: &mut Window) -> Subscription {
        self.bindings.borrow_mut().cells.push((el.clone(), cell));
        if self
            .bindings
            .borrow()
            .pending
            .as_ref()
            .is_some_and(|pending| pending.cell == cell)
        {
            let bindings = Rc::downgrade(&self.bindings);
            let options = Rc::downgrade(&self.options);
            window.on_next_frame(move |window, cx| {
                if let (Some(bindings), Some(options)) = (bindings.upgrade(), options.upgrade()) {
                    Self { bindings, options }.finish(window, cx);
                }
            });
        }
        let bindings = Rc::downgrade(&self.bindings);
        Subscription::new(move || {
            if let Some(bindings) = bindings.upgrade() {
                let mut bindings = bindings.borrow_mut();
                if let Some(index) = bindings.cells.iter().position(|(handle, _)| handle == &el) {
                    bindings.cells.remove(index);
                }
            }
        })
    }

    fn cancel(&self, window: &Window, cx: &App, pointer: bool) {
        let (pending, restore) = {
            let mut bindings = self.bindings.borrow_mut();
            let Some(pending) = bindings.pending.take() else {
                return;
            };
            let active = window.focused(cx);
            let restore = pointer
                || !bindings
                    .cells
                    .iter()
                    .any(|(el, _)| active.as_ref() == Some(el) && el.is_rendered(window));
            bindings.blur = None;
            bindings.keys = None;
            (pending, restore)
        };
        if restore && self.active() == Some(pending.cell) {
            let before = pending.before.filter(|before| {
                self.bindings
                    .borrow()
                    .cells
                    .iter()
                    .any(|(el, cell)| cell == before && el.is_rendered(window))
            });
            (self.options.key.set)(before);
        }
    }

    fn finish(&self, window: &mut Window, cx: &mut App) {
        let mut bindings = self.bindings.borrow_mut();
        let Some(pending) = bindings.pending.as_ref() else {
            return;
        };
        if !fulfill_move(pending.origin.as_ref(), window, cx) {
            drop(bindings);
            self.cancel(window, cx, false);
            return;
        }
        let destination = bindings
            .cells
            .iter()
            .rev()
            .find(|(el, cell)| *cell == pending.cell && el.is_rendered(window))
            .map(|(el, _)| el.clone());
        if let Some(destination) = destination {
            bindings.pending = None;
            bindings.blur = None;
            bindings.keys = None;
            drop(bindings);
            destination.focus(window, cx);
        }
    }

    fn wait(&self, window: &mut Window, cx: &mut App) {
        let window_id = window.window_handle();
        let watch = Rc::downgrade(&self.bindings);
        let options = Rc::downgrade(&self.options);
        let keys = cx.intercept_keystrokes(move |_, window, cx| {
            if window.window_handle() == window_id
                && let (Some(bindings), Some(options)) = (watch.upgrade(), options.upgrade())
            {
                // Every new key ends the pending move. If it occurred on a
                // mounted cell, preserve the stop so navigation can continue.
                Self { options, bindings }.cancel(window, cx, false);
            }
        });
        let origin = self
            .bindings
            .borrow()
            .pending
            .as_ref()
            .and_then(|pending| pending.origin.clone());
        let blur = origin.as_ref().map(|origin| {
            let watch = Rc::downgrade(&self.bindings);
            let options = Rc::downgrade(&self.options);
            window.on_focus_out(origin, cx, move |_, window, cx| {
                if let (Some(bindings), Some(options)) = (watch.upgrade(), options.upgrade()) {
                    let group = Self { options, bindings };
                    window.defer(cx, move |window, cx| group.finish(window, cx));
                }
            })
        });
        let mut bindings = self.bindings.borrow_mut();
        bindings.blur = blur;
        bindings.keys = Some(keys);
    }

    /// Sets the active cell, reveals it and focuses its handle.
    pub fn focus(
        &self,
        cell: GridCell,
        mut details: GridFocusMove,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.allowed(cell) {
            return false;
        }
        details.from = self.active();
        let changed = details.from != Some(cell);
        if changed {
            (self.options.key.set)(Some(cell));
        }
        {
            let mut bindings = self.bindings.borrow_mut();
            bindings.blur = None;
            bindings.keys = None;
            bindings.pending = Some(PendingGridMove {
                cell,
                origin: window.focused(cx),
                before: details.from,
            });
        }
        if let Some(reveal) = &self.options.reveal {
            reveal(cell);
        }
        self.finish(window, cx);
        if self.bindings.borrow().pending.is_some() {
            self.wait(window, cx);
        }
        if changed && let Some(listener) = &self.options.on_move {
            listener(cell, details);
        }
        true
    }

    fn destination(
        &self,
        from: GridCell,
        key: NavigationKey,
        control: bool,
        rtl: bool,
    ) -> Option<GridCell> {
        GridNavigation {
            columns: (self.options.cols)(),
            page_size: self.options.page_size.as_ref().map_or(10, |page| page()),
            rtl,
        }
        .destination((self.options.rows)(), from, key, control, |cell| {
            self.allowed(cell)
        })
    }

    /// Cancels delayed focus when the grid or a surrounding view receives a press.
    pub fn pointer_down(&self, window: &Window, cx: &App) {
        self.cancel(window, cx, true);
    }

    /// Handles grid navigation and reports whether it consumed the key.
    pub fn keydown(
        &self,
        event: &KeyDownEvent,
        rtl: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let modifiers = event.keystroke.modifiers;
        if window.default_prevented() || modifiers.alt {
            return false;
        }
        let Some(key) = navigation_key(&event.keystroke.key) else {
            return false;
        };
        let Some(from) = self.tab_stop() else {
            return false;
        };
        let control = modifiers.control || modifiers.platform;
        let Some(cell) = self.destination(from, key, control, rtl) else {
            // A step consumes the key even when its starting point is no
            // longer enabled. A failed whole-grid search has no destination.
            if !control || matches!(key, NavigationKey::PageUp | NavigationKey::PageDown) {
                window.prevent_default();
            }
            return false;
        };
        window.prevent_default();
        self.focus(
            cell,
            GridFocusMove {
                from: None,
                reason: GridFocusReason::ListNavigation,
                event: Some(InputEvent::Key(event.clone())),
                shift: modifiers.shift,
            },
            window,
            cx,
        )
    }
}

// The same traversal also serves the legacy, slice-backed grid controls.
impl GridNavigation {
    pub(crate) fn destination(
        self,
        rows: usize,
        from: GridCell,
        key: NavigationKey,
        control: bool,
        allowed: impl Fn(GridCell) -> bool,
    ) -> Option<GridCell> {
        use NavigationKey::*;
        let cols = self.columns;
        let cells =
            || (0..rows).flat_map(move |row| (0..cols).map(move |col| GridCell::new(row, col)));
        let (row, col) = (from.row, from.col);
        let valid = |cell: &GridCell| allowed(*cell);
        let vertical = |row| GridCell::new(row, col);
        let horizontal = |col| GridCell::new(row, col);
        let stay = || allowed(from).then_some(from);
        match key {
            Home if control => cells().find(valid),
            End if control => cells().rfind(valid),
            Home => (0..cols).map(horizontal).find(valid),
            End => (0..cols).map(horizontal).rfind(valid),
            Up if !control => (0..row).map(vertical).rfind(valid).or_else(stay),
            Down if !control => (row.saturating_add(1)..rows)
                .map(vertical)
                .find(valid)
                .or_else(stay),
            Left | Right if !control => {
                if (key == Right) ^ self.rtl {
                    (col.saturating_add(1)..cols)
                        .map(horizontal)
                        .find(valid)
                        .or_else(stay)
                } else {
                    (0..col).map(horizontal).rfind(valid).or_else(stay)
                }
            }
            // Page navigation starts one step before the requested row.
            // Like arrows, it stays at that starting point if the rest of
            // the column is blocked, provided the starting cell is enabled.
            PageUp => {
                let target = row.saturating_sub(self.page_size);
                (0..=target)
                    .map(vertical)
                    .rfind(valid)
                    .or_else(|| target.checked_add(1).map(vertical).filter(valid))
            }
            PageDown => {
                let target = row.saturating_add(self.page_size).min(rows.checked_sub(1)?);
                (target..rows)
                    .map(vertical)
                    .find(valid)
                    .or_else(|| target.checked_sub(1).map(vertical).filter(valid))
            }
            _ => None,
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "focus")))]
mod tests {
    use super::*;
    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, TestAppContext, div,
    };
    use std::cell::Cell;

    fn setup(disabled: Option<Rc<dyn Fn(GridCell) -> bool>>) -> GridFocus {
        sized(3, 3, disabled)
    }

    fn sized(
        rows: usize,
        cols: usize,
        disabled: Option<Rc<dyn Fn(GridCell) -> bool>>,
    ) -> GridFocus {
        let active = Rc::new(Cell::new(None));
        create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new({
                    let active = active.clone();
                    move || active.get()
                }),
                set: Rc::new(move |cell| active.set(cell)),
            },
            rows: Rc::new(move || rows),
            cols: Rc::new(move || cols),
            disabled,
            page_size: None,
            reveal: None,
            on_move: None,
        })
    }

    #[test]
    fn control_end_reaches_the_last_enabled_cell_in_a_partial_row() {
        let grid = setup(Some(Rc::new(|cell| cell.row == 2 && cell.col > 0)));
        assert_eq!(
            grid.destination(GridCell::new(1, 1), NavigationKey::End, true, false),
            Some(GridCell::new(2, 0))
        );
    }

    #[test]
    fn control_home_skips_disabled_cells_at_the_start() {
        let grid = setup(Some(Rc::new(|cell| cell.row == 0 && cell.col < 2)));
        assert_eq!(
            grid.destination(GridCell::new(1, 1), NavigationKey::Home, true, false),
            Some(GridCell::new(0, 2))
        );
    }

    #[test]
    fn control_home_and_end_reach_the_corners_of_a_full_grid() {
        let grid = setup(None);
        assert_eq!(
            grid.destination(GridCell::new(1, 1), NavigationKey::Home, true, false),
            Some(GridCell::new(0, 0))
        );
        assert_eq!(
            grid.destination(GridCell::new(1, 1), NavigationKey::End, true, false),
            Some(GridCell::new(2, 2))
        );
    }

    #[gpui::test]
    fn page_keys_fall_back_one_row_inside_a_blocked_edge(cx: &mut TestAppContext) {
        struct Pages {
            grid: GridFocus,
            handle: FocusHandle,
            result: Option<(bool, bool)>,
        }
        impl Render for Pages {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().track_focus(&self.handle).on_key_down(cx.listener(
                    |this, event, window, cx| {
                        assert!(!window.default_prevented());
                        let moved = this.grid.keydown(event, false, window, cx);
                        this.result = Some((moved, window.default_prevented()));
                    },
                ))
            }
        }

        for (key, origin, blocked, expected) in [
            ("pagedown", 0, 4..5, Some(3)),
            ("pageup", 4, 0..1, Some(1)),
            ("pagedown", 0, 3..5, None),
            ("pageup", 4, 0..2, None),
        ] {
            let grid = sized(5, 1, Some(Rc::new(move |cell| blocked.contains(&cell.row))));
            grid.set_active(Some(GridCell::new(origin, 0)));
            let (view, cx) = cx.add_window_view(|_, cx| Pages {
                grid,
                handle: cx.focus_handle(),
                result: None,
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| view.read(cx).handle.clone().focus(window, cx));
            cx.simulate_keystrokes(key);
            cx.update(|_, cx| {
                let view = view.read(cx);
                assert_eq!(view.result, Some((expected.is_some(), true)), "{key}");
                assert_eq!(
                    view.grid.active(),
                    Some(GridCell::new(expected.unwrap_or(origin), 0))
                );
            });
        }
    }

    #[test]
    fn grid_render_samples_the_initial_stop_once_and_refreshes_the_next_frame() {
        let calls = Rc::new(Cell::new(0));
        let first_row = Rc::new(Cell::new(50));
        let grid = sized(
            100,
            4,
            Some(Rc::new({
                let calls = calls.clone();
                let first_row = first_row.clone();
                move |cell| {
                    calls.set(calls.get() + 1);
                    cell.row < first_row.get()
                }
            })),
        );
        for row in [50, 1] {
            calls.set(0);
            first_row.set(row);
            let stop = grid.tab_stop();
            let stops = grid
                .cells()
                .filter(|cell| Some(*cell) == stop)
                .collect::<Vec<_>>();
            assert_eq!(stops, [GridCell::new(row, 0)]);
            assert_eq!(calls.get(), row * 4 + 1);
        }
        grid.set_active(Some(GridCell::new(53, 2)));
        calls.set(0);
        assert_eq!(grid.tab_stop(), grid.active());
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn changing_disabled_rows_updates_the_initial_grid_stop() {
        let disabled_row = Rc::new(Cell::new(0));
        let grid = setup(Some(Rc::new({
            let disabled_row = disabled_row.clone();
            move |cell| cell.row == disabled_row.get()
        })));
        assert_eq!(grid.tab_index(GridCell::new(0, 0)), -1);
        assert_eq!(grid.tab_index(GridCell::new(1, 0)), 0);
        disabled_row.set(1);
        assert_eq!(grid.tab_index(GridCell::new(0, 0)), 0);
        assert_eq!(grid.tab_index(GridCell::new(1, 0)), -1);
    }

    #[gpui::test]
    fn grid_dispatch_moves_one_stop_and_reports_shift_after_skipping_a_row(
        cx: &mut TestAppContext,
    ) {
        struct Grid {
            grid: GridFocus,
            handles: [FocusHandle; 9],
            bindings: Vec<Subscription>,
        }

        impl Render for Grid {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                if self.bindings.is_empty() {
                    self.bindings
                        .extend(self.handles.iter().enumerate().map(|(index, handle)| {
                            self.grid.bind(
                                handle.clone(),
                                GridCell::new(index / 3, index % 3),
                                window,
                            )
                        }));
                }
                div()
                    .on_key_down(cx.listener(|this, event, window, cx| {
                        assert!(this.grid.keydown(event, false, window, cx));
                    }))
                    .children(self.handles.iter().enumerate().map(|(index, handle)| {
                        let stop = self.grid.tab_index(GridCell::new(index / 3, index % 3)) == 0;
                        div().track_focus(&handle.clone().tab_stop(stop))
                    }))
            }
        }

        let active = Rc::new(Cell::new(None));
        let revealed = Rc::new(RefCell::new(Vec::new()));
        let moves = Rc::new(RefCell::new(Vec::new()));
        let disabled_row = Rc::new(Cell::new(None));
        let (view, cx) = cx.add_window_view(|_, cx| Grid {
            grid: create_grid_focus(GridFocusOptions {
                key: GridFocusKey {
                    get: Rc::new({
                        let active = active.clone();
                        move || active.get()
                    }),
                    set: Rc::new({
                        let active = active.clone();
                        move |cell| active.set(cell)
                    }),
                },
                rows: Rc::new(|| 3),
                cols: Rc::new(|| 3),
                disabled: Some(Rc::new({
                    let disabled_row = disabled_row.clone();
                    move |cell| Some(cell.row) == disabled_row.get()
                })),
                page_size: Some(Rc::new(|| 1)),
                reveal: Some(Rc::new({
                    let revealed = revealed.clone();
                    move |cell| revealed.borrow_mut().push(cell)
                })),
                on_move: Some(Rc::new({
                    let moves = moves.clone();
                    move |cell, details| moves.borrow_mut().push((cell, details))
                })),
            }),
            handles: std::array::from_fn(|_| cx.focus_handle()),
            bindings: Vec::new(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let view = view.read(cx);
            assert_eq!(view.grid.tab_index(GridCell::new(0, 0)), 0);
            assert_eq!(view.grid.tab_index(GridCell::new(0, 1)), -1);
            view.handles[0].clone().focus(window, cx);
        });
        for (keys, row, col) in [
            ("right", 0, 1),
            ("end", 0, 2),
            ("pagedown", 1, 2),
            ("ctrl-end", 2, 2),
            ("ctrl-home", 0, 0),
            ("end", 0, 2),
            ("pagedown", 1, 2),
            ("pageup", 0, 2),
            ("cmd-end", 2, 2),
            ("cmd-home", 0, 0),
            ("up", 0, 0),
        ] {
            cx.simulate_keystrokes(keys);
            let expected = GridCell::new(row, col);
            cx.update(|window, cx| {
                let view = view.read(cx);
                assert_eq!(view.grid.active(), Some(expected), "{keys}");
                assert!(view.handles[row * 3 + col].is_focused(window), "{keys}");
                assert_eq!(
                    view.grid
                        .cells()
                        .filter(|&cell| view.grid.tab_index(cell) == 0)
                        .count(),
                    1
                );
            });
        }
        disabled_row.set(Some(1));
        cx.simulate_keystrokes("shift-down");
        let end = GridCell::new(2, 0);
        assert_eq!(active.get(), Some(end));
        assert_eq!(revealed.borrow().last(), Some(&end));
        let moves = moves.borrow();
        let (to, details) = moves.last().unwrap();
        assert_eq!(*to, end);
        assert_eq!(details.from, Some(GridCell::new(0, 0)));
        assert_eq!(details.reason, GridFocusReason::ListNavigation);
        assert!(details.shift);
    }

    #[test]
    fn only_cells_entering_or_leaving_the_stop_are_notified() {
        let mut keys = Vec::new();
        assert!(!BY_CELL.moved(
            Some(GridCell::new(2, 1)),
            Some(GridCell::new(2, 2)),
            |key| keys.push(key)
        ));
        assert_eq!(keys, ["2:1", "2:2"]);
        assert!(BY_CELL.moved(None, Some(GridCell::new(2, 0)), |_| unreachable!()));
    }

    struct ExampleGrid {
        handles: [FocusHandle; 3],
        grid: GridFocus,
        bindings: [Option<Subscription>; 2],
        reveal_last: bool,
    }

    impl ExampleGrid {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                handles: std::array::from_fn(|_| cx.focus_handle()),
                grid: setup(None),
                bindings: [None, None],
                reveal_last: false,
            }
        }
    }

    impl Render for ExampleGrid {
        fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.bindings[0].get_or_insert_with(|| {
                self.grid
                    .bind(self.handles[0].clone(), GridCell::new(0, 0), window)
            });
            let mut root = div()
                .child(div().track_focus(&self.handles[0]))
                .child(div().track_focus(&self.handles[2]));
            if self.reveal_last {
                self.bindings[1].get_or_insert_with(|| {
                    self.grid
                        .bind(self.handles[1].clone(), GridCell::new(2, 2), window)
                });
                root = root.child(div().track_focus(&self.handles[1]));
            }
            root
        }
    }

    #[gpui::test]
    fn focus_waits_for_a_cell_to_bind(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
                assert!(view.handles[0].is_focused(window));
                assert_eq!(view.grid.tab_index(GridCell::new(2, 2)), 0);
                view.reveal_last = true;
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(view.read(cx).handles[1].is_focused(window));
        });
    }

    #[gpui::test]
    fn a_key_on_a_cell_cancels_waiting_grid_focus_without_rolling_back_the_stop(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
            });
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.reveal_last = true;
                cx.notify();
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.handles[0].is_focused(window));
            assert_eq!(view.grid.active(), Some(GridCell::new(2, 2)));
        });
    }

    #[gpui::test]
    fn waiting_for_a_cell_does_not_steal_external_focus(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
                view.handles[2].focus(window, cx);
                view.reveal_last = true;
                cx.notify();
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.handles[2].is_focused(window));
            assert_eq!(view.grid.active(), Some(GridCell::new(0, 0)));
        });
    }

    #[gpui::test]
    fn a_press_restores_the_previous_rendered_grid_stop(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
                view.grid.pointer_down(window, cx);
                view.reveal_last = true;
                cx.notify();
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.handles[0].is_focused(window));
            assert_eq!(view.grid.active(), Some(GridCell::new(0, 0)));
        });
    }

    #[gpui::test]
    fn a_newer_move_replaces_pending_grid_focus(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
                view.grid
                    .focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                view.reveal_last = true;
                cx.notify();
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.handles[0].is_focused(window));
            assert_eq!(view.grid.active(), Some(GridCell::new(0, 0)));
        });
    }

    #[gpui::test]
    fn destroying_the_grid_releases_pending_focus_watchers(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleGrid::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                let grid = std::mem::replace(&mut view.grid, setup(None));
                grid.focus(GridCell::new(0, 0), GridFocusMove::default(), window, cx);
                grid.focus(GridCell::new(2, 2), GridFocusMove::default(), window, cx);
                let weak = Rc::downgrade(&grid.bindings);
                drop(grid);
                assert!(weak.upgrade().is_none());
            });
            window.simulate_next_frame(cx);
            assert!(view.read(cx).handles[0].is_focused(window));
        });
    }
}
