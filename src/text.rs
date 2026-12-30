//! Upstream: `text` in `@ui-sdk/core`, `packages/core/src/foundation/text/index.ts`.
//!
//! Search, typeahead, editing and input history.
//!
//! ```
//! use gpui_ui_sdk::text::{MatchMode, match_ranges};
//! let matches = match_ranges("Éditer", "e", MatchMode::StartsWith);
//! assert_eq!(matches[0].end, "É".len());
//! ```
//!
//! Native fields own editing and input method state. Offsets are UTF-8 byte
//! indices, and native anchor rectangles use GPUI viewport coordinates.
mod editor;
mod folding;
mod fuzzy;
mod history;
mod locale;
mod matching;
mod typeahead;
pub(crate) mod visual;

pub use editor::*;
pub(crate) use editor::{NativeEditor, Snapshot as EditorSnapshot, text_diff};
pub(crate) use folding::{Folder, fold_text};
pub use fuzzy::fuzzy_score;
pub(crate) use fuzzy::score_folded;
pub(crate) use history::FieldRecall;
pub use history::{HistoryDirection, InputHistory, InputHistoryOptions, create_input_history};
pub use locale::*;
pub use matching::{MatchMode, MatchRange, MatchSegment, match_ranges, match_segments};
pub use typeahead::{Typeahead, create_typeahead, is_typeahead_key, label_of};
pub(crate) use typeahead::{space as js_space, visible_label};

use crate::kernel::{Cause, ChangeDetails, ChangeReason, EventDetails, InputEvent, dispatch};
use crate::platform::ControlTarget;
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyDownEvent,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Role,
    ShapedLine, SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window,
    div, fill, point, prelude::*, px, relative,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug, PartialEq, gpui::Action)]
#[action(no_json, no_register)]
struct SelectInitialText;

pub(crate) fn select_initial_text(window: &mut Window, cx: &mut App) {
    if let Some(focus) = window.focused(cx) {
        focus.dispatch_action(&SelectInitialText, window, cx);
    }
}

/// Folds case and accents for a label comparison and trims surrounding space.
pub(crate) fn normalize(text: &str) -> String {
    fold_text(text).trim().to_owned()
}

/// An editable single-line text field.
pub type TextInput = TextField<false>;

/// The masked editor used by [`crate::password_input::PasswordInputControl`].
///
/// Password fields do not support arrow-key input history.
///
/// ```compile_fail
/// use gpui_ui_sdk::text::PasswordEditor;
///
/// fn configure(editor: &mut PasswordEditor) {
///     editor.set_history(["earlier value"]);
/// }
/// ```
pub type PasswordEditor = TextField<true>;

/// A single-line editor reports visible changes, including composition.
/// A multiline editor reports committed changes after composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextChanged(pub String);

/// Captured before the initiating cause leaves scope. Passwords carry no values.
pub(crate) struct TextRequest(pub crate::agent::RequestedChange);

/// What initiated a change on a native editor.
///
/// The composed [`crate::forms::InputValueChangeReason`] describes a separate
/// value channel. Native editor callbacks can also report arrow-key recall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextChangeReason {
    /// A native edit.
    InputChange,
    /// An arrow key recalled a previous value or restored the draft.
    HistoryKey,
    /// The Clear button or its keyboard shortcut.
    ClearPress,
    /// A form reset.
    Reset,
    /// A value assigned by the caller.
    Imperative,
}

/// An editor can outlive its enclosing form. Resolve the current weak owner
/// and let the editor update finish before validation reads it.
#[derive(Debug)]
pub(crate) struct FormSubmission(
    pub(crate) std::rc::Weak<crate::kernel::PrimitiveInstance<crate::form::FormApi>>,
);

impl FormSubmission {
    pub(crate) fn request(&self, window: &Window, cx: &mut App) {
        if let Some(form) = self.0.upgrade() {
            window.defer(cx, move |window, cx| form.request_submit(window, cx));
        }
    }
}

pub(crate) type TextChangeHandler =
    Box<dyn Fn(&str, &mut ChangeDetails<TextChangeReason, InputEvent>)>;

fn change_reason(reason: TextChangeReason) -> ChangeReason {
    match reason {
        TextChangeReason::InputChange => ChangeReason::InputChange,
        TextChangeReason::HistoryKey => ChangeReason::HistoryKey,
        TextChangeReason::ClearPress => ChangeReason::ClearPress,
        TextChangeReason::Reset => ChangeReason::Reset,
        TextChangeReason::Imperative => ChangeReason::Imperative,
    }
}

pub(crate) fn allows_text_change(
    handler: Option<&TextChangeHandler>,
    value: &str,
    reason: TextChangeReason,
    event: Option<InputEvent>,
) -> bool {
    let Some(handler) = handler else { return true };
    let change = change_reason(reason);
    let source = change.source(event.as_ref().map(InputEvent::source), Cause::current());
    !dispatch(
        value,
        EventDetails {
            reason,
            event,
            source,
        },
        |value, details| handler(value, details),
    )
}

#[derive(Debug, Clone, Default)]
struct Edit {
    text: String,
    anchor: usize,
    caret: usize,
}

impl Edit {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn collapse(&mut self, at: usize) {
        self.anchor = at;
        self.caret = at;
    }
}

#[derive(Debug)]
struct Composition {
    before: Edit,
    range: Range<usize>,
}

/// The shared editor behind [`TextInput`] and [`PasswordEditor`].
pub struct TextField<const PASSWORD: bool> {
    focus: FocusHandle,
    label: SharedString,
    placeholder: SharedString,
    edit: Edit,
    inline_original: Option<Edit>,
    default_value: String,
    composition: Option<Composition>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    recall: FieldRecall,
    pub(crate) form: Option<FormSubmission>,
    geometry: Option<Geometry>,
    popup_expanded: bool,
    editor_edit: (u64, bool),
    inserted: bool,
    scroll: Pixels,
    focused: bool,
    _focus_listeners: [gpui::Subscription; 2],
    dragging: bool,
    revealed: bool,
    controlled: bool,
    value_change: Option<TextChangeHandler>,
    bare: bool,
    disabled: bool,
    form_disabled: bool,
    read_only: bool,
    required: bool,
    described: Option<SharedString>,
    pub(crate) controls: Option<ControlTarget>,
}

impl<const PASSWORD: bool> std::fmt::Debug for TextField<PASSWORD> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if PASSWORD {
            // Everything that holds or derives from the typed text stays out.
            return f
                .debug_struct("PasswordEditor")
                .field("focus", &self.focus)
                .field("label", &self.label)
                .field("placeholder", &self.placeholder)
                .field("revealed", &self.revealed)
                .field("disabled", &self.disabled)
                .field("read_only", &self.read_only)
                .field("required", &self.required)
                .finish_non_exhaustive();
        }
        f.debug_struct("TextField")
            .field("focus", &self.focus)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .field("edit", &self.edit)
            .field("inline_original", &self.inline_original)
            .field("default_value", &self.default_value)
            .field("composition", &self.composition)
            .field("undo", &self.undo)
            .field("redo", &self.redo)
            .field("recall", &self.recall)
            .field("form", &self.form)
            .field("geometry", &self.geometry)
            .field("scroll", &self.scroll)
            .field("focused", &self.focused)
            .field("dragging", &self.dragging)
            .field("revealed", &self.revealed)
            .field("controlled", &self.controlled)
            .field("bare", &self.bare)
            .field("disabled", &self.disabled)
            .field("form_disabled", &self.form_disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("described", &self.described)
            .finish_non_exhaustive()
    }
}

