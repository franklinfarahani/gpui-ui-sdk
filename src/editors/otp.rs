use super::*;
use crate::inputs::{OtpInput as Model, OtpPattern, OtpSlot, SlotKey};
use std::{cell::RefCell, rc::Rc};

/// The source of an OTP value change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OtpEdit {
    /// Text entry or deletion.
    Input,
    /// Clipboard paste.
    Paste,
    /// Clipboard cut.
    Cut,
    /// An explicit value replacement.
    SetValue,
    /// Restoring the initial value.
    Reset,
    /// Undoing an edit.
    Undo,
    /// Reapplying an undone edit.
    Redo,
}

/// An accepted change to the OTP value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtpChanged {
    /// Current code.
    pub value: String,
    /// Source of the change.
    pub reason: OtpEdit,
}

/// Emitted after an accepted edit produces a full code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtpCompleted(pub OtpChanged);

type OtpChangeHandler = dyn Fn(&OtpChanged) -> bool;
type SlotRenderer = dyn Fn(usize, OtpSlot) -> AnyElement;

#[derive(Debug, Clone)]
struct Snapshot {
    shift_selection: Option<(usize, usize)>,
    model: Model,
    deletion_caret: Option<usize>,
}

#[derive(Debug)]
struct Composition {
    original: Snapshot,
    base: Model,
    selection: Range<usize>,
    marked: Range<usize>,
}

/// A single accessible text input drawn as a fixed number of slots.
pub struct OtpInput {
    model: Model,
    initial: String,
    label: SharedString,
    focus: FocusHandle,
    focused: bool,
    disabled: bool,
    owner_disabled: bool,
    form_disabled: bool,
    read_only: bool,
    required: bool,
    rtl: bool,
    pressed_slot: Option<usize>,
    composition: Option<Composition>,
    geometry: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    render_slot: Option<Box<SlotRenderer>>,
    control_only: bool,
    shift_selection: Option<(usize, usize)>,
    deletion_caret: Option<usize>,
    on_change: Option<Box<OtpChangeHandler>>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl std::fmt::Debug for OtpInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The model and initial value hold the code, so they stay out.
        f.debug_struct("OtpInput")
            .field("label", &self.label)
            .field("focus", &self.focus)
            .field("focused", &self.focused)
            .field("disabled", &self.disabled)
            .field("owner_disabled", &self.owner_disabled)
            .field("form_disabled", &self.form_disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("rtl", &self.rtl)
            .field("pressed_slot", &self.pressed_slot)
            .field("geometry", &self.geometry)
            .field("shift_selection", &self.shift_selection)
            .field("deletion_caret", &self.deletion_caret)
            .finish_non_exhaustive()
    }
}

