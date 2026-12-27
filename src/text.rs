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
pub(crate) use typeahead::visible_label;
pub use typeahead::{Typeahead, create_typeahead, is_typeahead_key, label_of};

use crate::kernel::{Cause, ChangeDetails, ChangeReason, EventDetails, InputEvent, dispatch};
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

/// A single-line field with a password visibility toggle.
pub type PasswordEditor = TextField<true>;

/// Emitted when the field's value changes, including during composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextChanged(pub String);

/// What initiated a text value change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextChangeReason {
    /// A native edit or a history operation.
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

use crate::password_input::PasswordInputVisibleChangeReason as PasswordVisibilityReason;

pub(crate) type TextChangeHandler =
    Box<dyn Fn(&str, &mut ChangeDetails<TextChangeReason, InputEvent>)>;
type VisibilityHandler =
    Box<dyn Fn(bool, &mut ChangeDetails<PasswordVisibilityReason, InputEvent>)>;

pub(crate) fn allows_text_change(
    handler: Option<&TextChangeHandler>,
    value: &str,
    reason: TextChangeReason,
    event: Option<InputEvent>,
) -> bool {
    let Some(handler) = handler else { return true };
    let change = match reason {
        TextChangeReason::InputChange => ChangeReason::InputChange,
        TextChangeReason::HistoryKey => ChangeReason::HistoryKey,
        TextChangeReason::ClearPress => ChangeReason::ClearPress,
        TextChangeReason::Reset => ChangeReason::Reset,
        TextChangeReason::Imperative => ChangeReason::Imperative,
    };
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

type Validator = Box<dyn Fn(&str) -> Result<(), SharedString>>;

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
    scroll: Pixels,
    _blur: gpui::Subscription,
    dragging: bool,
    revealed: bool,
    visibility_controlled: bool,
    visibility_change: Option<VisibilityHandler>,
    controlled: bool,
    value_change: Option<TextChangeHandler>,
    clear_button: bool,
    bare: bool,
    disabled: bool,
    form_disabled: bool,
    read_only: bool,
    required: bool,
    validator: Option<Validator>,
    validation_message: Option<SharedString>,
    described: Option<SharedString>,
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
            .field("_blur", &self._blur)
            .field("dragging", &self.dragging)
            .field("revealed", &self.revealed)
            .field("visibility_controlled", &self.visibility_controlled)
            .field("controlled", &self.controlled)
            .field("clear_button", &self.clear_button)
            .field("bare", &self.bare)
            .field("disabled", &self.disabled)
            .field("form_disabled", &self.form_disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("validation_message", &self.validation_message)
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
        let blur = cx.on_blur(&focus, window, |field, _, cx| {
            field.dragging = false;
            field.finish_composition(cx);
            cx.notify();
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
            scroll: px(0.),
            _blur: blur,
            dragging: false,
            revealed: false,
            visibility_controlled: false,
            visibility_change: None,
            controlled: false,
            value_change: None,
            clear_button: false,
            bare: false,
            disabled: false,
            form_disabled: false,
            read_only: false,
            required: false,
            validator: None,
            validation_message: None,
            described: None,
        }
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
        self.validate();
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
                self.validate();
                cx.notify();
            }
        }
    }

    /// Enables a clear button while the field holds editable text.
    #[must_use]
    pub fn with_clear_button(mut self) -> Self {
        self.clear_button = true;
        self
    }

    /// Indicates whether the clear button is currently shown.
    #[must_use]
    pub fn shows_clear_button(&self) -> bool {
        self.clear_button && self.editable() && !self.committed_value().is_empty()
    }

    /// Requests an empty value programmatically.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set_value("", cx);
    }

    fn press_clear(&mut self, event: InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        if allows_text_change(
            self.value_change.as_ref(),
            "",
            TextChangeReason::ClearPress,
            Some(event),
        ) && !self.controlled
        {
            let before = self
                .composition
                .take()
                .map(|state| state.before)
                .or_else(|| self.inline_original.take())
                .unwrap_or_else(|| self.edit.clone());
            self.edit = Edit::default();
            self.push_undo(before);
            self.changed(true, cx);
            window.notify_text_input_changed(&self.focus);
        }
        self.focus.focus(window, cx);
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
        if !self.controlled {
            self.install_value(value.to_owned());
            self.changed(false, cx);
        }
        true
    }

    pub(crate) fn has_preview(&self) -> bool {
        self.inline_original.is_some()
    }

    pub(crate) fn preview_suffix(&mut self, suffix: &str, cx: &mut Context<Self>) {
        self.clear_preview(cx);
        if suffix.is_empty()
            || self.is_composing()
            || self.edit.selection() != (self.value().len()..self.value().len())
        {
            return;
        }
        self.inline_original = Some(self.edit.clone());
        self.edit.text.push_str(&single_line(suffix));
        self.edit.caret = self.edit.text.len();
        self.geometry = None;
        cx.notify();
    }

    pub(crate) fn clear_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(original) = self.inline_original.take() {
            self.edit = original;
            self.geometry = None;
            cx.notify();
        }
    }

    pub(crate) fn accept_preview(&mut self, cx: &mut Context<Self>) {
        if let Some(original) = self.inline_original.take() {
            if self.accepts_input(&self.edit.text) {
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

    /// Prevents focus and editing while disabled.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled == disabled {
            return;
        }
        self.disabled = disabled;
        self.dragging = false;
        self.finish_composition(cx);
        self.validate();
        cx.notify();
    }

    /// Prevents editing while allowing selection.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        if self.read_only == read_only {
            return;
        }
        self.read_only = read_only;
        self.finish_composition(cx);
        cx.notify();
    }

    /// Requires a nonempty value for validation.
    pub fn set_required(&mut self, required: bool, cx: &mut Context<Self>) {
        self.required = required;
        self.validate();
        cx.notify();
    }

    /// Installs a validation callback that runs on each value change.
    pub fn set_validator(
        &mut self,
        validator: impl Fn(&str) -> Result<(), SharedString> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.validator = Some(Box::new(validator));
        self.validate();
        cx.notify();
    }

    /// Returns the current validation error, if any.
    #[must_use]
    pub fn validation_message(&self) -> Option<&str> {
        self.validation_message.as_deref()
    }

    fn validate(&mut self) {
        self.validation_message = if self.disabled() {
            None
        } else if self.required && self.value().is_empty() {
            Some("A value is required".into())
        } else {
            self.validator
                .as_ref()
                .and_then(|validate| validate(self.value()).err())
        };
    }

    fn changed(&mut self, user: bool, cx: &mut Context<Self>) {
        self.note_editor_edit(user);
        self.geometry = None;
        self.validate();
        cx.emit(TextChanged(self.edit.text.clone()));
        cx.notify();
    }

    pub(crate) fn edit_revision(&self) -> u64 {
        self.editor_edit.0
    }

    fn note_editor_edit(&mut self, user: bool) {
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

    fn push_undo(&mut self, edit: Edit) {
        const LIMIT: usize = 100;
        if self.undo.len() == LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(edit);
        self.redo.clear();
    }

    fn accepts_input(&self, value: &str) -> bool {
        allows_text_change(
            self.value_change.as_ref(),
            value,
            TextChangeReason::InputChange,
            None,
        ) && !self.controlled
    }

    fn finish_composition(&mut self, cx: &mut Context<Self>) {
        if let Some(composition) = self.composition.take()
            && composition.before.text != self.edit.text
        {
            if self.accepts_input(&self.edit.text) {
                self.push_undo(composition.before);
                self.note_editor_edit(true);
                if self.value_change.is_some() {
                    self.changed(true, cx);
                }
            } else {
                self.edit = composition.before;
                self.geometry = None;
                self.validate();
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
            if proposed != self.committed_value() && !self.accepts_input(&proposed) {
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
            if self.accepts_input(&self.edit.text) {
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
            if backward {
                return text
                    .unicode_word_indices()
                    .rev()
                    .find_map(|(start, _)| (start < caret).then_some(start))
                    .unwrap_or(0);
            }
            return text
                .unicode_word_indices()
                .map(|(start, word)| start + word.len())
                .find(|&end| end > caret)
                .unwrap_or(text.len());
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

    /// Sets earlier values, oldest first. A changed list starts a new browsing session.
    pub fn set_history(&mut self, entries: impl IntoIterator<Item = impl AsRef<str>>) {
        self.recall.set_entries(
            entries
                .into_iter()
                .map(|entry| single_line(entry.as_ref()))
                .collect(),
        );
    }

    pub(crate) fn reset_recall(&mut self) {
        self.recall.reset();
    }

    /// A filter can reject a recalled value and leave its arrow key unhandled.
    pub fn filter_history(&mut self, filter: impl Fn(&str, &gpui::Keystroke) -> bool + 'static) {
        self.recall.set_filter(filter);
    }

    /// Leaves arrow keys to an open suggestion menu while suspended.
    pub fn suspend_history(&mut self, suspended: bool) {
        self.recall.suspend(suspended);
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
            ("escape", false) if self.shows_clear_button() && !self.is_composing() => {
                self.press_clear(InputEvent::Key(event.clone()), window, cx);
            }
            ("up" | "down", _) if !PASSWORD && self.editable() => {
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
                    if target.is_some_and(|target| self.accepts_input(&target.text)) {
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
                } else if !modifiers.shift && !selection.is_empty() {
                    let reversed = !word
                        && self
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

impl PasswordEditor {
    /// Reports whether the password is currently visible.
    #[must_use]
    pub fn is_revealed(&self) -> bool {
        self.revealed
    }

    /// Shows or hides the password without changing its value or selection.
    pub fn set_revealed(&mut self, revealed: bool, cx: &mut Context<Self>) {
        self.request_visibility(revealed, PasswordVisibilityReason::Imperative, None, cx);
    }

    /// Sets the initial visibility.
    #[must_use]
    pub fn with_default_visible(mut self, visible: bool) -> Self {
        self.revealed = visible;
        self
    }

    /// Supplies owner-controlled visibility, or returns ownership to the field.
    pub fn set_controlled_visibility(&mut self, visible: Option<bool>, cx: &mut Context<Self>) {
        self.visibility_controlled = visible.is_some();
        if let Some(visible) = visible {
            self.apply_visibility(visible, cx);
        }
    }

    /// Installs a synchronous handler for requested visibility changes.
    pub fn on_visibility_change(
        &mut self,
        handler: impl Fn(bool, &mut ChangeDetails<PasswordVisibilityReason, InputEvent>) + 'static,
    ) {
        self.visibility_change = Some(Box::new(handler));
    }

    /// Requests toggling the password and reports whether the request was accepted.
    pub fn toggle_visibility(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_visibility(
            !self.revealed,
            PasswordVisibilityReason::Imperative,
            None,
            cx,
        )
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

    fn request_visibility(
        &mut self,
        visible: bool,
        reason: PasswordVisibilityReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.revealed == visible {
            return true;
        }
        let change = match reason {
            PasswordVisibilityReason::TogglePress => ChangeReason::TogglePress,
            PasswordVisibilityReason::FormSubmit => ChangeReason::FormSubmit,
            PasswordVisibilityReason::Reset => ChangeReason::Reset,
            PasswordVisibilityReason::Imperative => ChangeReason::Imperative,
            PasswordVisibilityReason::PageHide => ChangeReason::PageHide,
        };
        let details = EventDetails {
            reason,
            source: change.source(event.as_ref().map(InputEvent::source), Cause::current()),
            event,
        };
        if let Some(handler) = &self.visibility_change
            && dispatch(&visible, details, |value, details| handler(*value, details))
        {
            return false;
        }
        if !self.visibility_controlled {
            self.apply_visibility(visible, cx);
        }
        true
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
        self.bounds.left() - self.scroll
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
            let x = self.bounds.left() - self.scroll;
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
        let local_x = point.x - self.bounds.left() + self.scroll;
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
        Some(Geometry {
            ink: style.color,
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
                point(bounds.left() - geometry.scroll, bounds.top()),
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut editor = div()
            .id("text-editor")
            .flex_1()
            .min_w_0()
            .role(if self.masked() {
                Role::PasswordInput
            } else {
                Role::TextInput
            })
            .when(!self.label.is_empty(), |input| {
                input.aria_label(self.label.clone())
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
        } else if let Some(error) = &self.validation_message {
            editor = editor.aria_description(error.clone());
        } else if self.disabled() {
            editor = editor.aria_description("Unavailable");
        } else if self.read_only {
            editor = editor.aria_description("Read only");
        }

        if self.bare {
            return editor.w_full().into_any_element();
        }

        let toggle = if self.revealed {
            "Hide password"
        } else {
            "Show password"
        };
        div()
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(editor)
                    .when(self.shows_clear_button(), |row| {
                        row.child(
                            div()
                                .id("input-clear")
                                .role(Role::Button)
                                .aria_label("Clear")
                                .focusable()
                                .tab_stop(true)
                                .cursor_pointer()
                                .child("Clear")
                                .on_click(cx.listener(
                                    |field, event: &gpui::ClickEvent, window, cx| {
                                        if field.shows_clear_button() {
                                            field.press_clear(
                                                InputEvent::Click(event.clone()),
                                                window,
                                                cx,
                                            );
                                        }
                                    },
                                )),
                        )
                    })
                    .when(PASSWORD, |row| {
                        row.child(
                            div()
                                .id("password-toggle")
                                .role(Role::Button)
                                .aria_label(toggle)
                                .child(if self.revealed { "Hide" } else { "Show" })
                                .when(!self.disabled(), |button| {
                                    button.focusable().tab_stop(true).cursor_pointer().on_click(
                                        cx.listener(
                                            |field, event: &gpui::ClickEvent, window, cx| {
                                                if field.disabled() {
                                                    return;
                                                }
                                                field.request_visibility(
                                                    !field.revealed,
                                                    PasswordVisibilityReason::TogglePress,
                                                    Some(InputEvent::Click(event.clone())),
                                                    cx,
                                                );
                                                if matches!(event, gpui::ClickEvent::Mouse(_)) {
                                                    field.focus.focus(window, cx);
                                                }
                                                cx.notify();
                                            },
                                        ),
                                    )
                                }),
                        )
                    }),
            )
            .children(self.validation_message.clone())
            .into_any_element()
    }
}

impl crate::agent::Control for TextInput {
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
        self.validate();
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
        self.validation_message
            .iter()
            .map(|message| {
                crate::forms::Violation::new(
                    if self.required && self.value().is_empty() {
                        "valueMissing"
                    } else {
                        "customError"
                    },
                    message.clone(),
                )
            })
            .collect()
    }
    fn on_disabled_submit(&mut self, cx: &mut Context<Self>) {
        self.on_submit(cx);
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        if PASSWORD && self.revealed {
            self.request_visibility(false, PasswordVisibilityReason::FormSubmit, None, cx);
        }
    }
    fn reset(&mut self, cx: &mut Context<Self>) {
        if PASSWORD {
            self.request_visibility(false, PasswordVisibilityReason::Reset, None, cx);
        }
        let default = self.default_value.clone();
        if !self.request_value(&default, TextChangeReason::Reset, cx) || self.controlled {
            return;
        }
        self.recall.reset();
        if let Some(composition) = self.composition.take() {
            self.edit = composition.before;
            self.geometry = None;
            self.validate();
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
        use crate::agent::{Access, Agent, Step};

        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut input = TextInput::new("Website", window, cx).with_clear_button();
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

        let clear = Step {
            target: "Website".into(),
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
            field.clear(cx);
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
    fn fieldcontrol_clear_visibility_and_escape(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = TextInput::new("Search", window, cx).with_clear_button();
            let requests = requests.clone();
            field.on_value_change(move |value, details| {
                if details.reason == TextChangeReason::ClearPress {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    assert!(matches!(
                        details.event,
                        Some(crate::kernel::InputEvent::Key(_))
                    ));
                }
                requests
                    .borrow_mut()
                    .push((value.to_owned(), details.reason));
            });
            field.focus.focus(window, cx);
            field
        });
        view.update(cx, |field, cx| {
            assert!(!field.shows_clear_button());
            field.set_value("Ada", cx);
            assert!(field.shows_clear_button());
            field.set_disabled(true, cx);
            assert!(!field.shows_clear_button());
            field.set_disabled(false, cx);
            field.set_read_only(true, cx);
            assert!(!field.shows_clear_button());
            field.set_read_only(false, cx);
        });
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |field, _| {
            assert_eq!(field.value(), "");
            assert!(!field.shows_clear_button());
        });
        assert_eq!(
            requests.borrow().last(),
            Some(&(String::new(), TextChangeReason::ClearPress))
        );
    }

    #[gpui::test]
    fn disabled_password_hides_on_submission(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|window, cx| PasswordEditor::new("Password", window, cx));
        cx.update(|window, cx| {
            let field =
                cx.new(|cx| crate::forms::Field::new("password", "Password", view.clone(), cx));
            let mut form = crate::forms::Form::new();
            form.register(field.clone());
            view.update(cx, |p, cx| assert!(p.toggle_visibility(cx)));
            field.update(cx, |f, cx| f.set_disabled(true, cx));
            assert!(form.submit(window, cx).unwrap().is_empty());
            assert!(!view.read(cx).is_revealed());
        });
    }

    #[gpui::test]
    fn password_controller_reports_visibility_reasons_and_clears_its_value(
        cx: &mut TestAppContext,
    ) {
        use std::{cell::RefCell, rc::Rc};

        let visibility = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field =
                PasswordEditor::new("Password", window, cx).with_default_value("hunter2");
            let visibility = visibility.clone();
            field.on_visibility_change(move |visible, details| {
                visibility.borrow_mut().push((visible, details.reason));
            });
            let changes = changes.clone();
            field.on_value_change(move |value, details| {
                changes
                    .borrow_mut()
                    .push((value.to_owned(), details.reason));
            });
            field
        });
        view.update(cx, |field, cx| {
            assert_eq!(field.value(), "hunter2");
            assert!(field.toggle_visibility(cx));
            assert!(field.is_revealed());
            assert!(field.request_visibility(
                false,
                PasswordVisibilityReason::TogglePress,
                None,
                cx
            ));
            assert!(!field.is_revealed());
            field.clear(cx);
            assert_eq!(field.value(), "");
        });
        assert_eq!(
            *visibility.borrow(),
            [
                (true, PasswordVisibilityReason::Imperative),
                (false, PasswordVisibilityReason::TogglePress)
            ]
        );
        assert_eq!(
            *changes.borrow(),
            [(String::new(), TextChangeReason::Imperative)]
        );
    }

    #[gpui::test]
    fn password_toggle_passes_the_activating_click(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut field = PasswordEditor::new("Password", window, cx);
            field.on_visibility_change(|_, details| {
                assert_eq!(details.reason, PasswordVisibilityReason::TogglePress);
                assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                assert!(matches!(
                    details.event,
                    Some(InputEvent::Click(gpui::ClickEvent::Keyboard(_)))
                ));
            });
            field.focus.focus(window, cx);
            field
        });
        cx.update(|window, cx| window.focus_next(cx));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert!(view.read_with(cx, |field, _| field.is_revealed()));
    }

    #[gpui::test]
    fn fieldcontrol_password_visibility_requests(cx: &mut TestAppContext) {
        use std::{cell::RefCell, rc::Rc};

        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            PasswordEditor::new("Password", window, cx).with_default_visible(true)
        });
        view.update(cx, |field, cx| {
            assert!(field.is_revealed());
            let requests = requests.clone();
            field.on_visibility_change(move |value, details| {
                requests.borrow_mut().push((value, details.reason));
                if details.reason == PasswordVisibilityReason::TogglePress {
                    details.cancel();
                }
            });
            assert!(field.toggle_visibility(cx));
            assert!(!field.is_revealed());
            assert!(!field.request_visibility(
                true,
                PasswordVisibilityReason::TogglePress,
                None,
                cx
            ));
            assert!(!field.is_revealed());
            field.set_controlled_visibility(Some(false), cx);
            assert!(field.toggle_visibility(cx));
            assert!(!field.is_revealed());
            field.set_controlled_visibility(Some(true), cx);
            assert!(field.is_revealed());
        });
        assert_eq!(
            *requests.borrow(),
            [
                (false, PasswordVisibilityReason::Imperative),
                (true, PasswordVisibilityReason::TogglePress),
                (true, PasswordVisibilityReason::Imperative),
            ]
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
            input.clear(cx);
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
    fn password_masks_and_selects_graphemes_and_reports_validation(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|window, cx| PasswordEditor::new("Password", window, cx));
        cx.update(|window, cx| view.read(cx).focus_handle(cx).focus(window, cx));
        view.update(cx, |input, cx| {
            input.set_value("a👩‍👩‍👧‍👦z", cx);
            input.set_validator(
                |value| {
                    if value.len() < 32 {
                        Err("Password is too short".into())
                    } else {
                        Ok(())
                    }
                },
                cx,
            );
            assert_eq!(input.validation_message(), Some("Password is too short"));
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