impl<const PASSWORD: bool> TextField<PASSWORD> {
    /// Creates an empty field with the supplied accessible label.
    pub fn new(
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let enter = cx.on_focus(&focus, window, |field, _, cx| {
            field.focused = true;
            crate::text::notify_editor_focus(cx);
        });
        let blur = cx.on_blur(&focus, window, |field, _, cx| {
            field.focused = false;
            field.dragging = false;
            field.finish_composition(cx);
            crate::text::notify_editor_focus(cx);
        });
        Self {
            focus,
            label: label.into(),
            placeholder: "".into(),
            edit: Edit::default(),
            inline_original: None,
            default_value: String::new(),
            composition: None,
            undo: Vec::new(),
            redo: Vec::new(),
            recall: FieldRecall::default(),
            form: None,
            geometry: None,
            popup_expanded: false,
            editor_edit: (0, false),
            inserted: false,
            scroll: px(0.),
            focused: false,
            _focus_listeners: [enter, blur],
            dragging: false,
            revealed: false,
            controlled: false,
            value_change: None,
            bare: false,
            disabled: false,
            form_disabled: false,
            read_only: false,
            required: false,
            described: None,
            controls: None,
        }
    }

    pub(crate) fn accessible_label(&self) -> Option<SharedString> {
        (!self.label.is_empty()).then(|| self.label.clone())
    }

    /// Names the field, as a label around it does.
    pub(crate) fn set_label(&mut self, label: SharedString, cx: &mut Context<Self>) {
        if self.label != label {
            self.label = label;
            cx.notify();
        }
    }

    /// Describes the field instead of its own states, as a part around it does.
    pub(crate) fn set_described(
        &mut self,
        described: Option<SharedString>,
        cx: &mut Context<Self>,
    ) {
        if self.described != described {
            self.described = described;
            cx.notify();
        }
    }

    /// Sets both the initial value and the value restored by a form reset.
    #[must_use]
    pub fn with_default_value(mut self, value: impl AsRef<str>) -> Self {
        self.default_value = single_line(value.as_ref());
        if self.controlled {
            return self;
        }
        self.edit.text = self.default_value.clone();
        self.edit.collapse(self.edit.text.len());
        self
    }

    /// Draws only the text and caret, in the surrounding text color. A headless
    /// part around the field has the styles.
    pub(crate) fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub(crate) fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    pub(crate) fn set_popup_expanded(&mut self, expanded: bool) {
        self.popup_expanded = expanded;
    }

    pub(crate) fn set_tab_stop(&mut self, tab_stop: bool, cx: &mut Context<Self>) {
        if self.focus.tab_stop != tab_stop {
            self.focus = self.focus.clone().tab_stop(tab_stop);
            cx.notify();
        }
    }