impl OtpInput {
    /// Creates an editor with the given capacity, character pattern and accessible label.
    pub fn new(
        label: impl Into<SharedString>,
        capacity: usize,
        pattern: OtpPattern,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_focus(&focus, window, |this, _, cx| {
            this.capture_focus(cx);
        })
        .detach();
        cx.on_blur(&focus, window, |this, _, cx| {
            this.commit_mark(cx);
            this.focused = false;
            this.model.blur();
            cx.notify();
        })
        .detach();
        Self {
            model: Model::new(capacity, pattern),
            initial: String::new(),
            label: label.into(),
            focus,
            focused: false,
            disabled: false,
            owner_disabled: false,
            form_disabled: false,
            read_only: false,
            required: false,
            rtl: false,
            pressed_slot: None,
            composition: None,
            geometry: Default::default(),
            render_slot: None,
            control_only: false,
            shift_selection: None,
            deletion_caret: None,
            on_change: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn into_control(mut self) -> Self {
        self.control_only = true;
        self
    }

    pub(crate) fn configure_control(
        &mut self,
        options: crate::otp_input::NativeOptions<'_>,
        cx: &mut Context<Self>,
    ) {
        let crate::otp_input::NativeOptions {
            label,
            value,
            capacity,
            pattern,
            disabled,
            read_only,
            required,
        } = options;
        let changed = self.label != label
            || self.owner_disabled != disabled
            || self.read_only != read_only
            || self.required != required
            || self.value() != value
            || self.model.slots().count() != capacity;
        self.label = label;
        self.owner_disabled = disabled;
        self.disabled = disabled || self.form_disabled;
        self.read_only = read_only;
        self.required = required;
        let previous = self.model.selection();
        if self.model.slots().count() != capacity {
            self.model = Model::new(capacity, pattern);
            if self.focused {
                self.model.focus();
            }
        } else {
            self.model.set_pattern(pattern);
        }
        if self.value() != value {
            self.model.set_value(value);
            self.model.select(previous);
            self.deletion_caret = None;
            self.shift_selection = None;
            self.composition = None;
        }
        if self.disabled && self.focused {
            self.focused = false;
            self.model.blur();
            crate::text::blur_disabled_control(&self.focus, |control| control.disabled, cx);
        }
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn set_slot_geometry(&self, slots: Vec<Bounds<Pixels>>) {
        *self.geometry.borrow_mut() = slots;
    }

    pub(crate) fn focus_control(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled {
            self.focus.focus(window, cx);
            self.capture_focus(cx);
        }
    }

    fn capture_focus(&mut self, cx: &mut Context<Self>) {
        if self.disabled || self.focused {
            return;
        }
        self.focused = true;
        self.deletion_caret = None;
        self.model.focus();
        if let Some(index) = self.pressed_slot.take() {
            self.model.press_slot(index);
        }
        cx.notify();
    }

    pub(crate) fn has_focus(&self) -> bool {
        self.focused
    }

    /// Supplies the initial code, also used by reset.
    #[must_use]
    pub fn with_value(mut self, value: &str) -> Self {
        self.initial = self.model.clean_code(value);
        self.model.set_value(&self.initial);
        self
    }

    /// Sets whether the input can receive focus or user edits.
    #[must_use]
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.owner_disabled = disabled;
        self.disabled = disabled || self.form_disabled;
        self
    }

    /// Sets whether the input accepts user edits.
    #[must_use]
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Requires a complete code before the form can submit.
    #[must_use]
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Sets right-to-left slot order and arrow navigation.
    #[must_use]
    pub fn with_rtl(mut self, rtl: bool) -> Self {
        self.rtl = rtl;
        self
    }

    /// Supplies custom contents for each slot.
    #[must_use]
    pub fn with_slot<E: IntoElement>(
        mut self,
        render: impl Fn(usize, OtpSlot) -> E + 'static,
    ) -> Self {
        self.render_slot = Some(Box::new(move |index, slot| {
            render(index, slot).into_any_element()
        }));
        self
    }

    /// Returns the current code.
    #[must_use]
    pub fn value(&self) -> String {
        self.model.value()
    }

    /// Returns whether every slot is filled.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.model.is_complete()
    }

    /// Returns the slot offsets selected in the current code.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.deletion_caret
            .map_or_else(|| self.model.selection(), |at| at..at)
    }

