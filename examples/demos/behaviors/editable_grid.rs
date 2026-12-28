// Shared by the UI SDK budget and price table examples (Apache-2.0).
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Subscription, Window,
};
use gpui_ui_sdk::{
    focus::{
        GridCell, GridFocus, GridFocusKey, GridFocusMove, GridFocusOptions, GridFocusReason,
        create_grid_focus,
    },
    kernel::InputEvent,
    lists::{EditorMode, InlineEdit, InlineEditKey, InlineEditReason},
    text::{TextChanged, TextInput},
};
use std::{cell::Cell, rc::Rc};

pub(super) fn coordinate(id: &str) -> GridCell {
    let (row, col) = id.split_once(':').expect("grid cell id");
    GridCell::new(row.parse().unwrap(), col.parse().unwrap())
}

pub(super) struct Editor {
    pub(super) cell: GridCell,
    pub(super) input: Entity<TextInput>,
    _blur: Subscription,
    _change: Subscription,
}

pub(super) struct EditableGrid<T> {
    pub(super) data: T,
    pub(super) focus: GridFocus,
    pub(super) editor: Option<Editor>,
    edit: InlineEdit,
    cells: Vec<(FocusHandle, Subscription)>,
    rows: &'static [&'static str],
    columns: &'static [&'static str],
    wrap_tab: bool,
}

impl<T: 'static> EditableGrid<T> {
    pub(super) fn new(
        data: T,
        edit: InlineEdit,
        rows: &'static [&'static str],
        columns: &'static [&'static str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let active = Rc::new(Cell::new(None));
        let get = active.clone();
        let focus = create_grid_focus(GridFocusOptions {
            key: GridFocusKey {
                get: Rc::new(move || get.get()),
                set: Rc::new(move |value| active.set(value)),
            },
            rows: Rc::new(move || rows.len()),
            cols: Rc::new(move || columns.len()),
            page_size: None,
            reveal: None,
            on_move: None,
            disabled: None,
        });
        let mut cells = Vec::new();
        for row in 0..rows.len() {
            for col in 0..columns.len() {
                let handle = cx.focus_handle();
                let lease = focus.bind(handle.clone(), GridCell::new(row, col), window);
                cells.push((handle, lease));
            }
        }

        Self {
            data,
            edit,
            rows,
            columns,
            focus,
            cells,
            editor: None,
            wrap_tab: false,
        }
    }

    pub(super) fn wrap_tab(mut self) -> Self {
        self.wrap_tab = true;
        self
    }

    pub(super) fn press(
        &mut self,
        cell: GridCell,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        self.blur(cx);
        self.focus.focus(
            cell,
            GridFocusMove {
                reason: GridFocusReason::ItemPress,
                event: Some(InputEvent::MouseDown(event.clone())),
                ..Default::default()
            },
            window,
            cx,
        );
        if self
            .edit
            .dblclick(format!("{}:{}", cell.row, cell.col), event)
        {
            self.begin(cell, window, cx);
        }
        cx.notify();
    }

    fn blur(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.take() {
            self.edit.set_text(editor.input.read(cx).value());
            if !self.edit.end(InlineEditReason::FocusOut, None) {
                self.edit.cancel();
            }
            cx.notify();
        }
    }

    pub(super) fn handle(&self, cell: GridCell) -> &FocusHandle {
        &self.cells[cell.row * self.columns.len() + cell.col].0
    }

    fn begin(&mut self, cell: GridCell, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.edit.draft().expect("started a draft");
        let label = format!("{}, {}", self.rows[cell.row], self.columns[cell.col]);
        let input = cx.new(|cx| TextInput::new(label, window, cx).with_default_value(&draft.text));

        let handle = input.read(cx).focus_handle(cx);
        let id = input.entity_id();
        let blur = cx.on_blur(&handle, window, move |this, _, cx| {
            if this
                .editor
                .as_ref()
                .is_some_and(|editor| editor.input.entity_id() == id)
            {
                this.blur(cx);
            }
        });
        let change = cx.subscribe(&input, |_, _, _: &TextChanged, cx| cx.notify());
        if self
            .edit
            .bind_input(handle, Some(self.handle(cell).clone()), None, window, cx)
            .is_some_and(|selection| !selection.is_empty())
        {
            input.update(cx, |input, cx| input.select_all(window, cx));
        }
        self.editor = Some(Editor {
            cell,
            input,
            _blur: blur,
            _change: change,
        });
        cx.notify();
    }

    pub(super) fn keydown(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() {
            return;
        }
        if let Some(editor) = &self.editor {
            let cell = editor.cell;
            let input = editor.input.read(cx);
            self.edit.set_text(input.value());
            let mode = EditorMode {
                composing: input.is_composing(),
                multiline: false,
            };
            let result = self.edit.input_keydown(event, mode, window, cx);
            if matches!(result, InlineEditKey::Ignored | InlineEditKey::Rejected) {
                return;
            }
            self.editor = None;
            let step = if event.keystroke.modifiers.shift {
                -1
            } else {
                1
            };
            let next = match result {
                InlineEditKey::Saved(InlineEditReason::EnterKey) => cell
                    .row
                    .checked_add_signed(step)
                    .map(|row| GridCell { row, ..cell }),
                InlineEditKey::Saved(InlineEditReason::TabKey) if self.wrap_tab => {
                    let cols = self.columns.len();
                    (cell.row * cols + cell.col)
                        .checked_add_signed(step)
                        .map(|index| GridCell::new(index / cols, index % cols))
                }
                InlineEditKey::Saved(InlineEditReason::TabKey) => cell
                    .col
                    .checked_add_signed(step)
                    .map(|col| GridCell { col, ..cell }),
                _ => None,
            };
            if let Some(next) = next {
                self.focus.focus(next, GridFocusMove::default(), window, cx);
            }
            cx.notify();
            return;
        }
        let Some(cell) = window
            .focused(cx)
            .and_then(|handle| self.focus.place_of(&handle))
        else {
            return;
        };
        if self
            .edit
            .keydown(format!("{}:{}", cell.row, cell.col), event)
        {
            window.prevent_default();
            cx.stop_propagation();
            self.begin(cell, window, cx);
        } else if self.focus.keydown(event, false, window, cx) {
            cx.stop_propagation();
            cx.notify();
        }
    }
}