    /// Whether the native input method is editing marked text.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    pub(crate) fn caret_at_start(&self) -> bool {
        self.edit.caret == 0 && self.edit.anchor == 0
    }

    pub(crate) fn caret_at_end(&self) -> bool {
        self.edit.caret == self.edit.text.len() && self.edit.anchor == self.edit.caret
    }

    /// Returns the current value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.edit.text
    }

    /// Selects the field's current text.
    pub fn select_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.edit.anchor = 0;
        self.edit.caret = self.edit.text.len();
        self.selection_changed(window, cx);
    }

    /// Replaces the value, moves the caret to the end, and resets edit history.
    pub fn set_value(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        let value = single_line(&value.into());
        if self.committed_value() == value && !self.controlled {
            self.clear_preview(cx);
        }
        self.request_value(&value, TextChangeReason::Imperative, cx);
    }

    /// Installs a synchronous handler for requested value changes.
    pub fn on_value_change(
        &mut self,
        handler: impl Fn(&str, &mut ChangeDetails<TextChangeReason, InputEvent>) + 'static,
    ) {
        self.value_change = Some(Box::new(handler));
    }

    /// Supplies an owner-controlled value, or returns ownership to the field.
    pub fn set_controlled_value(&mut self, value: Option<&str>, cx: &mut Context<Self>) {
        self.controlled = value.is_some();
        if let Some(value) = value {
            let value = single_line(value);
            if self.committed_value() != value {
                self.install_value(value);
                self.geometry = None;
                cx.notify();
            }
        }
    }

    pub(crate) fn committed_value(&self) -> &str {
        if let Some(composition) = &self.composition {
            &composition.before.text
        } else {
            &self.inline_original.as_ref().unwrap_or(&self.edit).text
        }
    }

    fn install_value(&mut self, value: String) {
        self.edit.text = value;
        self.edit.collapse(self.edit.text.len());
        self.inline_original = None;
        self.composition = None;
        self.undo.clear();
        self.redo.clear();
    }

    fn request_value(
        &mut self,
        value: &str,
        reason: TextChangeReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.committed_value() == value {
            if let Some(composition) = self.composition.take() {
                self.edit = composition.before;
                self.geometry = None;
                cx.notify();
            }
            return true;
        }
        if !allows_text_change(self.value_change.as_ref(), value, reason, None) {
            return false;
        }
        Self::emit_request(self.committed_value(), value, change_reason(reason), cx);
        if !self.controlled {
            self.install_value(value.to_owned());
            self.changed(false, cx);
        }
        true
    }

    pub(crate) fn has_preview(&self) -> bool {
        self.inline_original.is_some()
    }

    pub(crate) fn inserted_at_end(&self) -> bool {
        self.inserted && self.caret_at_end()
    }

    pub(crate) fn show_completion(
        &mut self,
        typed: &str,
        value: &str,
        start: usize,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing() {
            return;
        }
        self.inline_original = (typed != value).then(|| Edit {
            text: typed.to_owned(),
            anchor: typed.len(),
            caret: typed.len(),
        });
        self.edit.text = single_line(value);
        self.edit.anchor = start.min(self.edit.text.len());
        self.edit.caret = self.edit.text.len();
        self.geometry = None;
        cx.notify();
    }

    // The owner is replacing the displayed value. Restoring the typed prefix
    // first would send that intermediate text through Input as another edit.
    pub(crate) fn discard_preview(&mut self) {
        self.inline_original = None;
        self.inserted = false;
    }

    pub(crate) fn clear_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(original) = self.inline_original.take() {
            self.inserted = false;
            self.edit = original;
            self.geometry = None;
            cx.notify();
        }
    }

    pub(crate) fn accept_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(original) = self.inline_original.take() {
            if self.accepts_input(&original.text, &self.edit.text, cx) {
                self.push_undo(original);
                self.edit.collapse(self.edit.text.len());
                self.changed(true, cx);
            } else {
                self.edit = original;
                self.geometry = None;
                cx.notify();
            }
        }
    }

    /// Sets the hint shown while the field is empty.
    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = text.into();
        cx.notify();
    }

    pub(crate) fn placeholder(&self) -> &str {
        &self.placeholder
    }

    /// Prevents focus and editing while disabled.
    pub(crate) fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.dragging = false;
        self.finish_composition(cx);
        cx.notify();
    }

    /// Prevents editing while allowing selection.
    pub(crate) fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        if self.read_only == read_only {
            return;
        }
        self.read_only = read_only;
        self.finish_composition(cx);
        cx.notify();
    }

    pub(crate) fn set_required(&mut self, required: bool, cx: &mut Context<Self>) {
        if self.required != required {
            self.required = required;
            cx.notify();
        }
    }

    fn changed(&mut self, user: bool, cx: &mut Context<Self>) {
        self.note_editor_edit(user);
        self.geometry = None;
        cx.emit(TextChanged(self.edit.text.clone()));
        cx.notify();
    }

    pub(crate) fn user_edit(&self) -> bool {
        self.editor_edit.1
    }

    pub(crate) fn edit_revision(&self) -> u64 {
        self.editor_edit.0
    }

    fn note_editor_edit(&mut self, user: bool) {
        self.inserted = false;
        self.editor_edit = (self.editor_edit.0.wrapping_add(1), user);
    }

    pub(crate) fn disabled(&self) -> bool {
        self.disabled || self.form_disabled
    }

    pub(crate) fn editable(&self) -> bool {
        !self.disabled() && !self.read_only
    }

    fn masked(&self) -> bool {
        PASSWORD && !self.revealed
    }

    fn emit_request(previous: &str, value: &str, reason: ChangeReason, cx: &mut Context<Self>) {
        if previous == value {
            return;
        }
        let display = |text: &str| {
            if PASSWORD {
                serde_json::Value::Null
            } else {
                text.into()
            }
        };
        let input = Cause::current().source.unwrap_or(
            if matches!(reason, ChangeReason::InputChange | ChangeReason::HistoryKey) {
                crate::kernel::ChangeSource::Keyboard
            } else {
                crate::kernel::ChangeSource::Programmatic
            },
        );
        cx.emit(TextRequest(crate::agent::RequestedChange {
            mode: None,
            key: "value",
            previous: display(previous),
            value: display(value),
            reason,
            input,
            thumb: None,
        }));
    }

    fn push_undo(&mut self, edit: Edit) {
        const LIMIT: usize = 100;
        if self.undo.len() == LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(edit);
        self.redo.clear();
    }

    fn accepts_input(&self, previous: &str, value: &str, cx: &mut Context<Self>) -> bool {
        if !allows_text_change(
            self.value_change.as_ref(),
            value,
            TextChangeReason::InputChange,
            None,
        ) {
            return false;
        }
        Self::emit_request(previous, value, ChangeReason::InputChange, cx);
        !self.controlled
    }

    fn finish_composition(&mut self, cx: &mut Context<Self>) {
        if let Some(composition) = self.composition.take()
            && composition.before.text != self.edit.text
        {
            if self.accepts_input(&composition.before.text, &self.edit.text, cx) {
                self.push_undo(composition.before);
                self.note_editor_edit(true);
                if self.value_change.is_some() {
                    self.changed(true, cx);
                }
            } else {
                self.edit = composition.before;
                self.geometry = None;
            }
            cx.notify();
        }
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        marked_selection: Option<Range<usize>>,
        user: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() {
            return;
        }
        let text = single_line(text);
        if marked_selection.is_none() || text.is_empty() {
            let mut proposed = self.edit.text.clone();
            proposed.replace_range(range.clone(), &text);
            if proposed != self.committed_value()
                && !self.accepts_input(self.committed_value(), &proposed, cx)
            {
                if let Some(composition) = self.composition.take() {
                    self.edit = composition.before;
                    self.geometry = None;
                    window.notify_text_input_changed(&self.focus);
                    cx.notify();
                }
                return;
            }
        }
        let before = self
            .inline_original
            .take()
            .unwrap_or_else(|| self.edit.clone());
        let composition = self.composition.take();
        self.edit.text.replace_range(range.clone(), &text);
        self.note_editor_edit(user);
        let changed = if self.value_change.is_some() {
            composition
                .as_ref()
                .map_or(&before, |state| &state.before)
                .text
                != self.edit.text
        } else {
            before.text != self.edit.text
        };
        let end = range.start + text.len();
        if let Some(selection) = marked_selection.filter(|_| !text.is_empty()) {
            self.edit.anchor = range.start + from_utf16(&text, selection.start);
            self.edit.caret = range.start + from_utf16(&text, selection.end);
            self.composition = Some(Composition {
                before: composition.map_or_else(|| before.clone(), |state| state.before),
                range: range.start..end,
            });
        } else {
            self.edit.collapse(end);
            let initial = composition.map_or_else(|| before.clone(), |state| state.before);
            if initial.text != self.edit.text {
                self.push_undo(initial);
            }
        }
        window.notify_text_input_changed(&self.focus);
        if changed
            && (self.composition.is_none() || (!self.controlled && self.value_change.is_none()))
        {
            self.changed(user, cx);
        } else {
            self.geometry = None;
            cx.notify();
        }
        self.inserted = user && !text.is_empty() && self.composition.is_none();
    }

    fn selection_changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn select_initial_text(
        &mut self,
        _: &SelectInitialText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.propagate();
        if self.focus.is_focused(window)
            && !self.disabled()
            && !self.popup_expanded
            && !self.edit.text.is_empty()
        {
            self.select_all(window, cx);
        }
    }

    fn move_caret(&mut self, at: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.finish_composition(cx);
        if let Some(original) = self.inline_original.take() {
            if self.accepts_input(&original.text, &self.edit.text, cx) {
                self.push_undo(original);
                self.changed(true, cx);
            } else {
                self.edit = original;
                self.geometry = None;
            }
        }
        let mut at = at.min(self.edit.text.len());
        while !self.edit.text.is_char_boundary(at) {
            at -= 1;
        }
        self.edit.caret = at;
        if !extend {
            self.edit.anchor = at;
        }
        self.selection_changed(window, cx);
    }

    fn boundary(&self, backward: bool, word: bool) -> usize {
        let text = self.value();
        let caret = self.edit.caret;
        if word {
            return visual::word_boundary(text, caret, !backward);
        }
        if backward {
            text.grapheme_indices(true)
                .rev()
                .find_map(|(i, _)| (i < caret).then_some(i))
                .unwrap_or(0)
        } else {
            text.grapheme_indices(true)
                .find_map(|(i, _)| (i > caret).then_some(i))
                .unwrap_or(text.len())
        }
    }

    pub(crate) fn set_history_enabled(&mut self, enabled: bool) {
        self.recall.suspend(!enabled);
    }

    pub(crate) fn reset_recall(&mut self) {
        self.recall.reset();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled() || !self.focus.is_focused(window) || window.default_prevented() {
            return;
        }
        if self.is_composing() {
            // Accepting or dismissing a candidate must not submit or close a parent dialog.
            if matches!(event.keystroke.key.as_str(), "enter" | "escape")
                && event.keystroke.modifiers == gpui::Modifiers::default()
            {
                cx.stop_propagation();
            }
            return;
        }
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        let apple = crate::platform::is_apple(cx);
        let command = if apple {
            modifiers.platform
        } else {
            modifiers.control
        };
        let word = if apple {
            modifiers.alt
        } else {
            modifiers.control
        };
        let selection = self.edit.selection();

        match (stroke.key.as_str(), command && !modifiers.alt) {
            ("up" | "down", _) if !PASSWORD && !self.popup_expanded && self.editable() => {
                let Some(direction) = FieldRecall::direction(stroke) else {
                    return;
                };
                let current = self.inline_original.as_ref().unwrap_or(&self.edit);
                let Ok(Some(value)) =
                    self.recall
                        .step(direction, &current.text, event, self.value_change.as_ref())
                else {
                    return;
                };
                Self::emit_request(&current.text, &value, ChangeReason::HistoryKey, cx);
                if !self.controlled {
                    let previous = self
                        .inline_original
                        .take()
                        .unwrap_or_else(|| self.edit.clone());
                    self.edit.text = value;
                    self.geometry = None;
                    self.edit.collapse(self.edit.text.len());
                    if previous.text != self.edit.text {
                        self.push_undo(previous);
                        self.changed(true, cx);
                    }
                    window.notify_text_input_changed(&self.focus);
                    self.selection_changed(window, cx);
                }
            }
            ("a", true) => {
                self.edit.anchor = 0;
                self.move_caret(self.value().len(), true, window, cx);
            }
            ("c" | "x", true) => {
                if !self.masked() && !selection.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.value()[selection.clone()].to_owned(),
                    ));
                    if stroke.key == "x" {
                        self.replace(selection, "", None, true, window, cx);
                    }
                }
            }
            ("v", true) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.replace_text_in_range(None, &text, window, cx);
                }
            }
            ("z" | "y", true) => {
                if self.editable() {
                    self.finish_composition(cx);
                    self.clear_preview(cx);
                    let redo = stroke.key == "y" || modifiers.shift;
                    let target = if redo { &self.redo } else { &self.undo }.last();
                    if target
                        .is_some_and(|target| self.accepts_input(&self.edit.text, &target.text, cx))
                    {
                        let (from, to) = if redo {
                            (&mut self.redo, &mut self.undo)
                        } else {
                            (&mut self.undo, &mut self.redo)
                        };
                        let previous = from.pop().unwrap();
                        to.push(std::mem::replace(&mut self.edit, previous));
                        window.notify_text_input_changed(&self.focus);
                        self.changed(true, cx);
                    }
                }
            }
            ("left" | "right" | "home" | "end", _) => {
                let backward = matches!(stroke.key.as_str(), "left" | "home");
                let line_edge = matches!(stroke.key.as_str(), "home" | "end") || modifiers.platform;
                let at = if line_edge {
                    if backward { 0 } else { self.value().len() }
                } else if word && !self.masked() {
                    visual::word_arrow(self.value(), self.edit.caret, !backward)
                } else if !modifiers.shift && !selection.is_empty() {
                    let reversed = self
                        .geometry
                        .as_ref()
                        .and_then(|g| g.visual.as_ref())
                        .is_some_and(|line| line.reversed(selection.clone()));
                    if backward != reversed {
                        selection.start
                    } else {
                        selection.end
                    }
                } else if !word
                    && let Some(visual) = self.geometry.as_ref().and_then(|g| g.visual.as_ref())
                {
                    visual
                        .step(self.edit.caret, !backward)
                        .unwrap_or(self.edit.caret)
                } else {
                    self.boundary(backward, word)
                };
                self.move_caret(at, modifiers.shift, window, cx);
            }
            ("backspace" | "delete", _) => {
                if self.editable() {
                    let range = if selection.is_empty() {
                        let other = self.boundary(stroke.key == "backspace", word);
                        other.min(self.edit.caret)..other.max(self.edit.caret)
                    } else {
                        selection
                    };
                    if !range.is_empty() {
                        self.replace(range, "", None, true, window, cx);
                    }
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled() {
            return;
        }
        self.focus.focus(window, cx);
        window.prevent_default();
        if self.editable() {
            window.request_virtual_keyboard();
        }
        if let Some(at) = self
            .geometry
            .as_ref()
            .map(|geometry| geometry.index(event.position))
        {
            self.dragging = true;
            if event.click_count >= 3 {
                self.edit.anchor = 0;
                self.move_caret(self.value().len(), true, window, cx);
            } else if event.click_count == 2
                && let Some((start, end)) = self
                    .value()
                    .split_word_bound_indices()
                    .find(|(start, word)| (*start..*start + word.len()).contains(&at))
                    .map(|(start, word)| (start, start + word.len()))
            {
                self.edit.anchor = start;
                self.move_caret(end, true, window, cx);
            } else {
                self.move_caret(at, event.modifiers.shift, window, cx);
            }
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dragging
            && event.pressed_button == Some(MouseButton::Left)
            && let Some(geometry) = self.geometry.as_ref()
        {
            self.move_caret(geometry.index(event.position), true, window, cx);
        }
    }

    fn utf16_range(&self, range: Range<usize>) -> Range<usize> {
        self.value()[..range.start].encode_utf16().count()
            ..self.value()[..range.end].encode_utf16().count()
    }

    fn byte_range(&self, range: Range<usize>) -> Range<usize> {
        from_utf16(self.value(), range.start)..from_utf16(self.value(), range.end.max(range.start))
    }

    fn replacement_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| self.byte_range(range))
            .or_else(|| self.composition.as_ref().map(|state| state.range.clone()))
            .unwrap_or_else(|| self.edit.selection())
    }
}