    /// Selects the given range of slots.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.shift_selection = None;
        self.deletion_caret = None;
        self.model.select(range);
        cx.notify();
    }

    /// Returns the current display data, in logical order.
    pub fn slots(&self) -> impl Iterator<Item = OtpSlot> + '_ {
        self.model.slots().enumerate().map(|(index, mut slot)| {
            if let Some(at) = self.deletion_caret {
                slot.active = self.focused && index == at;
                slot.caret = slot.active && slot.character.is_none();
            }
            slot
        })
    }

    /// Consults the callback before committing a proposed change. Returning false cancels it.
    #[must_use]
    pub fn with_change_handler(mut self, handler: impl Fn(&OtpChanged) -> bool + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Sets the code after filtering it to the capacity and pattern.
    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        self.commit_mark(cx);
        self.edit(OtpEdit::SetValue, cx, |model| {
            let code = model.clean_code(value);
            code != model.value() && model.set_value(&code)
        })
    }

    /// Restores the initial code.
    pub fn reset(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(composition) = self.composition.take() {
            self.restore(composition.original);
        }
        let initial = self.initial.clone();
        let was_initial = self.value() == initial;
        let changed = self.edit(OtpEdit::Reset, cx, |model| model.set_value(&initial));
        if changed || was_initial {
            self.undo.clear();
            self.redo.clear();
        }
        changed
    }

    /// Inserts a normalized clipboard code, rejecting invalid text.
    pub fn paste(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.disabled || self.read_only {
            return false;
        }
        self.commit_mark(cx);
        let before = self.snapshot();
        if self.insert(text, true) {
            self.finish_edit(before, OtpEdit::Paste, cx)
        } else {
            false
        }
    }

    fn paste_clipboard(&mut self, item: ClipboardItem, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.paste(&text, cx);
        }
    }

    fn edit(
        &mut self,
        reason: OtpEdit,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Model) -> bool,
    ) -> bool {
        let before = self.snapshot();
        if !apply(&mut self.model) {
            return false;
        }
        self.deletion_caret = None;
        self.shift_selection = None;
        self.finish_edit(before, reason, cx)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            shift_selection: self.shift_selection,
            model: self.model.clone(),
            deletion_caret: self.deletion_caret,
        }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.model = snapshot.model;
        self.deletion_caret = snapshot.deletion_caret;
        self.shift_selection = snapshot.shift_selection;
    }

    fn finish_edit(&mut self, before: Snapshot, reason: OtpEdit, cx: &mut Context<Self>) -> bool {
        if !self.emit_change(&before, reason, cx) {
            return false;
        }
        if reason != OtpEdit::Reset {
            if self.undo.len() == 100 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
        }
        true
    }

    fn history(&mut self, redo: bool, cx: &mut Context<Self>) {
        let before = self.snapshot();
        let (source, reason) = if redo {
            (&self.redo, OtpEdit::Redo)
        } else {
            (&self.undo, OtpEdit::Undo)
        };
        let Some(next) = source.last().cloned() else {
            return;
        };
        self.restore(next);
        let selection = self.model.selection();
        if self.focused {
            self.model.focus();
            self.model.select(selection);
        } else {
            self.model.blur();
        }
        if self.emit_change(&before, reason, cx) {
            let (source, destination) = if redo {
                (&mut self.redo, &mut self.undo)
            } else {
                (&mut self.undo, &mut self.redo)
            };
            source.pop();
            destination.push(before);
        }
    }

    fn insert(&mut self, text: &str, paste: bool) -> bool {
        let accepted = if let Some(at) = self.deletion_caret {
            let mut draft = self.model.clone();
            draft.set_value("");
            if !draft.paste(text) {
                return false;
            }
            let insert = draft.value();
            let capacity = self.model.slots().count();
            let count = insert.chars().count();
            if count >= capacity {
                self.model.set_value(&insert)
            } else {
                let current: Vec<_> = self.value().chars().collect();
                let value: String = current[..at]
                    .iter()
                    .copied()
                    .chain(insert.chars())
                    .chain(current[at..].iter().copied())
                    .take(capacity)
                    .collect();
                self.model.set_value(&value);
                let next = at + count;
                self.model.select(next..next);
                true
            }
        } else if paste {
            self.model.paste(text)
        } else {
            self.model.insert(text) || self.model.paste(text)
        };
        if accepted {
            self.deletion_caret = None;
            self.shift_selection = None;
        }
        accepted
    }

    fn delete(&mut self, backward: bool, reason: OtpEdit, cx: &mut Context<Self>) {
        let old = self.value();
        let mut selection = self.selection();
        if selection.is_empty() {
            if backward {
                selection.start = selection.start.saturating_sub(1);
            } else {
                selection.end = (selection.end + 1).min(old.chars().count());
            }
        }
        if selection.is_empty() {
            return;
        }
        let at = selection.start;
        let before = self.snapshot();
        self.model.select(selection);
        if self.model.delete(backward) {
            self.shift_selection = None;
            self.deletion_caret = Some(at);
            self.finish_edit(before, reason, cx);
        }
    }

    fn emit_change(&mut self, before: &Snapshot, reason: OtpEdit, cx: &mut Context<Self>) -> bool {
        let value = self.value();
        cx.notify();
        if value == before.model.value() {
            return false;
        }
        let change = OtpChanged { value, reason };
        if self
            .on_change
            .as_ref()
            .is_some_and(|handler| !handler(&change))
        {
            self.restore(before.clone());
            return false;
        }
        cx.emit(change.clone());
        if self.is_complete() && reason != OtpEdit::Reset {
            cx.emit(OtpCompleted(change));
        }
        true
    }

    pub(crate) fn press(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.commit_mark(cx);
        self.shift_selection = None;
        self.deletion_caret = None;
        if !self.focused {
            self.pressed_slot = Some(index);
            self.model.focus();
        }
        self.model.press_slot(index);
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.composition.is_some() {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let editable = !self.read_only;
        let key = event.keystroke.key.as_str();
        if modifiers.platform || modifiers.control {
            match key {
                "a" => self.select(0..self.value().chars().count(), cx),
                "c" | "x" => {
                    let range = self.selection();
                    if !range.is_empty() {
                        let text = self
                            .value()
                            .chars()
                            .skip(range.start)
                            .take(range.len())
                            .collect();
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        if key == "x" && editable {
                            self.delete(true, OtpEdit::Cut, cx);
                        }
                    }
                }
                "z" if editable => self.history(modifiers.shift, cx),
                "y" if editable => self.history(true, cx),
                "v" if editable => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.paste(&text, cx);
                    }
                }
                _ => return,
            }
        } else {
            match key {
                "backspace" | "delete" if editable => {
                    self.delete(key == "backspace", OtpEdit::Input, cx);
                }
                "left" | "right" | "home" | "end" => {
                    let command = match key {
                        "left" => SlotKey::Left,
                        "right" => SlotKey::Right,
                        "home" => SlotKey::Home,
                        _ => SlotKey::End,
                    };
                    if modifiers.shift {
                        self.extend_selection(command, cx);
                    } else {
                        self.shift_selection = None;
                        if let Some(caret) = self.deletion_caret.take() {
                            let index = match command {
                                SlotKey::Home => 0,
                                SlotKey::End => self.value().chars().count(),
                                SlotKey::Left | SlotKey::Right
                                    if (command == SlotKey::Left) != self.rtl =>
                                {
                                    caret.saturating_sub(1)
                                }
                                _ => caret,
                            };
                            self.model.select(index..index);
                        } else {
                            self.model.navigate(command, self.rtl);
                        }
                        cx.notify();
                    }
                }
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    fn extend_selection(&mut self, command: SlotKey, cx: &mut Context<Self>) {
        let selection = self.selection();
        let length = self.value().chars().count();
        let backwards = command == SlotKey::Home
            || matches!(command, SlotKey::Left | SlotKey::Right)
                && (command == SlotKey::Left) != self.rtl;
        let (anchor, head) = self.shift_selection.unwrap_or({
            if backwards {
                (selection.end, selection.start)
            } else {
                (selection.start, selection.end)
            }
        });
        let head = match command {
            SlotKey::Home => 0,
            SlotKey::End => length,
            _ if backwards => head.saturating_sub(1),
            _ => (head + 1).min(length),
        };
        self.shift_selection = Some((anchor, head));
        self.deletion_caret = None;
        self.model.select(anchor.min(head)..anchor.max(head));
        cx.notify();
    }

    fn offset_text(&self) -> String {
        self.value()
    }
    fn selection_reversed(&self) -> bool {
        self.shift_selection
            .is_some_and(|(anchor, head)| head < anchor)
    }
    fn marked_range(&self) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|composition| composition.marked.clone())
    }

    fn commit_mark(&mut self, cx: &mut Context<Self>) {
        if let Some(composition) = self.composition.take() {
            self.model.select(self.model.selection());
            self.finish_edit(composition.original, OtpEdit::Input, cx);
        }
    }

    fn replace_native(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        marked: Option<Range<usize>>,
        cx: &mut Context<Self>,
    ) {
        if self.disabled || self.read_only {
            return;
        }

        if range.is_none()
            && marked.is_none()
            && self.composition.is_none()
            && self.deletion_caret.is_some()
            && !text.is_empty()
        {
            let before = self.snapshot();
            if self.insert(text, false) {
                self.finish_edit(before, OtpEdit::Input, cx);
            }
            return;
        }

        let composition = self.composition.take();
        let had_composition = composition.is_some();
        let explicit = range.is_some();
        let (original, base, selection) = match composition {
            Some(composition) => {
                let (base, selection) = if let Some(range) = range {
                    (self.model.clone(), range)
                } else {
                    (composition.base, composition.selection)
                };
                (composition.original, base, selection)
            }
            None => (
                self.snapshot(),
                self.model.clone(),
                range.unwrap_or_else(|| self.selection()),
            ),
        };
        if had_composition && text.is_empty() && marked.is_none() && !explicit {
            self.restore(original);
            cx.notify();
            return;
        }
        self.model = base.clone();
        self.shift_selection = None;
        self.deletion_caret = None;
        let capacity = self.slots().count();
        let code = self.model.native_code(text);
        let count = code.as_ref().map_or(0, |code| code.chars().count());
        let accepted = if count > 0 {
            self.model.select_exact(selection.clone());
            code.is_some_and(|code| self.model.insert(&code))
        } else if text.is_empty() && marked.is_none() && !selection.is_empty() {
            self.model.select_exact(selection.clone());
            self.model.delete(true)
        } else {
            false
        };
        if !accepted && (!had_composition || marked.is_none()) {
            self.restore(original.clone());
        }

        if let Some(selected) = marked {
            let len = self.value().chars().count();
            let start = if count >= capacity {
                0
            } else {
                selection.start.min(len)
            };
            let end = if accepted {
                (start + count).min(len)
            } else {
                start
            };
            if accepted {
                let offset = |index| {
                    let byte = text
                        .char_indices()
                        .nth(index)
                        .map_or(text.len(), |(byte, _)| byte);
                    self.model
                        .native_code(&text[..byte])
                        .map_or(0, |code| code.chars().count())
                };
                let selection = (start + offset(selected.start)).min(end)
                    ..(start + offset(selected.end)).min(end);
                self.model.select_exact(selection);
            }
            self.composition = Some(Composition {
                original,
                base,
                selection,
                marked: start..end,
            });
            cx.notify();
        } else {
            self.finish_edit(original, OtpEdit::Input, cx);
        }
    }
}