impl TextInput {
    /// Sets earlier values, oldest first. A changed list starts a new browsing session.
    pub fn set_history(&mut self, entries: impl IntoIterator<Item = impl AsRef<str>>) {
        self.recall.set_entries(
            entries
                .into_iter()
                .map(|entry| single_line(entry.as_ref()))
                .collect(),
        );
    }
}

impl PasswordEditor {
    /// Reports whether the password is currently visible.
    #[must_use]
    pub fn is_revealed(&self) -> bool {
        self.revealed
    }

    /// Shows or hides the password without changing its value or selection.
    pub(crate) fn set_revealed(&mut self, revealed: bool, cx: &mut Context<Self>) {
        self.apply_visibility(revealed, cx);
    }
}

impl<const PASSWORD: bool> TextField<PASSWORD> {
    fn apply_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.revealed != visible {
            self.revealed = visible;
            self.geometry = None;
            cx.notify();
        }
    }
}

fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut count = 0;
    for (index, ch) in text.char_indices() {
        if count + ch.len_utf16() > offset {
            return index;
        }
        count += ch.len_utf16();
    }
    text.len()
}

impl<const PASSWORD: bool> EventEmitter<TextChanged> for TextField<PASSWORD> {}
impl<const PASSWORD: bool> EventEmitter<TextRequest> for TextField<PASSWORD> {}

impl<const PASSWORD: bool> Focusable for TextField<PASSWORD> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl<const PASSWORD: bool> EntityInputHandler for TextField<PASSWORD> {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.byte_range(range);
        *actual = Some(self.utf16_range(range.clone()));
        let text = &self.value()[range];
        Some(if self.masked() {
            "•".repeat(text.encode_utf16().count())
        } else {
            text.to_owned()
        })
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        (!self.disabled() || ignore_disabled_input).then(|| UTF16Selection {
            range: self.utf16_range(self.edit.selection()),
            reversed: self.edit.caret < self.edit.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled() {
            return;
        }
        let range = self.byte_range(range);
        self.edit.anchor = range.start;
        self.edit.caret = range.end;
        self.selection_changed(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.value().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|state| self.utf16_range(state.range.clone()))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_composition(cx);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(text, "\r" | "\n" | "\r\n") {
            self.replace(self.replacement_range(range), text, None, true, window, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = text.encode_utf16().count();
        self.replace(
            self.replacement_range(range),
            text,
            Some(selected.unwrap_or(end..end)),
            true,
            window,
            cx,
        );
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let geometry = self.geometry.as_ref()?;
        let range = self.byte_range(range);
        geometry.rectangles(range).into_iter().next()
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.geometry.as_ref().map_or_else(Vec::new, |geometry| {
            geometry.rectangles(self.byte_range(range))
        })
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let geometry = self.geometry.as_ref()?;
        geometry.bounds.localize(&point)?;
        Some(self.utf16_range(0..geometry.index(point)).end)
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.editable()
    }
}

#[derive(Debug)]
struct Geometry {
    // The text color, which GPUI no longer has when it paints a deferred element.
    ink: gpui::Hsla,
    line: ShapedLine,
    visual: Option<visual::VisualLine>,
    bounds: Bounds<Pixels>,
    origin_x: Pixels,
    scroll: Pixels,
    boundaries_including_end: Vec<usize>,
    masked: bool,
}

impl Geometry {
    fn display_index(&self, offset: usize) -> usize {
        if self.masked {
            self.boundaries_including_end
                .partition_point(|&index| index < offset)
                * '•'.len_utf8()
        } else {
            offset
        }
    }

    fn x(&self, offset: usize) -> Pixels {
        self.origin_x
            + self.visual.as_ref().map_or_else(
                || self.line.x_for_index(self.display_index(offset)),
                |line| line.x(offset),
            )
    }

    fn rectangle(&self, range: Range<usize>) -> Bounds<Pixels> {
        let a = self.x(range.start);
        let b = self.x(range.end);
        Bounds::from_corners(
            point(a.min(b), self.bounds.top()),
            point(a.max(b), self.bounds.bottom()),
        )
    }

    fn rectangles(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        if !range.is_empty()
            && let Some(visual) = &self.visual
        {
            let x = self.origin_x;
            return visual
                .spans(range)
                .into_iter()
                .map(|span| {
                    Bounds::from_corners(
                        point(x + span.start, self.bounds.top()),
                        point(x + span.end, self.bounds.bottom()),
                    )
                })
                .collect();
        }
        vec![self.rectangle(range)]
    }

    fn index(&self, point: Point<Pixels>) -> usize {
        let local_x = point.x - self.origin_x;
        if let Some(visual) = &self.visual {
            return visual.hit(local_x);
        }
        let index = self.line.closest_index_for_x(local_x);
        if self.masked {
            self.boundaries_including_end
                [(index / '•'.len_utf8()).min(self.boundaries_including_end.len() - 1)]
        } else {
            let upper = self
                .boundaries_including_end
                .partition_point(|&boundary| boundary < index)
                .min(self.boundaries_including_end.len() - 1);
            let before = self.boundaries_including_end[upper.saturating_sub(1)];
            let after = self.boundaries_including_end[upper];
            let before_x = self.line.x_for_index(before);
            let after_x = self.line.x_for_index(after);
            if (local_x - before_x).abs() < (local_x - after_x).abs() {
                before
            } else {
                after
            }
        }
    }
}

struct TextElement<const PASSWORD: bool>(Entity<TextField<PASSWORD>>);

impl<const PASSWORD: bool> Element for TextElement<PASSWORD> {
    type RequestLayoutState = ();
    type PrepaintState = Option<Geometry>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Geometry> {
        window.with_global_id(
            ("editor-focus-hit", self.0.entity_id()).into(),
            |id, window| {
                crate::parts::track_focus_hit(id, bounds, window, cx);
            },
        );
        let input = self.0.read(cx);
        let style = window.text_style();
        let boundaries_including_end: Vec<_> = input
            .value()
            .grapheme_indices(true)
            .map(|(index, _)| index)
            .chain(std::iter::once(input.value().len()))
            .collect();
        let masked = input.masked();
        let empty = input.value().is_empty();
        let display: SharedString = if empty {
            input.placeholder.clone()
        } else if masked {
            "•".repeat(boundaries_including_end.len() - 1).into()
        } else {
            input.value().to_owned().into()
        };
        let run = TextRun {
            len: display.len(),
            color: if empty {
                style.color.opacity(0.5)
            } else {
                style.color
            },
            font: style.font(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let to_display = |offset| {
            if masked {
                boundaries_including_end.partition_point(|&index| index < offset) * '•'.len_utf8()
            } else {
                offset
            }
        };
        let runs = if let Some(state) = &input.composition {
            let start = to_display(state.range.start);
            let end = to_display(state.range.end);
            [
                TextRun {
                    len: start,
                    ..run.clone()
                },
                TextRun {
                    len: end - start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display.len() - end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };
        let line = window.text_system().shape_line(
            display,
            style.font_size.to_pixels(window.rem_size()),
            &runs,
            None,
        );
        let width = (bounds.size.width - px(2.)).max(px(0.));
        let visual = if masked || empty {
            None
        } else {
            visual::VisualParagraph::new(input.value(), &line.runs)
                .and_then(|paragraph| paragraph.line(0..input.value().len(), line.width))
        };
        let caret = visual.as_ref().map_or_else(
            || line.x_for_index(to_display(input.edit.caret)),
            |line| line.x(input.edit.caret),
        );
        let scroll = if empty {
            px(0.)
        } else {
            input
                .scroll
                .clamp((caret - width).max(px(0.)), caret)
                .min((line.width - width).max(px(0.)))
        };
        let spare = (width - line.width).max(px(0.));
        let offset = match style.text_align {
            TextAlign::Left => px(0.),
            TextAlign::Center => spare / 2.,
            TextAlign::Right => spare,
        };
        Some(Geometry {
            ink: style.color,
            origin_x: bounds.left() + offset - scroll,
            visual,
            line,
            bounds,
            scroll,
            boundaries_including_end,
            masked,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        state: &mut Option<Geometry>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let geometry = state.take().expect("text was shaped during prepaint");
        if self.0.read(cx).focus.tab_stop && !self.0.read(cx).disabled() {
            crate::parts::paint_tab_stop(window, cx);
        }
        let input = self.0.read(cx);
        let accent = geometry.ink;
        let focus = input.focus.clone();
        if !input.disabled() {
            window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
            let entity = self.0.downgrade();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    let _ = entity.update(cx, |field, cx| field.mouse_move(event, window, cx));
                }
            });
            let entity = self.0.downgrade();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase.capture() && event.button == MouseButton::Left {
                    let _ = entity.update(cx, |field, _| field.dragging = false);
                }
            });
        }
        let selection = input.edit.selection();
        let caret = input.edit.caret;
        let focused = focus.is_focused(window) && !input.disabled();
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if focused && !selection.is_empty() {
                for rect in geometry.rectangles(selection.clone()) {
                    window.paint_quad(fill(rect, accent.opacity(0.3)));
                }
            }
            let _ = geometry.line.paint(
                point(geometry.origin_x, bounds.top()),
                bounds.size.height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
            if focused && selection.is_empty() {
                let mut cursor = geometry.rectangle(caret..caret);
                cursor.size.width = px(1.5);
                window.paint_quad(fill(cursor, accent));
            }
        });
        self.0.update(cx, |input, _| {
            input.scroll = geometry.scroll;
            input.geometry = Some(geometry);
        });
    }
}

impl<const PASSWORD: bool> Render for TextField<PASSWORD> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (disabled, read_only, required) = (self.disabled(), self.read_only, self.required);
        if disabled && self.focus.is_focused(window) {
            window.blur(cx);
        }
        let controls = self.controls.clone();
        let mut editor = div()
            .id("text-editor")
            .a11y_synthetic_children(move |builder| {
                let node = builder.parent_node();
                if let Some(controls) = &controls {
                    controls.link(node);
                }
                if disabled {
                    node.set_disabled();
                }
                if read_only {
                    node.set_read_only();
                }
                if required {
                    node.set_required();
                }
            })
            .flex_1()
            .min_w_0()
            .role(if self.masked() {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .when_some(self.accessible_label(), |input, label| {
                input.aria_label(label)
            })
            .aria_placeholder(self.placeholder.clone())
            .when(!self.masked(), |editor| {
                editor.aria_value(self.value().to_owned())
            })
            .child(TextElement(cx.entity()))
            .when(!self.disabled(), |editor| {
                editor
                    .track_focus(&self.focus)
                    .cursor(CursorStyle::IBeam)
                    .on_action(cx.listener(Self::select_initial_text))
                    .on_key_down(cx.listener(Self::key_down))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            });
        if self.bare && self.described.is_some() {
            editor = editor.aria_description(self.described.clone().unwrap_or_default());
        } else if self.disabled() {
            editor = editor.aria_description("Unavailable");
        } else if self.read_only {
            editor = editor.aria_description("Read only");
        }

        if self.bare {
            return editor.w_full().into_any_element();
        }

        div()
            .flex()
            .w_full()
            .items_center()
            .child(editor)
            .into_any_element()
    }
}

impl crate::agent::Control for TextInput {
    fn observe_requests(
        view: &Entity<Self>,
        mut notify: impl FnMut(crate::agent::RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<gpui::Subscription> {
        Some(cx.subscribe(view, move |_, event: &TextRequest, cx| {
            notify(event.0.clone(), cx)
        }))
    }

    fn name(&self) -> (&str, &str) {
        ("input", &self.label)
    }
    fn inspect(&self) -> crate::agent::State {
        let value = self.committed_value();
        let mut state = crate::agent::State::writable(value);
        if value.is_empty() && !self.placeholder.is_empty() {
            state.properties.insert(
                "placeholder".into(),
                serde_json::Value::String(self.placeholder.to_string()),
            );
        }
        state
            .properties
            .insert("disabled".into(), (!self.editable()).into());
        state
            .properties
            .insert("readOnly".into(), self.read_only.into());
        state
            .properties
            .insert("required".into(), self.required.into());
        if self.editable() {
            state.actions.push("clear");
        } else {
            state.actions.clear();
        }
        state.editing = self.composition.is_some();
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (value, reason) = match (action, args) {
            ("setValue", [serde_json::Value::String(value)]) if self.editable() => {
                (single_line(value), TextChangeReason::Imperative)
            }
            ("clear", []) if self.editable() => (String::new(), TextChangeReason::ClearPress),
            _ => return Err("Expected an action supported by the editable input".into()),
        };
        if value != self.committed_value()
            && !self.request_value(&value, reason, cx)
            && action == "clear"
        {
            return Err("Text change canceled".into());
        }
        Ok(())
    }
}
pub(crate) fn blur_disabled_control<C: 'static>(
    focus: &FocusHandle,
    disabled: fn(&C) -> bool,
    cx: &mut Context<C>,
) {
    let control = cx.weak_entity();
    let focus = focus.clone();
    cx.defer(move |cx| {
        if !control
            .upgrade()
            .is_some_and(|control| disabled(control.read(cx)))
        {
            return;
        }
        for handle in cx.windows() {
            let _ = handle.update(cx, |_, window, cx| {
                if focus.is_focused(window) {
                    window.blur(cx);
                }
            });
        }
    });
}

#[cfg(test)]
impl<const PASSWORD: bool> crate::forms::FormControl for TextField<PASSWORD> {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled == disabled {
            return;
        }
        self.form_disabled = disabled;
        self.dragging = false;
        self.finish_composition(cx);
        cx.notify();
        if disabled {
            blur_disabled_control(&self.focus, Self::disabled, cx);
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.focus.focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.disabled() {
            vec![]
        } else {
            vec![crate::forms::FormValue::Text(
                self.value().to_owned().into(),
            )]
        }
    }
    fn violations(&self) -> Vec<crate::forms::Violation> {
        if !self.editable() {
            return vec![];
        }
        if self.required && self.value().is_empty() {
            vec![crate::forms::Violation::new(
                "valueMissing",
                "A value is required",
            )]
        } else {
            vec![]
        }
    }
    fn on_disabled_submit(&mut self, cx: &mut Context<Self>) {
        self.on_submit(cx);
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        if PASSWORD && self.revealed {
            self.apply_visibility(false, cx);
        }
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        if PASSWORD {
            self.apply_visibility(false, cx);
        }
        let default = self.default_value.clone();
        if !self.request_value(&default, TextChangeReason::Reset, cx) || self.controlled {
            return;
        }
        self.recall.reset();
        if let Some(composition) = self.composition.take() {
            self.edit = composition.before;
            self.geometry = None;
        }
        self.undo.clear();
        self.redo.clear();
        self.clear_preview(cx);
        self.edit.collapse(self.edit.text.len());
        cx.notify();
    }
}
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use gpui::{Modifiers, TestAppContext};

    use super::*;

    #[gpui::test]
    fn single_line_alignment_moves_the_selection_caret_and_hit_target_together(
        cx: &mut TestAppContext,
    ) {
        struct Page(Entity<TextInput>, TextAlign);
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(240.)).text_align(self.1).child(self.0.clone())
            }
        }

        let (view, cx) = cx.add_window_view(|window, cx| {
            Page(
                cx.new(|cx| TextInput::new("Amount", window, cx).with_default_value("1234")),
                TextAlign::Left,
            )
        });
        for (align, fraction) in [
            (TextAlign::Right, 1.),
            (TextAlign::Center, 0.5),
            (TextAlign::Left, 0.),
        ] {
            view.update(cx, |view, cx| {
                view.1 = align;
                cx.notify();
            });
            crate::testing::settle(cx);
            view.read_with(cx, |view, cx| {
                let geometry = view.0.read(cx).geometry.as_ref().unwrap();
                let left = geometry.bounds.left()
                    + (geometry.bounds.size.width - px(2.) - geometry.line.width) * fraction;
                assert_eq!(geometry.rectangle(0..0).left(), left);
                let selection = geometry.rectangles(0..4);
                assert_eq!(selection[0].left(), left);
                let x = left + geometry.line.x_for_index(2);
                assert_eq!(geometry.index(point(x, geometry.bounds.top())), 2);
            });
        }
    }