native_input!(OtpInput);

impl EventEmitter<OtpChanged> for OtpInput {}
impl EventEmitter<OtpCompleted> for OtpInput {}

impl Focusable for OtpInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for OtpInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let geometry = self.geometry.clone();
        let rtl = self.rtl;
        let mut slots: Vec<_> = self.slots().enumerate().collect();
        if self.control_only {
            slots.clear();
        } else if rtl {
            slots.reverse();
        }
        let focus = self.focus.clone();
        let a11y = cx.weak_entity();
        let set_value = cx.weak_entity();
        div()
            .when(!self.control_only, |div| {
                div.on_children_prepainted(move |children, _, _| {
                    let mut bounds = geometry.borrow_mut();
                    bounds.clear();
                    bounds.extend(children.iter().skip(1).copied());
                    if rtl {
                        bounds.reverse();
                    }
                })
            })
            .id("otp-input")
            .relative()
            .flex()
            .when(self.control_only, |div| div.size_full())
            .when(!self.control_only, |div| div.gap_1())
            .when(!self.disabled, |div| div.track_focus(&focus).tab_stop(true))
            .role(Role::TextInput)
            .aria_label(self.label.clone())
            .aria_value(self.value())
            .when(self.required, |div| {
                div.a11y_synthetic_children(|builder| builder.parent_node().set_required())
            })
            .on_a11y_action(AccessibleAction::Focus, move |_, window, cx| {
                let _ = a11y.update(cx, |this, cx| {
                    if !this.disabled {
                        this.focus.focus(window, cx);
                    }
                });
            })
            .when(!self.disabled && !self.read_only, |div| {
                div.on_a11y_action(AccessibleAction::SetValue, move |data, _, cx| {
                    if let Some(gpui::accesskit::ActionData::Value(value)) = data {
                        let _ = set_value.update(cx, |this, cx| {
                            if !this.disabled && !this.read_only {
                                this.set_value(value, cx);
                            }
                        });
                    }
                })
            })
            .on_key_down(cx.listener(Self::key_down))
            .when(!self.disabled, |div| {
                div.child(input_surface(cx.entity(), focus))
            })
            .children(slots.into_iter().map(|(index, slot)| {
                let content = self
                    .render_slot
                    .as_ref()
                    .map(|render| render(index, slot))
                    .unwrap_or_else(|| {
                        div()
                            .child(slot.character.map(|ch| ch.to_string()).unwrap_or_else(|| {
                                if slot.caret {
                                    "|".into()
                                } else {
                                    String::new()
                                }
                            }))
                            .into_any_element()
                    });
                div()
                    .id(("otp-slot", index))
                    .debug_selector(move || format!("otp-slot-{index}"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(38.))
                    .h(px(42.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.press(index, window, cx);
                        }),
                    )
                    .child(content)
            }))
    }
}

impl crate::forms::FormControl for OtpInput {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled == disabled {
            return;
        }
        self.form_disabled = disabled;
        self.disabled = self.owner_disabled || disabled;
        if self.disabled {
            self.commit_mark(cx);
            self.focused = false;
            self.model.blur();
            self.pressed_slot = None;
            self.shift_selection = None;
        }
        cx.notify();
        if disabled {
            crate::text::blur_disabled_control(&self.focus, |control| control.disabled, cx);
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled {
            self.focus.focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.disabled {
            return Vec::new();
        }
        vec![crate::forms::FormValue::Text(self.value().into())]
    }

    fn violations(&self) -> Vec<crate::forms::Violation> {
        use crate::forms::Violation;

        if self.disabled || self.read_only {
            return Vec::new();
        }
        if self.value().is_empty() {
            if self.required {
                return vec![Violation::new("valueMissing", "Enter a verification code")];
            }
        } else if !self.is_complete() {
            return vec![Violation::new(
                "tooShort",
                "Enter the complete verification code",
            )];
        }
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        OtpInput::reset(self, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "editors")))]
mod tests {
    use super::*;
    #[cfg(debug_assertions)]
    use gpui::Modifiers;
    use gpui::TestAppContext;

    #[gpui::test]
    fn inherited_field_disabling_blocks_native_otp_edits(cx: &mut TestAppContext) {
        use crate::forms::{FormControl, FormValue};

        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx).with_required(true)
        });
        cx.update(|window, cx| window.focus_next(cx));
        editor.update(cx, |editor, cx| editor.set_field_disabled(true, cx));
        cx.update(|window, cx| {
            window.focus_next(cx);
            editor.update(cx, |editor, cx| {
                assert!(!editor.focus_handle(cx).is_focused(window));
                assert!(!editor.accepts_text_input(window, cx));
                editor.replace_and_mark_text_in_range(None, "1234", None, window, cx);
                editor.replace_text_in_range(None, "1234", window, cx);
                assert!(!editor.paste("1234", cx));
                assert!(editor.value().is_empty());
                assert!(editor.violations().is_empty());
                assert!(editor.set_value("1234", cx));
                assert!(editor.form_values().is_empty());
                editor.set_field_disabled(false, cx);
                assert_eq!(editor.form_values(), vec![FormValue::Text("1234".into())]);
            });
        });
    }

    #[gpui::test]
    fn otp_form_validates_partial_codes_and_is_a_tab_stop(cx: &mut TestAppContext) {
        use crate::forms::{FormControl, FormValue};

        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx).with_required(true)
        });
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, cx| assert!(editor.read(cx).focus_handle(cx).is_focused(window)));
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.violations()[0].code.as_ref(), "valueMissing");
            assert!(editor.set_value("12", cx));
            assert_eq!(editor.violations()[0].code.as_ref(), "tooShort");
            assert!(editor.set_value("1234", cx));
            assert!(editor.violations().is_empty());
            assert_eq!(editor.form_values(), vec![FormValue::Text("1234".into())]);
            FormControl::reset(editor, cx);
            assert!(editor.value().is_empty());
        });
    }

    #[gpui::test]
    fn keyboard_and_paste_emit_completion_for_changed_full_codes(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Security code", 4, OtpPattern::Digits, window, cx)
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let completed = events.clone();
        let _subscription = cx.update(|window, cx| {
            editor.read(cx).focus_handle(cx).focus(window, cx);
            cx.subscribe(&editor, move |_, event: &OtpCompleted, _| {
                completed.borrow_mut().push(event.0.clone())
            })
        });
        cx.simulate_input("12x34");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "1234");
        cx.simulate_keystrokes("ctrl-a");
        editor.update(cx, |editor, cx| assert!(editor.paste("５６‐٧٨", cx)));
        editor.update(cx, |editor, cx| assert!(!editor.paste("5678", cx)));
        assert_eq!(
            events
                .borrow()
                .iter()
                .map(|event| (event.value.as_str(), event.reason))
                .collect::<Vec<_>>(),
            vec![("1234", OtpEdit::Input), ("5678", OtpEdit::Paste)]
        );
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("TextInput") && tree.contains("Security code") && tree.contains("5678"),
            "{tree}"
        );
    }

    #[gpui::test]
    fn initial_and_programmatic_codes_are_cleaned_before_events(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx).with_value("1a2345")
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let changed = events.clone();
        let completed = events.clone();
        let (_change, _complete) = cx.update(|_, cx| {
            (
                cx.subscribe(&editor, move |_, event: &OtpChanged, _| {
                    changed.borrow_mut().push((event.clone(), false))
                }),
                cx.subscribe(&editor, move |_, event: &OtpCompleted, _| {
                    completed.borrow_mut().push((event.0.clone(), true))
                }),
            )
        });
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.value(), "1234");
            assert!(editor.set_value("56 78", cx));
            editor.select(1..2, cx);
            assert!(!editor.set_value("5678", cx));
            assert_eq!(editor.selection(), 1..2);
        });
        assert_eq!(
            events
                .borrow()
                .iter()
                .map(|(event, complete)| (event.value.as_str(), event.reason, *complete))
                .collect::<Vec<_>>(),
            vec![
                ("5678", OtpEdit::SetValue, false),
                ("5678", OtpEdit::SetValue, true)
            ]
        );
        editor.update(cx, |editor, cx| {
            assert!(editor.reset(cx));
            assert_eq!(editor.value(), "1234");
        });
        assert_eq!(events.borrow().len(), 3);
        assert_eq!(events.borrow()[2].0.reason, OtpEdit::Reset);
    }

    #[gpui::test]
    fn canceled_otp_edits_preserve_the_code_selection_completion_and_history(
        cx: &mut TestAppContext,
    ) {
        let cancel = Rc::new(std::cell::Cell::new(false));
        let veto = cancel.clone();
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx)
                .with_value("12")
                .with_change_handler(move |_| !veto.get())
        });
        let completions = Rc::new(RefCell::new(Vec::new()));
        let seen = completions.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&editor, move |_, event: &OtpCompleted, _| {
                seen.borrow_mut().push(event.0.value.clone());
            })
        });
        editor.update(cx, |editor, cx| {
            editor.select(1..2, cx);
            cancel.set(true);
            assert!(!editor.set_value("", cx));
            assert!(!editor.set_value("5678", cx));
            assert_eq!(editor.value(), "12");
            assert_eq!(editor.selection(), 1..2);
            assert!(editor.undo.is_empty());
            cancel.set(false);
            assert!(editor.set_value("1234", cx));
            assert!(!editor.set_value("1234", cx));
            cancel.set(true);
            editor.history(false, cx);
            assert!(!editor.reset(cx));
            assert_eq!(editor.value(), "1234");
            assert_eq!(editor.undo.len(), 1);
            assert!(editor.redo.is_empty());
            cancel.set(false);
            editor.history(false, cx);
            assert_eq!(editor.value(), "12");
            assert_eq!(editor.selection(), 1..2);
        });
        assert_eq!(&*completions.borrow(), &["1234"]);
    }

    #[gpui::test]
    fn native_otp_clipboard_normalizes_codes_and_rejects_invalid_text(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 6, OtpPattern::Digits, window, cx).with_value("12")
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| {
            editor.select(1..1, cx);
            cx.write_to_clipboard(ClipboardItem::new_string("Your code is 123456".into()));
        });
        cx.simulate_keystrokes("ctrl-v");
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.value(), "12");
            assert_eq!(editor.selection(), 1..2);
            cx.write_to_clipboard(ClipboardItem::new_string("۹۱۳-４８２".into()));
        });
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "913482");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "12");
    }

    #[gpui::test]
    fn native_otp_mark_covers_only_the_normalized_code(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx).with_value("123")
        });
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.select(0..1, cx);
                editor.replace_and_mark_text_in_range(None, "４-５", None, window, cx);
                assert_eq!(editor.value(), "4523");
                assert_eq!(editor.marked_text_range(window, cx), Some(0..2));
                editor.replace_text_in_range(None, "", window, cx);
                assert_eq!(editor.value(), "123");
                assert_eq!(editor.selection(), 0..1);
                assert!(editor.marked_text_range(window, cx).is_none());
                assert!(editor.undo.is_empty());
            })
        });
    }

    #[gpui::test]
    fn native_otp_explicit_range_updates_the_draft_and_normalizes_selection(
        cx: &mut TestAppContext,
    ) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 6, OtpPattern::Digits, window, cx).with_value("123")
        });
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_and_mark_text_in_range(Some(0..1), "４-５", Some(2..2), window, cx);
                assert_eq!(editor.selection(), 1..1);
                editor.replace_and_mark_text_in_range(Some(1..2), "９", None, window, cx);
                assert_eq!(editor.value(), "4923");
                assert_eq!(editor.marked_text_range(window, cx), Some(1..2));
                editor.replace_text_in_range(None, "8", window, cx);
                assert_eq!(editor.value(), "4823");
                editor.history(false, cx);
                assert_eq!(editor.value(), "123");
                assert!(editor.undo.is_empty());
            })
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn slot_pointer_selects_the_slot_to_overwrite(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            OtpInput::new("Code", 4, OtpPattern::Digits, window, cx).with_value("1234")
        });
        let second = cx.debug_bounds("otp-slot-1").unwrap().center();
        cx.simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
        cx.simulate_input("9");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "1934");
        cx.simulate_keystrokes("left backspace");
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 1..1);
        cx.simulate_input("8");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "1834");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "134");
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 1..1);
        cx.simulate_keystrokes("ctrl-shift-z");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "1834");
    }
}