    #[gpui::test]
    fn plain_arrows_collapse_single_line_selections_at_the_visual_edge(cx: &mut TestAppContext) {
        for (text, selection, left, right) in [
            ("אב", 0..2, 4, 0),
            ("aאבגz", 2..3, 5, 3),
            ("aאבגz", 1..4, 1, 7),
            ("ab", 0..2, 0, 2),
        ] {
            let (field, cx) = cx.add_window_view(|window, cx| {
                let input = TextInput::new("Title", window, cx).with_default_value(text);
                input.focus.focus(window, cx);
                input
            });
            for (key, expected) in [("left", left), ("right", right)] {
                field.update_in(cx, |field, window, cx| {
                    field.set_selected_text_range(selection.clone(), window, cx);
                });
                crate::testing::settle(cx);
                cx.simulate_keystrokes(key);
                field.read_with(cx, |field, _| {
                    assert_eq!(field.edit.selection(), expected..expected, "{text} {key}");
                    let geometry = field.geometry.as_ref().unwrap();
                    assert!(geometry.x(left) < geometry.x(right));
                });
            }
        }
    }

    #[gpui::test]
    fn single_line_visual_movement_preserves_graphemes_in_both_directions(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|window, cx| {
            let input = TextInput::new("Title", window, cx).with_default_value("aאבגz");
            input.focus.focus(window, cx);
            input
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("home right right");
        field.read_with(cx, |field, _| {
            assert_eq!(field.edit.caret, 5);
            let geometry = field.geometry.as_ref().unwrap();
            assert_eq!(
                geometry.index(point(geometry.x(5), geometry.bounds.center().y)),
                5
            );
        });
        cx.simulate_keystrokes("right shift-left");
        field.read_with(cx, |field, _| {
            assert_eq!(field.edit.selection(), 3..5);
        });
    }

    #[gpui::test]
    fn password_debug_output_leaves_out_the_value(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            PasswordEditor::new("Password", window, cx).with_default_value("hunter2")
        });
        view.update(cx, |input, _| {
            let printed = format!("{input:?}");
            assert!(printed.starts_with("PasswordEditor"), "{printed}");
            assert!(!printed.contains("hunter2"), "{printed}");
        });
    }

    #[gpui::test]
    fn input_agent_queries_placeholder_and_clears_by_label(cx: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };

        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut input = TextInput::new("Website", window, cx);
            input.set_placeholder("Name or email", cx);
            input.focus.focus(window, cx);
            input
        });
        let agent = cx.update(|_, cx| {
            cx.new(|cx| {
                let mut agent = Agent::new(16);
                agent.track(&view, Access::Interactive, cx);
                agent
            })
        });
        let snapshot = |cx: &mut gpui::VisualTestContext| {
            agent.read_with(cx, |agent, cx| {
                let mut components = agent.snapshot(cx);
                assert_eq!(components.len(), 1);
                components.pop().unwrap()
            })
        };
        assert_eq!(
            snapshot(cx).state.properties["placeholder"],
            "Name or email"
        );
        cx.simulate_input("example.com");
        let field = snapshot(cx);
        assert_eq!(field.component, "input");
        assert_eq!(field.label, "Website");
        assert_eq!(field.state.actions, ["setValue", "clear"]);
        assert!(!field.state.properties.contains_key("placeholder"));

        let clear = AgentStep {
            r#ref: "Website".into(),
            action: "clear".into(),
            args: vec![],
        };
        view.update(cx, |field, cx| {
            field.set_controlled_value(Some("example.com"), cx)
        });
        agent.update(cx, |agent, cx| {
            assert!(agent.act(std::slice::from_ref(&clear), cx).is_err());
        });
        assert_eq!(snapshot(cx).state.value, "example.com");
        view.update(cx, |field, cx| field.set_controlled_value(None, cx));
        agent.update(cx, |agent, cx| {
            assert!(agent.act(&[clear], cx).is_ok());
        });
        assert_eq!(snapshot(cx).state.value, "");
    }

    #[gpui::test]
    fn fieldcontrol_value_requests_precede_controlled_updates(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = TextInput::new("Name", window, cx).with_default_value("Ada");
            let requests = requests.clone();
            field.on_value_change(move |value, details| {
                requests
                    .borrow_mut()
                    .push((value.to_owned(), details.reason));
                if value.is_empty() {
                    details.cancel();
                }
            });
            field.focus.focus(window, cx);
            field
        });
        view.update(cx, |field, cx| {
            field.set_value("Grace", cx);
            assert_eq!(field.value(), "Grace");
            field.set_value("", cx);
            assert_eq!(field.value(), "Grace");
            field.set_controlled_value(Some("Ada"), cx);
            field.set_value("Grace", cx);
            assert_eq!(field.value(), "Ada");
        });
        cx.simulate_input("!");
        assert_eq!(
            view.read_with(cx, |field, _| field.value().to_owned()),
            "Ada"
        );
        view.update(cx, |field, cx| {
            field.set_controlled_value(Some(""), cx);
            assert_eq!(field.value(), "");
        });
        assert_eq!(
            *requests.borrow(),
            [
                ("Grace".into(), TextChangeReason::Imperative),
                ("".into(), TextChangeReason::Imperative),
                ("Grace".into(), TextChangeReason::Imperative),
                ("Ada!".into(), TextChangeReason::InputChange),
            ],
        );
    }

    #[gpui::test]
    fn handles_typing_clipboard_and_undo(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| TextInput::new("Search", window, cx));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        view.update(cx, |input, cx| input.set_value("a👩‍👩‍👧‍👦b", cx));

        cx.simulate_keystrokes("left backspace x");
        assert_eq!(
            view.read_with(cx, |input, _| input.value().to_owned()),
            "axb"
        );

        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        cx.simulate_keystrokes(&format!("{modifier}-z {modifier}-z"));
        assert_eq!(
            view.read_with(cx, |input, _| input.value().to_owned()),
            "a👩‍👩‍👧‍👦b"
        );
        cx.simulate_keystrokes(&format!("{modifier}-shift-z {modifier}-shift-z"));
        assert_eq!(
            view.read_with(cx, |input, _| input.value().to_owned()),
            "axb"
        );

        cx.simulate_keystrokes(&format!("{modifier}-a {modifier}-c {modifier}-x"));
        assert_eq!(view.read_with(cx, |input, _| input.value().to_owned()), "");
        cx.simulate_keystrokes(&format!("{modifier}-v"));
        assert_eq!(
            view.read_with(cx, |input, _| input.value().to_owned()),
            "axb"
        );
    }

    #[gpui::test]
    fn history_recalls_entries_and_restores_the_draft(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = TextInput::new("Search", window, cx);
            field.set_history(["one", "two"]);
            field.focus.focus(window, cx);
            field
        });
        let read = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |field, _| field.value().to_owned())
        };
        cx.simulate_input("draft");
        for (key, expected) in [
            ("up", "two"),
            ("up", "one"),
            ("up", "one"),
            ("down", "two"),
            ("down", "draft"),
            ("down", "draft"),
        ] {
            cx.simulate_keystrokes(key);
            assert_eq!(read(cx), expected);
        }
    }

    #[gpui::test]
    fn history_appends_at_the_end_and_remembers_edits(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = TextInput::new("Search", window, cx);
            field.set_history(["one", "two"]);
            field.focus.focus(window, cx);
            field
        });
        cx.simulate_keystrokes("up");
        view.update_in(cx, |field, window, cx| {
            assert_eq!(
                field.selected_text_range(false, window, cx).unwrap().range,
                3..3
            );
        });
        cx.simulate_input("!");
        cx.simulate_keystrokes("up down");
        view.read_with(cx, |field, _| assert_eq!(field.value(), "two!"));
    }

    #[gpui::test]
    fn rejected_history_recall_leaves_the_value_and_key_untouched(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};
        let proposed = Rc::new(RefCell::new(Vec::new()));
        let seen = proposed.clone();
        let (parent, cx) = cx.add_window_view(|window, cx| {
            let field = cx.new(|cx| {
                let mut field = TextInput::new("Search", window, cx);
                field.set_history(["one", "two"]);
                field.on_value_change(move |value, details| {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    assert!(matches!(
                        details.event,
                        Some(crate::kernel::InputEvent::Key(_))
                    ));
                    let mut seen = seen.borrow_mut();
                    seen.push((value.to_owned(), details.reason));
                    if seen.len() == 1 {
                        details.cancel();
                    }
                });
                field.focus.focus(window, cx);
                field
            });
            HistoryParent {
                field,
                keys: Vec::new(),
            }
        });
        cx.simulate_keystrokes("up");
        assert_eq!(
            *proposed.borrow(),
            [("two".into(), TextChangeReason::HistoryKey)]
        );
        parent.read_with(cx, |parent, cx| {
            assert_eq!(parent.field.read(cx).value(), "");
            assert_eq!(parent.keys, ["up"]);
        });
        cx.simulate_keystrokes("up");
        parent.read_with(cx, |parent, cx| {
            assert_eq!(parent.field.read(cx).value(), "two");
            assert_eq!(parent.keys, ["up"]);
        });
        assert_eq!(
            *proposed.borrow(),
            [
                ("two".into(), TextChangeReason::HistoryKey),
                ("two".into(), TextChangeReason::HistoryKey),
            ]
        );
    }

    #[gpui::test]
    fn history_restarts_when_entries_change(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = TextInput::new("Search", window, cx);
            field.set_history(["one"]);
            field.focus.focus(window, cx);
            field
        });
        cx.simulate_keystrokes("up");
        view.update(cx, |field, cx| {
            field.set_history(["one", "two"]);
            field.set_value("", cx);
        });
        cx.simulate_keystrokes("up");
        view.read_with(cx, |field, _| assert_eq!(field.value(), "two"));
        cx.simulate_keystrokes("down");
        view.read_with(cx, |field, _| assert_eq!(field.value(), ""));
    }

    #[gpui::test]
    fn input_reset_restores_the_default_after_a_programmatic_value(cx: &mut TestAppContext) {
        use crate::forms::{FormControl, FormValue};
        let (field, cx) = cx.add_window_view(|window, cx| {
            TextInput::new("Search", window, cx).with_default_value("initial")
        });
        field.update(cx, |field, cx| {
            field.set_value("owner", cx);
            assert_eq!(field.form_values(), [FormValue::Text("owner".into())]);
            FormControl::reset(field, cx);
            assert_eq!(field.value(), "initial");
            assert_eq!(field.form_values(), [FormValue::Text("initial".into())]);
        });
    }

    #[gpui::test]
    fn initial_text_selection_uses_the_focused_unexpanded_editor(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|window, cx| {
            TextInput::new("Name", window, cx).with_default_value("a😀z")
        });
        cx.update(select_initial_text);
        assert_eq!(field.read_with(cx, |field, _| field.edit.selection()), 6..6);

        cx.update(|window, cx| {
            field.read(cx).focus_handle(cx).focus(window, cx);
            field.update(cx, |field, _| field.set_popup_expanded(true));
            select_initial_text(window, cx);
        });
        assert_eq!(field.read_with(cx, |field, _| field.edit.selection()), 6..6);

        cx.update(|window, cx| {
            field.update(cx, |field, _| field.set_popup_expanded(false));
            select_initial_text(window, cx);
        });
        field.update_in(cx, |field, window, cx| {
            assert_eq!(
                field.selected_text_range(false, window, cx).unwrap().range,
                0..4
            );
        });
    }

    #[gpui::test]
    fn composition_uses_utf16_and_undoes_as_one_edit(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| TextInput::new("Name", window, cx));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        view.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "未", None, window, cx);
            input.set_value("", cx);
            assert!(!input.is_composing());
            assert_eq!(input.value(), "");
            input.set_value("a😀z", cx);
            input.set_selected_text_range(1..3, window, cx);
            input.replace_and_mark_text_in_range(None, "🦀x", Some(2..3), window, cx);
            assert_eq!(input.marked_text_range(window, cx), Some(1..4));
            assert_eq!(
                input.selected_text_range(false, window, cx).unwrap().range,
                3..4
            );
            input.replace_and_mark_text_in_range(None, "日", None, window, cx);
            input.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(input.value(), "a日本z");
            assert_eq!(input.marked_text_range(window, cx), None);
        });

        cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-z"
        } else {
            "ctrl-z"
        });
        assert_eq!(
            view.read_with(cx, |input, _| input.value().to_owned()),
            "a😀z"
        );
    }

    struct HistoryParent<const PASSWORD: bool> {
        field: Entity<TextField<PASSWORD>>,
        keys: Vec<String>,
    }

    impl<const PASSWORD: bool> Render for HistoryParent<PASSWORD> {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .on_key_down(cx.listener(|parent, event: &KeyDownEvent, _, _| {
                    parent.keys.push(event.keystroke.key.clone());
                }))
                .child(self.field.clone())
        }
    }

    #[gpui::test]
    fn controlled_text_updates_are_quiet_and_leave_other_editors_observable(
        cx: &mut TestAppContext,
    ) {
        struct Pair(Entity<TextInput>, Entity<TextInput>);
        impl Render for Pair {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.clone()).child(self.1.clone())
            }
        }

        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (pair, cx) = cx.add_window_view(|window, cx| {
            let editor = |label, window: &mut Window, cx: &mut Context<TextInput>| {
                let changes = changes.clone();
                let mut field = TextInput::new(label, window, cx);
                field.on_value_change(move |value, details| {
                    changes.borrow_mut().push((
                        label,
                        value.to_owned(),
                        details.interaction.reason,
                    ));
                });
                field
            };
            Pair(
                cx.new(|cx| editor("First", window, cx)),
                cx.new(|cx| editor("Second", window, cx)),
            )
        });
        let (first, second) = pair.read_with(cx, |pair, _| (pair.0.clone(), pair.1.clone()));
        first.update(cx, |field, cx| {
            field.set_controlled_value(Some("owner update"), cx);
        });
        assert!(changes.borrow().is_empty());
        cx.focus(&second);
        cx.simulate_input("user edit");
        let changes = changes.borrow();
        assert_eq!(changes.len(), "user edit".len());
        for (index, (label, value, reason)) in changes.iter().enumerate() {
            assert_eq!(*label, "Second");
            assert_eq!(value, &"user edit"[..=index]);
            assert_eq!(*reason, TextChangeReason::InputChange);
        }
        first.read_with(cx, |field, _| assert_eq!(field.value(), "owner update"));
        second.read_with(cx, |field, _| assert_eq!(field.value(), "user edit"));
    }

    #[gpui::test]
    fn composing_fields_leave_modified_candidate_keys_to_the_parent(cx: &mut TestAppContext) {
        fn check<const PASSWORD: bool>(cx: &mut TestAppContext) {
            let (parent, cx) = cx.add_window_view(|window, cx| HistoryParent {
                field: cx.new(|cx| TextField::<PASSWORD>::new("Name", window, cx)),
                keys: Vec::new(),
            });
            let field = parent.read_with(cx, |parent, _| parent.field.clone());
            cx.focus(&field);
            field.update_in(cx, |field, window, cx| {
                field.replace_and_mark_text_in_range(None, "未", None, window, cx);
            });
            cx.simulate_keystrokes("enter escape");
            parent.read_with(cx, |parent, _| assert!(parent.keys.is_empty()));
            cx.simulate_keystrokes("ctrl-enter shift-enter ctrl-escape");
            parent.read_with(cx, |parent, cx| {
                assert!(parent.field.read(cx).is_composing());
                assert_eq!(parent.keys, ["enter", "enter", "escape"]);
            });
        }
        check::<false>(cx);
        check::<true>(cx);
    }

    #[gpui::test]
    fn marked_text_confirmation_does_not_submit_but_the_next_enter_does(cx: &mut TestAppContext) {
        let (parent, cx) = cx.add_window_view(|window, cx| HistoryParent {
            field: cx.new(|cx| TextInput::new("Name", window, cx)),
            keys: Vec::new(),
        });
        let field = parent.read_with(cx, |parent, _| parent.field.clone());
        cx.focus(&field);
        field.update_in(cx, |field, window, cx| {
            field.replace_and_mark_text_in_range(None, "未", None, window, cx);
        });
        cx.simulate_keystrokes("enter");
        parent.read_with(cx, |parent, _| assert!(parent.keys.is_empty()));
        field.update_in(cx, |field, window, cx| {
            field.replace_text_in_range(None, "未来", window, cx);
            assert!(!field.is_composing());
            assert_eq!(field.value(), "未来");
        });
        cx.simulate_keystrokes("enter");
        parent.read_with(cx, |parent, _| assert_eq!(parent.keys, ["enter"]));
    }

    #[gpui::test]
    fn parent_receives_navigation_and_submit_keys(cx: &mut TestAppContext) {
        let (parent, cx) = cx.add_window_view(|window, cx| HistoryParent {
            field: cx.new(|cx| TextInput::new("Search", window, cx)),
            keys: Vec::new(),
        });
        cx.update(|window, cx| {
            parent
                .read(cx)
                .field
                .read(cx)
                .focus_handle(cx)
                .focus(window, cx)
        });
        cx.simulate_keystrokes("up down enter escape left");
        parent.read_with(cx, |parent, cx| {
            assert_eq!(parent.keys, ["up", "down", "enter", "escape"]);
            assert_eq!(parent.field.read(cx).value(), "");
        });
    }

    #[gpui::test]
    fn password_masks_and_selects_graphemes_across_reveal(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|window, cx| PasswordEditor::new("Password", window, cx));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        view.update(cx, |input, cx| {
            input.set_value("a👩‍👩‍👧‍👦z", cx);
        });
        cx.run_until_parked();
        let (start, end) = view.read_with(cx, |input, _| {
            let geometry = input.geometry.as_ref().expect("field was painted");
            assert_eq!(geometry.line.text, "•••");
            let y = geometry.bounds.center().y;
            (
                point(geometry.x(1), y),
                point(geometry.x(input.value().len() - 1), y),
            )
        });
        let modifiers = Modifiers::default();
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        view.update(cx, |input, cx| {
            assert_eq!(&input.value()[input.edit.selection()], "👩‍👩‍👧‍👦");
            input.set_revealed(true, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |input, _| {
            assert_eq!(
                input.geometry.as_ref().unwrap().line.text.as_ref(),
                input.value()
            );
        });
    }
}
