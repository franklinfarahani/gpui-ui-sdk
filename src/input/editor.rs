//! Multiline editing with soft wraps, undo and native composition.
use std::ops::Range;

use gpui::{
    AnyWindowHandle, App, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context, CursorStyle,
    Element, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, GlobalElementId, InspectorElementId, IntoElement, LayoutId, MouseButton, Pixels,
    Point, Render, SharedString, Style, TextAlign, TextRun, UTF16Selection, Window, WrappedLine,
    accesskit::{Action, ActionData, Invalid, Node, Role},
    div, fill, point,
    prelude::*,
    px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::kernel::{ChangeDetails, InputEvent};
use crate::text::{
    FieldRecall, FormSubmission, HistoryDirection, TextChangeHandler, TextChangeReason,
    TextChanged, allows_text_change,
};

use super::{TextareaShortcut, TextareaSubmitDetails};

/// Initial content and presentation for a multiline text field.
#[derive(Clone, Debug, PartialEq)]
pub struct TextareaOptions {
    /// Initial value. The entity owns subsequent edits.
    #[doc(alias = "defaultValue")]
    pub default_value: String,
    /// Accessible name.
    pub label: SharedString,
    /// Additional accessible instructions or validation feedback.
    pub description: SharedString,
    /// Hint displayed when the value is empty.
    pub placeholder: SharedString,
    /// Disables interaction and tab navigation.
    pub disabled: bool,
    /// Allows focus, selection, and copying while preventing edits.
    pub read_only: bool,
    /// Exposes that the field is required.
    pub required: bool,
    /// Exposes that the current value failed validation.
    pub invalid: bool,
    /// Sizes the field to the wrapped content between the row limits.
    #[doc(alias = "autoResize")]
    pub auto_resize: bool,
    /// Visible rows when growth is disabled, or minimum rows when enabled.
    pub rows: usize,
    /// Optional upper row limit when growing, after which the field scrolls.
    pub max_rows: Option<usize>,
    /// Key used to invoke the submit callback.
    #[doc(alias = "submitShortcut")]
    pub submit_shortcut: Option<TextareaShortcut>,
    /// Aligns text from the right edge for right-to-left presentation.
    pub right_to_left: bool,
}

impl Default for TextareaOptions {
    fn default() -> Self {
        Self {
            default_value: String::new(),
            label: "Textarea".into(),
            description: "".into(),
            placeholder: "".into(),
            disabled: false,
            read_only: false,
            required: false,
            invalid: false,
            auto_resize: false,
            rows: 2,
            max_rows: None,
            submit_shortcut: None,
            right_to_left: false,
        }
    }
}

#[derive(Clone, Copy)]
struct AccessibleState {
    disabled: bool,
    read_only: bool,
    required: bool,
    invalid: bool,
}

pub(super) type Submit =
    Box<dyn Fn(&str, &TextareaSubmitDetails, &mut Window, &mut Context<Textarea>)>;

#[derive(Debug, Clone, Default)]
struct Document {
    text: String,
    anchor: usize,
    caret: usize,
}

impl Document {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn select(&mut self, index: usize, extend: bool) {
        if !extend {
            self.anchor = index;
        }
        self.caret = index;
    }

    fn replace(&mut self, range: Range<usize>, replacement: &str) {
        let caret = range.start + replacement.len();
        self.text.replace_range(range, replacement);
        self.select(caret, false);
    }

    fn grapheme(&self, position: usize, forward: bool) -> usize {
        let mut boundaries = self.text.grapheme_indices(true).map(|(offset, _)| offset);
        if forward {
            boundaries
                .find(|&offset| offset > position)
                .unwrap_or(self.text.len())
        } else {
            boundaries.rfind(|&offset| offset < position).unwrap_or(0)
        }
    }
}

fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

fn byte_range(text: &str, range: Range<usize>) -> Range<usize> {
    let start = from_utf16(text, range.start);
    start..from_utf16(text, range.end).max(start)
}

fn utf16_range(text: &str, range: Range<usize>) -> Range<usize> {
    text[..range.start].encode_utf16().count()..text[..range.end].encode_utf16().count()
}

#[derive(Debug)]
struct Composition {
    original: Document,
    marked: Range<usize>,
}

/// A focusable, wrapping GPUI multiline editor with native text input.
pub struct Textarea {
    options: TextareaOptions,
    initial: String,
    form_disabled: bool,
    window: Option<AnyWindowHandle>,
    focus: FocusHandle,
    document: Document,
    composition: Option<Composition>,
    controlled: bool,
    editor_edit: (u64, bool),
    value_change: Option<TextChangeHandler>,
    undo: Vec<Document>,
    redo: Vec<Document>,
    recall: FieldRecall,
    layout: Option<EditorLayout>,
    scroll: Pixels,
    preferred_x: Option<Pixels>,
    upstream_caret: bool,
    reveal_caret: bool,
    dragging: bool,
    submit: Option<Submit>,
    pub(super) form: Option<FormSubmission>,
    focused: bool,
    focus_listeners: Option<[gpui::Subscription; 2]>,
}

impl std::fmt::Debug for Textarea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Textarea")
            .field("options", &self.options)
            .field("initial", &self.initial)
            .field("form_disabled", &self.form_disabled)
            .field("window", &self.window)
            .field("focus", &self.focus)
            .field("document", &self.document)
            .field("composition", &self.composition)
            .field("controlled", &self.controlled)
            .field("undo", &self.undo)
            .field("redo", &self.redo)
            .field("recall", &self.recall)
            .field("layout", &self.layout)
            .field("scroll", &self.scroll)
            .field("preferred_x", &self.preferred_x)
            .field("upstream_caret", &self.upstream_caret)
            .field("reveal_caret", &self.reveal_caret)
            .field("dragging", &self.dragging)
            .field("form", &self.form)
            .field("focused", &self.focused)
            .finish_non_exhaustive()
    }
}

impl Textarea {
    /// Creates a textarea in a GPUI entity.
    pub fn new(mut options: TextareaOptions, cx: &mut Context<Self>) -> Self {
        let text = normalized(&std::mem::take(&mut options.default_value));
        Self {
            options,
            initial: text.clone(),
            form_disabled: false,
            window: None,
            focus: cx.focus_handle().tab_stop(true),
            document: Document {
                text,
                ..Document::default()
            },
            composition: None,
            controlled: false,
            editor_edit: (0, false),
            value_change: None,
            undo: Vec::new(),
            redo: Vec::new(),
            recall: FieldRecall::default(),
            layout: None,
            scroll: px(0.),
            preferred_x: None,
            upstream_caret: false,
            reveal_caret: false,
            dragging: false,
            submit: None,
            form: None,
            focused: false,
            focus_listeners: None,
        }
    }

    /// Installs the submit callback for the configured shortcut.
    #[doc(alias = "onSubmit")]
    pub fn on_submit(
        &mut self,
        callback: impl Fn(&str, &TextareaSubmitDetails, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.submit = Some(Box::new(callback));
    }

    /// Returns the current text, including any visible IME preedit.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.document.text
    }

    /// Selects the editor's current text.
    pub fn select_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.document.anchor = 0;
        self.preferred_x = None;
        self.select(self.value().len(), true, window, cx);
    }

    /// Reports whether the input method owns the current composition.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    fn accessible_state(&self) -> AccessibleState {
        AccessibleState {
            disabled: self.disabled(),
            read_only: self.options.read_only,
            required: self.options.required,
            invalid: self.options.invalid,
        }
    }

    /// Updates configuration while preserving the current value.
    pub fn set_options(
        &mut self,
        options: TextareaOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.options == options {
            return;
        }
        if self.form_disabled || options.disabled || options.read_only {
            self.finish_composition(window, cx);
        }
        if (self.form_disabled || options.disabled) && self.focus.is_focused(window) {
            window.blur(cx);
        }
        self.options = options;
        self.dragging = false;
        self.refresh(window, cx);
    }

    /// Installs a synchronous handler for requested value changes.
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        &mut self,
        handler: impl Fn(&str, &mut ChangeDetails<TextChangeReason, InputEvent>) + 'static,
    ) {
        self.value_change = Some(Box::new(handler));
    }

    /// Supplies an owner-controlled value, or returns ownership to the textarea.
    pub fn set_controlled_value(
        &mut self,
        value: Option<&str>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.controlled = value.is_some();
        if let Some(value) = value {
            let value = normalized(value);
            if value != self.committed_value() {
                self.replace_document(0..self.value().len(), &value);
                self.undo.clear();
                self.redo.clear();
                self.refresh(window, cx);
            }
        }
    }

    /// Replaces the value programmatically and places the caret at its end.
    pub fn set_value(&mut self, value: impl AsRef<str>, window: &Window, cx: &mut Context<Self>) {
        let value = normalized(value.as_ref());
        if self.accepts_change(&value, TextChangeReason::Imperative)
            && (value != self.value() || self.composition.is_some())
        {
            let previous = self.replace_document(0..self.value().len(), &value);
            self.record(previous, false, window, cx);
        }
    }

    /// Clears the field programmatically.
    pub fn clear(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.set_value("", window, cx);
    }

    pub(super) fn committed_value(&self) -> &str {
        self.composition
            .as_ref()
            .map_or(self.value(), |state| &state.original.text)
    }

    fn accepts_change(&self, value: &str, reason: TextChangeReason) -> bool {
        (value == self.committed_value()
            || allows_text_change(self.value_change.as_ref(), value, reason, None))
            && !self.controlled
    }

    fn disabled(&self) -> bool {
        self.options.disabled || self.form_disabled
    }

    fn editable(&self) -> bool {
        !self.disabled() && !self.options.read_only
    }

    fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.invalidate_layout(cx);
        window.notify_text_input_changed(&self.focus);
        window.notify_text_selection_changed(&self.focus);
    }

    fn invalidate_layout(&mut self, cx: &mut Context<Self>) {
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.value != self.document.text)
        {
            self.layout = None;
        }
        self.reveal_caret = true;
        cx.notify();
    }

    fn refresh_from_context(&mut self, cx: &mut Context<Self>) {
        self.invalidate_layout(cx);
        if let Some(handle) = self.window {
            let focus = self.focus.clone();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, _| {
                    window.notify_text_input_changed(&focus);
                    window.notify_text_selection_changed(&focus);
                });
            });
        }
    }

    pub(super) fn user_edit(&self) -> bool {
        self.editor_edit.1
    }

    pub(super) fn edit_revision(&self) -> u64 {
        self.editor_edit.0
    }

    fn changed(&mut self, user: bool, window: &Window, cx: &mut Context<Self>) {
        self.editor_edit = (self.editor_edit.0.wrapping_add(1), user);
        self.refresh(window, cx);
        self.emit_change(cx);
    }

    fn emit_change(&self, cx: &mut Context<Self>) {
        cx.emit(TextChanged(self.value().to_owned()));
    }

    fn record(&mut self, previous: Document, user: bool, window: &Window, cx: &mut Context<Self>) {
        if self.record_edit(previous) {
            self.changed(user, window, cx);
        } else {
            self.refresh(window, cx);
        }
    }

    fn record_edit(&mut self, previous: Document) -> bool {
        if previous.text == self.value() {
            return false;
        }
        if self.undo.len() == 100 {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
        true
    }

    fn finish_composition(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(composition) = self.composition.take() {
            self.complete_composition(composition.original, Some(window), cx);
        }
    }

    fn complete_composition(
        &mut self,
        original: Document,
        window: Option<&Window>,
        cx: &mut Context<Self>,
    ) {
        let changed = if self.value() == original.text
            || (allows_text_change(
                self.value_change.as_ref(),
                self.value(),
                TextChangeReason::InputChange,
                None,
            ) && !self.controlled)
        {
            self.record_edit(original)
        } else {
            self.document = original;
            false
        };
        if let Some(window) = window {
            self.refresh(window, cx);
        } else {
            self.refresh_from_context(cx);
        }
        if changed {
            self.editor_edit = (self.editor_edit.0.wrapping_add(1), true);
            self.emit_change(cx);
        }
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        user: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let mut proposed = self.value().to_owned();
        proposed.replace_range(range.clone(), &normalized(text));
        if !self.accepts_change(&proposed, TextChangeReason::InputChange) {
            if let Some(composition) = self.composition.take() {
                self.document = composition.original;
                self.refresh(window, cx);
            }
            return;
        }
        let previous = self.replace_document(range, text);
        self.record(previous, user, window, cx);
    }

    fn replace_document(&mut self, range: Range<usize>, text: &str) -> Document {
        let previous = self
            .composition
            .take()
            .map_or_else(|| self.document.clone(), |composition| composition.original);
        self.document.replace(range, &normalized(text));
        self.upstream_caret = false;
        self.preferred_x = None;
        previous
    }

    fn history(&mut self, redo: bool, window: &Window, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        self.finish_composition(window, cx);
        let target = if redo { &self.redo } else { &self.undo }.last();
        if target
            .is_some_and(|target| self.accepts_change(&target.text, TextChangeReason::InputChange))
        {
            let (from, to) = if redo {
                (&mut self.redo, &mut self.undo)
            } else {
                (&mut self.undo, &mut self.redo)
            };
            let document = from.pop().unwrap();
            to.push(std::mem::replace(&mut self.document, document));
            self.preferred_x = None;
            self.changed(true, window, cx);
        }
    }

    fn select(&mut self, offset: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.document.select(offset, extend);
        self.upstream_caret = false;
        self.reveal_caret = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn replacement_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|range| byte_range(self.value(), range))
            .or_else(|| self.composition.as_ref().map(|state| state.marked.clone()))
            .unwrap_or_else(|| self.document.selection())
    }

    /// Sets earlier values, oldest first. A changed list starts a new browsing session.
    pub fn set_history(&mut self, entries: impl IntoIterator<Item = impl AsRef<str>>) {
        self.recall.set_entries(
            entries
                .into_iter()
                .map(|entry| normalized(entry.as_ref()))
                .collect(),
        );
    }

    pub(crate) fn reset_recall(&mut self) {
        self.recall.reset();
    }

    /// Leaves value recall inactive while a suggestion menu is open.
    pub fn suspend_history(&mut self, suspended: bool) {
        self.recall.suspend(suspended);
    }

    fn at_history_edge(&self, direction: HistoryDirection) -> bool {
        let caret = self.document.caret;
        if caret != self.document.anchor {
            return false;
        }
        if let Some(layout) = &self.layout {
            let row = layout.caret_row(caret, self.upstream_caret);
            return if direction == HistoryDirection::Up {
                row == 0
            } else {
                row + 1 == layout.rows.len()
            };
        }
        let text = self.value();
        let between = if direction == HistoryDirection::Up {
            &text[..caret]
        } else {
            &text[caret..]
        };
        !between.contains('\n')
    }

    pub(super) fn set_submit(&mut self, submit: Option<Submit>) {
        self.submit = submit;
    }

    fn keyboard(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if self.disabled() || self.composition.is_some() || window.default_prevented() {
            return;
        }
        let modifiers = key.modifiers;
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
        let extend = modifiers.shift;
        let selection = self.document.selection();
        let caret = self.document.caret;
        let name = key.key.as_str();
        if self.recall.is_suspended() && FieldRecall::direction(key).is_some() {
            return;
        }
        if self.editable()
            && let Some(direction) = FieldRecall::direction(key)
            && self.at_history_edge(direction)
        {
            match self.recall.step(
                direction,
                &self.document.text,
                event,
                self.value_change.as_ref(),
            ) {
                Ok(Some(value)) => {
                    if !self.controlled {
                        let previous = self.replace_document(0..self.value().len(), &value);
                        self.record(previous, true, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                Err(()) => return,
                Ok(None) => {}
            }
        }
        match name {
            "a" if command => self.select_all(window, cx),
            "c" | "x" if command => {
                if !selection.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.value()[selection.clone()].to_owned(),
                    ));
                    if name == "x" && self.editable() {
                        self.replace(selection, "", true, window, cx);
                    }
                }
            }
            "v" if command => {
                if self.editable()
                    && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                {
                    self.replace(selection, &text, true, window, cx);
                }
            }
            "z" if command => self.history(extend, window, cx),
            "y" if command && !apple => self.history(true, window, cx),
            "backspace" | "delete" => {
                if self.editable() {
                    let range = if selection.is_empty() {
                        let forward = name == "delete";
                        let other = if word {
                            crate::text::visual::word_boundary(self.value(), caret, forward)
                        } else {
                            self.document.grapheme(caret, forward)
                        };
                        caret.min(other)..caret.max(other)
                    } else {
                        selection
                    };
                    self.replace(range, "", true, window, cx);
                }
            }
            "enter" => {
                let submits = match self.options.submit_shortcut {
                    Some(TextareaShortcut::Enter) => !extend && !command && !modifiers.alt,
                    Some(TextareaShortcut::ModEnter) => !extend && command,
                    None => false,
                };
                if submits && let Some(submit) = self.submit.as_ref() {
                    submit(
                        self.value(),
                        &TextareaSubmitDetails {
                            event: event.clone(),
                        },
                        window,
                        cx,
                    );
                } else {
                    if !self.editable() {
                        return;
                    }
                    self.replace(selection, "\n", true, window, cx);
                }
            }
            "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                let line_edge = |end: bool| {
                    self.layout.as_ref().map_or(caret, |layout| {
                        let range =
                            &layout.rows[layout.caret_row(caret, self.upstream_caret)].range;
                        if end { range.end } else { range.start }
                    })
                };
                let mut upstream = name == "end";
                let next = match name {
                    "left" | "right" => {
                        let forward = name == "right";
                        if apple && command {
                            line_edge(forward)
                        } else if !extend && !selection.is_empty() && !word {
                            let reversed = self
                                .layout
                                .as_ref()
                                .filter(|layout| layout.value == self.value())
                                .is_some_and(|layout| {
                                    let row = &layout.rows[layout.row_for(selection.start)];
                                    row.visual.as_ref().is_some_and(|line| {
                                        let base = row.range.start;
                                        line.reversed(selection.start - base..selection.end - base)
                                    })
                                });
                            if forward != reversed {
                                selection.end
                            } else {
                                selection.start
                            }
                        } else if word {
                            crate::text::visual::word_arrow(self.value(), caret, forward)
                        } else if let Some(layout) = self
                            .layout
                            .as_ref()
                            .filter(|layout| layout.value == self.value())
                            && let Some((next, at_end)) =
                                layout.visual_step(caret, self.upstream_caret, forward)
                        {
                            upstream = at_end;
                            next
                        } else {
                            self.document.grapheme(caret, forward)
                        }
                    }
                    "home" | "up" if command && (name == "home" || apple) => 0,
                    "end" | "down" if command && (name == "end" || apple) => self.value().len(),
                    "home" | "end" => line_edge(name == "end"),
                    _ => {
                        let Some(layout) = self.layout.as_ref() else {
                            return;
                        };
                        let row = layout.caret_row(caret, self.upstream_caret);
                        let x = *self
                            .preferred_x
                            .get_or_insert_with(|| layout.x_for(row, caret));
                        let distance = if name.starts_with("page") {
                            ((layout.bounds.size.height / layout.line_height) as usize).max(1)
                        } else {
                            1
                        };
                        let target = if name == "up" || name == "pageup" {
                            row.saturating_sub(distance)
                        } else {
                            (row + distance).min(layout.rows.len() - 1)
                        };
                        if target == row {
                            if name == "up" || name == "pageup" {
                                0
                            } else {
                                self.value().len()
                            }
                        } else {
                            let index = layout.index_at(target, x);
                            upstream = index == layout.rows[target].range.end;
                            index
                        }
                    }
                };
                if matches!(name, "left" | "right" | "home" | "end") || command {
                    self.preferred_x = None;
                }
                self.select(next.min(self.value().len()), extend, window, cx);
                self.upstream_caret = upstream;
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl EventEmitter<TextChanged> for Textarea {}

impl Focusable for Textarea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[derive(Debug)]
struct VisualRow {
    visual: Option<crate::text::visual::VisualLine>,
    line: usize,
    local_row: usize,
    line_start: usize,
    range: Range<usize>,
    width: Pixels,
    hard_break: bool,
}

#[derive(Debug)]
struct EditorLayout {
    lines: Vec<WrappedLine>,
    rows: Vec<VisualRow>,
    bounds: Bounds<Pixels>,
    line_height: Pixels,
    scroll: Pixels,
    align: TextAlign,
    placeholder: bool,
    value: String,
}

fn shape(
    text: &str,
    width: Pixels,
    marked: Option<&Range<usize>>,
    placeholder: bool,
    style: &gpui::TextStyle,
    window: &Window,
) -> Vec<WrappedLine> {
    let width = width.max(px(1.));
    let font_size = style.font_size.to_pixels(window.rem_size());
    let mut lines = Vec::new();
    let mut append = |range: Range<usize>, wrap_width| {
        let marked = marked.and_then(|mark| {
            let start = mark.start.max(range.start);
            let end = mark.end.min(range.end);
            (start < end).then(|| start - range.start..end - range.start)
        });
        let text = &text[range];
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color: if placeholder {
                style.color.opacity(0.55)
            } else {
                style.color
            },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked) = marked {
            vec![
                TextRun {
                    len: marked.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked.len(),
                    underline: Some(gpui::UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - marked.end,
                    ..run
                },
            ]
        } else {
            vec![run]
        };
        lines.extend(
            window
                .text_system()
                .shape_text(text.to_owned().into(), font_size, &runs, wrap_width, None)
                .expect("textarea text runs cover the text"),
        );
    };

    // GPUI's shaped wrap points follow glyph order. Their byte offsets
    // can go backwards in bidi text. Wrap those paragraphs in logical
    // grapheme order first and shape each painted row independently.
    if text.is_ascii() {
        append(0..text.len(), Some(width));
    } else {
        let mut offset = 0;
        for paragraph in text.split('\n') {
            let end = offset + paragraph.len();
            if !paragraph.is_ascii()
                && unicode_bidi::ParagraphBidiInfo::new(paragraph, None).has_rtl()
            {
                let mut wrapper = window.text_system().line_wrapper(style.font(), font_size);
                let fragments = [gpui::LineFragment::text(paragraph)];
                let mut start = offset;
                for boundary in
                    wrapper.wrap_line(&fragments, width, gpui::IndentAdjustment::NoIndent)
                {
                    let next = offset + boundary.ix;
                    append(start..next, None);
                    start = next;
                }
                append(start..end, None);
            } else {
                append(offset..end, Some(width));
            }
            offset = end + 1;
        }
    }
    lines
}

impl EditorLayout {
    fn new(input: &Textarea, bounds: Bounds<Pixels>, window: &Window) -> Self {
        let placeholder = input.value().is_empty() && !input.options.placeholder.is_empty();
        let text = if placeholder {
            input.options.placeholder.as_ref()
        } else {
            input.value()
        };
        let line_height = window.line_height().max(px(1.));
        let style = window.text_style();
        let lines = shape(
            text,
            (bounds.size.width - px(2.)).max(px(1.)),
            input.composition.as_ref().map(|state| &state.marked),
            placeholder,
            &style,
            window,
        );
        let mut rows = Vec::new();
        let mut offset = 0;
        for (line_index, line) in lines.iter().enumerate() {
            let first_row = rows.len();
            let boundaries = line.wrap_boundaries().iter().map(|boundary| {
                let glyph = &line.runs()[boundary.run_ix].glyphs[boundary.glyph_ix];
                (glyph.index, glyph.position.x)
            });
            let mut start = 0;
            let mut start_x = px(0.);
            for (local_row, (end, end_x)) in boundaries.enumerate() {
                rows.push(VisualRow {
                    visual: None,
                    line: line_index,
                    local_row,
                    line_start: offset,
                    range: offset + start..offset + end,
                    width: (end_x - start_x).max(px(0.)),
                    hard_break: false,
                });
                start = end;
                start_x = end_x;
            }
            let hard_break = text.as_bytes().get(offset + line.len()) == Some(&b'\n');
            rows.push(VisualRow {
                visual: None,
                line: line_index,
                local_row: line.wrap_boundaries().len(),
                line_start: offset,
                range: offset + start..offset + line.len(),
                width: if start == line.len() {
                    px(0.)
                } else if line.wrap_boundaries().is_empty() {
                    line.width()
                } else {
                    line.position_for_index(line.len(), line_height)
                        .map_or(px(0.), |position| position.x.max(px(0.)))
                },
                hard_break,
            });
            if !placeholder
                && let Some(paragraph) =
                    crate::text::visual::VisualParagraph::new(&line.text, line.runs())
            {
                for row in &mut rows[first_row..] {
                    row.visual =
                        paragraph.line(row.range.start - offset..row.range.end - offset, row.width);
                }
            }
            offset += line.len() + usize::from(hard_break);
        }
        Self {
            lines,
            rows,
            bounds,
            line_height,
            scroll: input.scroll,
            align: if input.options.right_to_left {
                TextAlign::Right
            } else {
                style.text_align
            },
            placeholder,
            value: input.value().to_owned(),
        }
    }

    fn max_scroll(&self) -> Pixels {
        (self.rows.len() * self.line_height - self.bounds.size.height).max(px(0.))
    }

    fn row_for(&self, index: usize) -> usize {
        self.rows
            .partition_point(|row| row.range.start <= index)
            .saturating_sub(1)
    }

    fn caret_row(&self, index: usize, upstream: bool) -> usize {
        let row = self.row_for(index);
        if upstream && row > 0 && self.rows[row - 1].range.end == index {
            row - 1
        } else {
            row
        }
    }

    fn row_top(&self, row: usize) -> Pixels {
        self.bounds.top() + row * self.line_height - self.scroll
    }

    fn row_left(&self, row: &VisualRow) -> Pixels {
        let spare = (self.bounds.size.width - px(2.)).max(px(1.)) - row.width;
        match self.align {
            TextAlign::Left => px(0.),
            TextAlign::Center => spare / 2.,
            TextAlign::Right => spare,
        }
    }

    // GPUI 0.3 resets a continuing underline to the paragraph's left
    // edge after a soft wrap, even for centered and right-aligned rows.
    fn underline_origin(&self, index: usize) -> Point<Pixels> {
        let row = &self.rows[index];
        let line = &self.lines[row.line];
        point(
            self.bounds.left() + self.row_left(row),
            self.row_top(index)
                + gpui::underline_y_offset(self.line_height, line.ascent(), line.descent()),
        )
    }

    fn visual_step(&self, caret: usize, upstream: bool, right: bool) -> Option<(usize, bool)> {
        let i = self.caret_row(caret, upstream);
        let row = &self.rows[i];
        let visual = row.visual.as_ref()?;
        if let Some(next) = visual.step(caret - row.range.start, right) {
            return Some((row.range.start + next, next == row.range.len()));
        }
        // At the visual edge, the logical boundary determines the adjacent
        // line. For RTL paragraphs the last byte is on the left.
        if caret == row.range.end {
            Some((
                self.rows.get(i + 1).map_or(caret, |next| next.range.start),
                false,
            ))
        } else {
            Some((
                i.checked_sub(1)
                    .map_or(caret, |prev| self.rows[prev].range.end),
                true,
            ))
        }
    }

    fn x_for(&self, row_index: usize, index: usize) -> Pixels {
        let row = &self.rows[row_index];
        let left = self.row_left(row);
        if let Some(visual) = &row.visual {
            return left + visual.x(index.saturating_sub(row.range.start));
        }
        if index <= row.range.start {
            return left;
        }
        if index >= row.range.end {
            return left + row.width;
        }
        self.lines[row.line]
            .position_for_index(index - row.line_start, self.line_height)
            .map_or(left, |point| left + point.x)
    }

    fn index_at(&self, row: usize, x: Pixels) -> usize {
        if self.placeholder {
            return 0;
        }
        let row = &self.rows[row];
        if let Some(visual) = &row.visual {
            return row.range.start + visual.hit(x - self.row_left(row));
        }
        let position = point(
            x - self.row_left(row),
            row.local_row * self.line_height + self.line_height / 2.,
        );
        let index = self.lines[row.line].closest_index_for_position(position, self.line_height);
        row.line_start + index.unwrap_or_else(|index| index)
    }

    fn hit(&self, position: Point<Pixels>) -> (usize, usize) {
        let row = (((position.y - self.bounds.top() + self.scroll) / self.line_height) as usize)
            .min(self.rows.len() - 1);
        (row, self.index_at(row, position.x - self.bounds.left()))
    }

    fn selection_rects(&self, range: Range<usize>, upstream: bool) -> Vec<Bounds<Pixels>> {
        if range.is_empty() {
            let row = self.caret_row(range.start, upstream);
            return vec![Bounds::new(
                point(
                    self.bounds.left() + self.x_for(row, range.start),
                    self.row_top(row),
                ),
                size(px(1.), self.line_height),
            )];
        }
        let mut rects = Vec::new();
        for (index, row) in self.rows.iter().enumerate() {
            let start = range.start.max(row.range.start);
            let end = range.end.min(row.range.end);
            let newline =
                row.hard_break && range.start <= row.range.end && range.end > row.range.end;
            if start >= end && !newline {
                continue;
            }
            let mut push = |left, width| {
                rects.push(Bounds::new(
                    point(self.bounds.left() + left, self.row_top(index)),
                    size(width, self.line_height),
                ))
            };
            if let Some(visual) = &row.visual {
                for span in visual.spans(start - row.range.start..end - row.range.start) {
                    push(self.row_left(row) + span.start, span.end - span.start);
                }
                if newline {
                    push(self.x_for(index, row.range.end), px(5.));
                }
            } else {
                let x1 = self.x_for(index, start);
                let x2 = self.x_for(index, end);
                push(
                    x1.min(x2),
                    (x2 - x1).abs() + if newline { px(5.) } else { px(0.) },
                );
            }
        }
        rects
    }
}

struct TextSurface(Entity<Textarea>);

impl Element for TextSurface {
    type RequestLayoutState = ();
    type PrepaintState = Option<EditorLayout>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let input = self.0.read(cx);
        let options = &input.options;
        let rows = options.rows.max(1);
        let line_height = window.line_height().max(px(1.));
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        if !options.auto_resize {
            // A fixed-height parent owns the viewport. In an auto-sized
            // field the row count supplies the intrinsic height instead.
            style.size.height = relative(1.).into();
            let node = window.request_measured_layout(style, move |known, _, _, _| {
                size(
                    known.width.unwrap_or_default(),
                    known.height.unwrap_or(rows * line_height),
                )
            });
            return (node, ());
        }
        let text = input.value().to_owned();
        let marked = input.composition.as_ref().map(|state| state.marked.clone());
        let text_style = window.text_style();
        let max_rows = options.max_rows.unwrap_or(usize::MAX).max(rows);

        let node = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                _ => px(240.),
            });
            let lines = shape(
                &text,
                width - px(2.),
                marked.as_ref(),
                false,
                &text_style,
                window,
            );
            let count = lines
                .iter()
                .map(|line| line.wrap_boundaries().len() + 1)
                .sum::<usize>();
            size(
                width,
                known
                    .height
                    .unwrap_or(count.clamp(rows, max_rows) * line_height),
            )
        });
        (node, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        window.with_global_id(
            ("editor-focus-hit", self.0.entity_id()).into(),
            |id, window| {
                crate::parts::track_focus_hit(id, bounds, window, cx);
            },
        );
        let input = self.0.read(cx);
        let mut layout = EditorLayout::new(input, bounds, window);
        if input.reveal_caret && !layout.placeholder {
            let top =
                layout.caret_row(input.document.caret, input.upstream_caret) * layout.line_height;
            layout.scroll = layout.scroll.clamp(
                (top + layout.line_height - bounds.size.height).min(top),
                top,
            );
        }
        layout.scroll = layout.scroll.clamp(px(0.), layout.max_scroll());
        Some(layout)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(layout) = prepaint.take() else {
            return;
        };
        if !self.0.read(cx).disabled() {
            crate::parts::paint_tab_stop(window, cx);
        }
        let input = self.0.read(cx);
        let focused = input.focus.is_focused(window) && !input.disabled();
        if focused {
            window.handle_input(
                &input.focus,
                ElementInputHandler::new(bounds, self.0.clone()),
                cx,
            );
        }
        if input.dragging {
            let entity = self.0.downgrade();
            window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble
                    || event.pressed_button != Some(MouseButton::Left)
                {
                    return;
                }
                let _ = entity.update(cx, |input, cx| {
                    if input.dragging
                        && let Some(layout) = &input.layout
                    {
                        let (row, index) = layout.hit(event.position);
                        let upstream = index == layout.rows[row].range.end;
                        input.select(index, true, window, cx);
                        input.upstream_caret = upstream;
                    }
                });
            });
        }
        let selection = input.document.selection();
        let upstream = input.upstream_caret;
        let mut y = bounds.top() - layout.scroll;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if focused && !selection.is_empty() {
                for rect in layout.selection_rects(selection.clone(), upstream) {
                    window.paint_quad(fill(rect, window.text_style().color.opacity(0.3)));
                }
            }
            for line in &layout.lines {
                let height = line.size(layout.line_height).height;
                if y + height > bounds.top() && y < bounds.bottom() {
                    let _ = line.paint(
                        point(bounds.left(), y),
                        layout.line_height,
                        layout.align,
                        Some(Bounds::new(
                            bounds.origin,
                            size((bounds.size.width - px(2.)).max(px(1.)), height),
                        )),
                        window,
                        cx,
                    );
                }
                y += height;
            }
            let style = window.text_style();
            if let Some(mut underline) = style.underline {
                underline.color.get_or_insert(if layout.placeholder {
                    style.color.opacity(0.55)
                } else {
                    style.color
                });
                for (index, row) in layout.rows.iter().enumerate() {
                    let top = layout.row_top(index);
                    if top >= bounds.bottom() {
                        break;
                    }
                    if row.width > px(0.) && top + layout.line_height > bounds.top() {
                        window.paint_underline(
                            layout.underline_origin(index),
                            row.width,
                            &underline,
                        );
                    }
                }
            }
            if focused && selection.is_empty() {
                for rect in layout.selection_rects(selection, upstream) {
                    window.paint_quad(fill(rect, window.text_style().color));
                }
            }
        });
        self.0.update(cx, |input, _| {
            input.scroll = layout.scroll;
            input.reveal_caret = false;
            input.layout = Some(layout);
        });
    }
}

fn set_accessible_state(node: &mut Node, state: AccessibleState) {
    if state.disabled {
        node.set_disabled();
    }
    if state.read_only {
        node.set_read_only();
    }
    if state.required {
        node.set_required();
    }
    if state.invalid {
        node.set_invalid(Invalid::True);
    }
}

impl Render for Textarea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        if self.focus_listeners.is_none() {
            self.focused = self.focus.is_focused(window);
            self.focus_listeners = Some([
                cx.on_focus(&self.focus, window, |input, _, cx| {
                    input.focused = true;
                    crate::text::notify_editor_focus(cx);
                }),
                cx.on_blur(&self.focus, window, |input, window, cx| {
                    input.focused = false;
                    input.dragging = false;
                    input.finish_composition(window, cx);
                    crate::text::notify_editor_focus(cx);
                }),
            ]);
        }
        let state = self.accessible_state();
        let mut root = div()
            .id("textarea")
            .w_full()
            .when(!self.options.auto_resize, |root| root.h_full())
            .role(Role::MultilineTextInput)
            .aria_label(self.options.label.clone())
            .aria_description(self.options.description.clone())
            .a11y_synthetic_children(move |builder| {
                set_accessible_state(builder.parent_node(), state)
            })
            .aria_value(self.document.text.clone())
            .aria_placeholder(self.options.placeholder.clone())
            .child(TextSurface(cx.entity()));
        if !state.disabled {
            root = root
                .track_focus(&self.focus)
                .tab_stop(true)
                .cursor(CursorStyle::IBeam)
                .on_key_down(
                    cx.listener(|input, event: &gpui::KeyDownEvent, window, cx| {
                        input.keyboard(event, window, cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|input, event: &gpui::MouseDownEvent, window, cx| {
                        if input.disabled() {
                            return;
                        }
                        input.focus.focus(window, cx);
                        window.prevent_default();
                        input.finish_composition(window, cx);
                        if let Some(layout) = &input.layout {
                            let (visual_row, index) = layout.hit(event.position);
                            let upstream = index == layout.rows[visual_row].range.end;
                            if event.click_count >= 3 {
                                let row = &layout.rows[visual_row];
                                input.document.anchor = row.range.start.min(input.value().len());
                                input.select(
                                    row.range.end.min(input.value().len()),
                                    true,
                                    window,
                                    cx,
                                );
                            } else if event.click_count == 2
                                && let Some((start, word)) = input
                                    .value()
                                    .split_word_bound_indices()
                                    .find(|(start, word)| {
                                        (*start..*start + word.len()).contains(&index)
                                    })
                            {
                                let end = start + word.len();
                                input.document.anchor = start;
                                input.select(end, true, window, cx);
                            } else {
                                input.select(index, event.modifiers.shift, window, cx);
                                input.upstream_caret = upstream;
                            }
                            input.dragging = true;
                            input.preferred_x = None;
                        }
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|input, _: &gpui::MouseUpEvent, _, _| {
                        input.dragging = false;
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|input, _: &gpui::MouseUpEvent, _, _| {
                        input.dragging = false;
                    }),
                )
                .on_scroll(cx.listener(|input, event: &gpui::ScrollEvent, _, cx| {
                    if input.disabled() {
                        return;
                    }
                    let Some(layout) = &input.layout else { return };
                    let new = (input.scroll - event.delta.pixel_delta(layout.line_height).y)
                        .clamp(px(0.), layout.max_scroll());
                    if new != input.scroll {
                        input.scroll = new;
                        input.reveal_caret = false;
                        cx.notify();
                        cx.stop_propagation();
                    }
                }));
        }
        if self.editable() {
            let entity = cx.weak_entity();
            root = root.on_a11y_action(Action::SetValue, move |data, window, cx| {
                if let Some(ActionData::Value(value)) = data {
                    let _ = entity.update(cx, |input, cx| {
                        if input.editable() {
                            input.set_value(value.as_ref(), window, cx);
                        }
                    });
                }
            });
        }
        root
    }
}

impl crate::text::NativeEditor for Textarea {
    fn editor_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn editor_text(&self) -> &str {
        self.value()
    }

    fn editor_selection(&self) -> Range<usize> {
        self.document.selection()
    }

    fn editor_bounds(&self, offset: usize) -> Option<Bounds<Pixels>> {
        let layout = self
            .layout
            .as_ref()
            .filter(|layout| layout.value == self.value())?;
        layout
            .selection_rects(offset..offset, self.upstream_caret)
            .into_iter()
            .next()
    }

    fn editor_replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editable() {
            self.replace(range, text, false, window, cx);
        }
    }

    fn editor_snapshot(&self) -> crate::text::EditorSnapshot {
        crate::text::EditorSnapshot {
            text: self.committed_value().to_owned(),
            selection: self.document.selection(),
            focused: self.focused,
            composing: self.composition.is_some(),
            edit: self.editor_edit,
        }
    }

    fn editor_composing(&self) -> bool {
        self.composition.is_some()
    }

    fn editor_submit(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            form.request(window, cx);
        }
    }
}

impl EntityInputHandler for Textarea {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.editable()
    }

    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = byte_range(self.value(), range);
        *adjusted = Some(utf16_range(self.value(), range.clone()));
        Some(self.value()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        ignore_disabled: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        (!self.disabled() || ignore_disabled).then(|| UTF16Selection {
            range: utf16_range(self.value(), self.document.selection()),
            reversed: self.document.caret < self.document.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.disabled() {
            let range = byte_range(self.value(), range);
            self.preferred_x = None;
            self.document.anchor = range.start;
            self.select(range.end, true, window, cx);
        }
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.value().encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|state| utf16_range(self.value(), state.marked.clone()))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_composition(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editable() && !(self.composition.is_some() && matches!(text, "\n" | "\r" | "\r\n"))
        {
            self.replace(self.replacement_range(range), text, true, window, cx);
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
        if !self.editable() {
            return;
        }
        let range = self.replacement_range(range);
        let start = range.start;
        let original = self
            .composition
            .take()
            .map_or_else(|| self.document.clone(), |state| state.original);
        let replacement = normalized(text);
        self.document.replace(range, &replacement);
        if let Some(selected) = selected {
            let offsets = byte_range(text, selected);
            self.document.anchor = start + normalized(&text[..offsets.start]).len();
            self.document.caret = start + normalized(&text[..offsets.end]).len();
        }
        if replacement.is_empty() {
            self.complete_composition(original, Some(window), cx);
        } else {
            self.composition = Some(Composition {
                original,
                marked: start..start + replacement.len(),
            });
            self.refresh(window, cx);
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.selection_bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .next()
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        if layout.value != self.value() {
            return Vec::new();
        }
        layout.selection_rects(byte_range(self.value(), range), self.upstream_caret)
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        if layout.value != self.value() {
            return None;
        }
        layout.bounds.localize(&position)?;
        let index = layout.hit(position).1.min(self.value().len());
        self.value()
            .is_char_boundary(index)
            .then(|| self.value()[..index].encode_utf16().count())
    }
}

#[cfg(test)]
impl crate::forms::FormControl for Textarea {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled == disabled {
            return;
        }
        self.form_disabled = disabled;
        self.dragging = false;
        if let Some(composition) = self.composition.take() {
            self.complete_composition(composition.original, None, cx);
        } else {
            cx.notify();
        }
        if disabled {
            crate::text::blur_disabled_control(&self.focus, Self::disabled, cx);
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.focus.focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.disabled() {
            return Vec::new();
        }
        vec![crate::forms::FormValue::Text(
            self.value().to_owned().into(),
        )]
    }

    fn violations(&self) -> Vec<crate::forms::Violation> {
        use crate::forms::Violation;

        if !self.editable() {
            return Vec::new();
        }
        if self.options.required && self.value().is_empty() {
            vec![Violation::new("valueMissing", "Enter a value")]
        } else if self.options.invalid {
            vec![Violation::new("customError", "Enter a valid value")]
        } else {
            Vec::new()
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        let initial = self.initial.clone();
        if !self.accepts_change(&initial, TextChangeReason::Reset) {
            return;
        }
        let previous = self.replace_document(0..self.value().len(), &initial);
        self.recall.reset();
        self.undo.clear();
        self.redo.clear();
        self.refresh_from_context(cx);
        if previous.text != self.value() {
            self.emit_change(cx);
        }
    }
}

impl crate::agent::Control for Textarea {
    fn name(&self) -> (&str, &str) {
        ("textarea", &self.options.label)
    }

    fn inspect(&self) -> crate::agent::State {
        let value = self.committed_value();
        let mut state = crate::agent::State::writable(value);
        if value.is_empty() && !self.options.placeholder.is_empty() {
            state.properties.insert(
                "placeholder".into(),
                serde_json::Value::String(self.options.placeholder.to_string()),
            );
        }
        if !self.editable() {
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
        match (action, args) {
            ("setValue", [serde_json::Value::String(value)]) if self.editable() => {
                let value = normalized(value);
                if value != self.committed_value()
                    && !allows_text_change(
                        self.value_change.as_ref(),
                        &value,
                        TextChangeReason::Imperative,
                        None,
                    )
                {
                    return Err("Text change canceled".into());
                }
                if !self.controlled && (self.value() != value || self.composition.is_some()) {
                    let previous = self.replace_document(0..self.value().len(), &value);
                    self.refresh_from_context(cx);
                    if self.record_edit(previous) {
                        self.emit_change(cx);
                    }
                }
                Ok(())
            }
            _ => Err("Expected editable text".into()),
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "input")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    struct SubmitForm {
        _form: std::rc::Rc<crate::forms::Form>,
        input: Entity<crate::text::TextInput>,
        area: Entity<Textarea>,
        fields: [Entity<crate::forms::Field>; 2],
    }

    impl Render for SubmitForm {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().flex_col().children(self.fields.clone())
        }
    }

    #[gpui::test]
    fn inherited_field_disabling_preserves_text_owner_state(cx: &mut TestAppContext) {
        use crate::{
            agent::Control,
            forms::{Field, Form, FormControl, FormValue},
            text::TextInput,
        };

        let (root, cx) = cx.add_window_view(|window, cx| {
            let input = cx.new(|cx| {
                let mut input = TextInput::new("Title", window, cx);
                input.set_required(true, cx);
                input
            });
            let area = cx.new(|cx| {
                Textarea::new(
                    TextareaOptions {
                        required: true,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let fields = [
                cx.new(|cx| Field::new("title", "Title", input.clone(), cx)),
                cx.new(|cx| Field::new("body", "Body", area.clone(), cx)),
            ];
            let mut form = Form::new();
            for field in &fields {
                form.register(field.clone());
            }
            input.update(cx, |input, cx| input.focus_handle(cx).focus(window, cx));
            SubmitForm {
                _form: form.into(),
                input,
                area,
                fields,
            }
        });
        let (form, input, area, [title, body]) = root.read_with(cx, |root, _| {
            (
                root._form.clone(),
                root.input.clone(),
                root.area.clone(),
                root.fields.clone(),
            )
        });
        title.update(cx, |field, cx| field.set_disabled(true, cx));
        body.update(cx, |field, cx| field.set_disabled(true, cx));
        cx.update(|window, cx| {
            window.focus_next(cx);
            assert!(window.focused(cx).is_none());
            assert!(form.submit(window, cx).unwrap().is_empty());
        });
        input.update_in(cx, |input, window, cx| {
            assert!(input.inspect().actions.is_empty());
            assert!(input.apply("setValue", &["blocked".into()], cx).is_err());
            input.replace_text_in_range(None, "blocked", window, cx);
            assert!(input.value().is_empty());
            input.set_value("title", cx);
            input.set_disabled(true, cx);
        });
        area.update_in(cx, |area, window, cx| {
            assert!(area.inspect().actions.is_empty());
            assert!(area.apply("setValue", &["blocked".into()], cx).is_err());
            area.replace_and_mark_text_in_range(None, "blocked", None, window, cx);
            assert!(area.value().is_empty());
            area.set_value("body", window, cx);
            area.set_options(
                TextareaOptions {
                    disabled: true,
                    ..Default::default()
                },
                window,
                cx,
            );
        });
        title.update(cx, |field, cx| field.set_disabled(false, cx));
        body.update(cx, |field, cx| field.set_disabled(false, cx));
        assert!(input.read_with(cx, |input, _| input.form_values().is_empty()));
        assert!(area.read_with(cx, |area, _| area.form_values().is_empty()));
        input.update(cx, |input, cx| input.set_disabled(false, cx));
        area.update_in(cx, |area, window, cx| {
            area.set_options(TextareaOptions::default(), window, cx)
        });
        assert_eq!(
            input.read_with(cx, |input, _| input.form_values()),
            vec![FormValue::Text("title".into())]
        );
        assert_eq!(
            area.read_with(cx, |area, _| area.form_values()),
            vec![FormValue::Text("body".into())]
        );
    }

    #[gpui::test]
    fn fieldcontrol_textarea_requests_only_committed_ime_and_restores_on_cancel(
        cx: &mut TestAppContext,
    ) {
        use std::{cell::RefCell, rc::Rc};

        let requests = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|_, cx| Textarea::new(TextareaOptions::default(), cx));
        view.update_in(cx, |area, window, cx| {
            area.set_controlled_value(Some("Ada"), window, cx);
            let requests_for_handler = requests.clone();
            area.on_value_change(move |value, details| {
                requests_for_handler
                    .borrow_mut()
                    .push((value.to_owned(), details.reason));
                if value.is_empty() {
                    details.cancel();
                }
            });
            area.set_value("Grace", window, cx);
            assert_eq!(area.value(), "Ada");
            area.replace_and_mark_text_in_range(None, "日", None, window, cx);
            assert_eq!(area.value(), "Ada日");
            assert_eq!(requests.borrow().len(), 1);
            area.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(area.value(), "Ada");
            area.set_controlled_value(None, window, cx);
            area.clear(window, cx);
            assert_eq!(area.value(), "Ada");
        });
        assert_eq!(
            *requests.borrow(),
            [
                ("Grace".into(), TextChangeReason::Imperative),
                ("Ada日本".into(), TextChangeReason::InputChange),
                ("".into(), TextChangeReason::Imperative),
            ]
        );
    }

    #[gpui::test]
    fn textarea_form_and_agent_share_the_text_and_support_reset(cx: &mut TestAppContext) {
        use crate::{
            agent::Control,
            forms::{FormControl, FormValue},
        };

        let (editor, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: "initial".into(),
                    required: true,
                    ..Default::default()
                },
                cx,
            )
        });
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, cx| assert!(editor.read(cx).focus_handle(cx).is_focused(window)));
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.name().0, "textarea");
            editor
                .apply("setValue", &[serde_json::json!("")], cx)
                .unwrap();
            assert_eq!(editor.violations()[0].code.as_ref(), "valueMissing");
            editor
                .apply("setValue", &[serde_json::json!("line\r\nnext")], cx)
                .unwrap();
            assert_eq!(
                editor.form_values(),
                vec![FormValue::Text("line\nnext".into())]
            );
            assert_eq!(editor.inspect().value, "line\nnext");
            FormControl::reset(editor, cx);
            assert_eq!(editor.value(), "initial");
            editor.options.read_only = true;
            assert!(editor.inspect().actions.is_empty());
            assert!(
                editor
                    .apply("setValue", &[serde_json::json!("blocked")], cx)
                    .is_err()
            );
        });
    }

    struct HistoryMenu {
        area: Entity<Textarea>,
        keys: Vec<String>,
    }

    impl Render for HistoryMenu {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .on_key_down(cx.listener(|menu, event: &gpui::KeyDownEvent, _, _| {
                    menu.keys.push(event.keystroke.key.clone());
                }))
                .child(self.area.clone())
        }
    }

    #[gpui::test]
    fn vetoed_recall_keeps_the_entry_and_emits_only_on_commit(cx: &mut TestAppContext) {
        use std::{
            cell::{Cell, RefCell},
            rc::Rc,
        };

        let (area, cx) = cx.add_window_view(|window, cx| {
            let mut area = Textarea::new(TextareaOptions::default(), cx);
            area.set_history(["first", "last"]);
            let veto = Cell::new(true);
            area.on_value_change(move |value, details| {
                assert_eq!(value, "last");
                assert_eq!(details.reason, TextChangeReason::HistoryKey);
                assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                assert!(
                    matches!(&details.event, Some(InputEvent::Key(e)) if e.keystroke.key == "up")
                );
                if veto.replace(false) {
                    details.cancel();
                }
            });
            area.focus.focus(window, cx);
            area
        });
        let commits = Rc::new(RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _guard = cx.update(|_, cx| {
            cx.subscribe(&area, move |_, event: &TextChanged, _| {
                observed.borrow_mut().push(event.0.clone());
            })
        });
        cx.simulate_keystrokes("up");
        assert!(commits.borrow().is_empty());
        area.read_with(cx, |area, _| assert!(area.value().is_empty()));
        cx.simulate_keystrokes("up");
        assert_eq!(*commits.borrow(), ["last"]);
    }

    #[gpui::test]
    fn textarea_history_leaves_arrows_to_the_open_menu(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| HistoryMenu {
            area: cx.new(|cx| {
                let mut area = Textarea::new(TextareaOptions::default(), cx);
                area.set_history(["one"]);
                area.suspend_history(true);
                area.focus.focus(window, cx);
                area
            }),
            keys: Vec::new(),
        });
        cx.simulate_keystrokes("up");
        let area = menu.read_with(cx, |menu, cx| {
            assert_eq!(menu.keys, ["up"]);
            assert_eq!(menu.area.read(cx).value(), "");
            menu.area.clone()
        });
        area.update(cx, |area, _| area.suspend_history(false));
        cx.simulate_keystrokes("up");
        menu.read_with(cx, |menu, cx| {
            assert_eq!(menu.keys, ["up"]);
            assert_eq!(menu.area.read(cx).value(), "one");
        });
    }

    #[gpui::test]
    fn textarea_agent_checks_the_committed_owner_value(cx: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };

        let (area, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Message".into(),
                    placeholder: "Write here".into(),
                    ..Default::default()
                },
                cx,
            )
        });
        let agent = cx.update(|_, cx| {
            cx.new(|cx| {
                let mut agent = Agent::new(16);
                agent.track(&area, Access::Interactive, cx);
                agent
            })
        });
        let snapshot = |cx: &mut gpui::VisualTestContext| {
            agent.read_with(cx, |agent, cx| agent.snapshot(cx).pop().unwrap().state)
        };
        assert_eq!(snapshot(cx).properties["placeholder"], "Write here");
        area.update_in(cx, |area, window, cx| {
            area.set_controlled_value(Some(""), window, cx)
        });
        let step = AgentStep {
            r#ref: "Message".into(),
            action: "setValue".into(),
            args: vec![serde_json::json!("line\nnext")],
        };
        agent.update(cx, |agent, cx| {
            assert!(agent.act(std::slice::from_ref(&step), cx).is_err());
        });
        assert_eq!(snapshot(cx).value, "");
        area.update_in(cx, |area, window, cx| {
            area.set_controlled_value(None, window, cx)
        });
        agent.update(cx, |agent, cx| assert!(agent.act(&[step], cx).is_ok()));
        let state = snapshot(cx);
        assert_eq!(state.value, "line\nnext");
        assert!(!state.properties.contains_key("placeholder"));
    }

    #[gpui::test]
    fn textarea_auto_resize_follows_native_edits_and_options(cx: &mut TestAppContext) {
        // Mount inside an auto-sized field as in the public Textarea part.
        // The window itself always supplies a definite viewport height.
        struct Field(Entity<Textarea>);
        impl Render for Field {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(div().child(self.0.clone()))
            }
        }
        let (field, cx) = cx.add_window_view(|window, cx| {
            let area = cx.new(|cx| {
                Textarea::new(
                    TextareaOptions {
                        rows: 1,
                        ..Default::default()
                    },
                    cx,
                )
            });
            area.read(cx).focus.clone().focus(window, cx);
            Field(area)
        });
        let area = field.read_with(cx, |field, _| field.0.clone());
        let rows = |cx: &mut gpui::VisualTestContext| {
            area.read_with(cx, |area, _| {
                let layout = area.layout.as_ref().unwrap();
                layout.bounds.size.height / layout.line_height
            })
        };
        let resize = |enabled, cx: &mut gpui::VisualTestContext| {
            area.update_in(cx, |area, window, cx| {
                area.set_options(
                    TextareaOptions {
                        rows: 1,
                        auto_resize: enabled,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            });
            cx.run_until_parked();
        };
        assert_eq!(rows(cx), 1.0);
        cx.simulate_input("one\ntwo");
        assert_eq!(rows(cx), 1.0);
        resize(true, cx);
        assert_eq!(rows(cx), 2.0);
        cx.simulate_input("\nthree");
        assert_eq!(rows(cx), 3.0);
        area.update_in(cx, |area, window, cx| area.set_value("one", window, cx));
        cx.run_until_parked();
        assert_eq!(rows(cx), 1.0);
        area.update_in(cx, |area, window, cx| {
            area.set_controlled_value(Some("one\ntwo"), window, cx)
        });
        cx.run_until_parked();
        assert_eq!(rows(cx), 2.0);
        resize(false, cx);
        assert_eq!(rows(cx), 1.0);
    }

    #[gpui::test]
    fn multiline_editor_uses_the_allocated_height_and_keeps_its_intrinsic_rows(
        cx: &mut TestAppContext,
    ) {
        struct Page(Entity<Textarea>, Option<Pixels>);
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(240.)).line_height(px(20.)).child(
                    div()
                        .when_some(self.1, |field, height| field.h(height))
                        .p(px(4.))
                        .child(self.0.clone()),
                )
            }
        }
        let (page, cx) = cx.add_window_view(|_, cx| {
            Page(
                cx.new(|cx| {
                    Textarea::new(
                        TextareaOptions {
                            default_value: "First\nSecond\nThird\nFourth".into(),
                            ..Default::default()
                        },
                        cx,
                    )
                }),
                None,
            )
        });
        for (height, expected) in [(None, 40.), (Some(px(108.)), 100.), (None, 40.)] {
            page.update(cx, |page, cx| {
                page.1 = height;
                cx.notify();
            });
            crate::testing::settle(cx);
            page.read_with(cx, |page, cx| {
                let area = page.0.read(cx);
                let layout = area.layout.as_ref().unwrap();
                assert_eq!(layout.bounds.size.height, px(expected));
                assert_eq!(layout.max_scroll(), (px(80.) - px(expected)).max(px(0.)));
            });
        }
    }

    #[gpui::test]
    fn multiline_alignment_moves_carets_selection_and_pointer_hits_together(
        cx: &mut TestAppContext,
    ) {
        struct Page(Entity<Textarea>, TextAlign);
        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().w(px(240.)).text_align(self.1).child(self.0.clone())
            }
        }

        let (page, cx) = cx.add_window_view(|window, cx| {
            let area = cx.new(|cx| {
                let mut area = Textarea::new(TextareaOptions::default(), cx);
                area.set_value(
                    "Heading\na row long enough to wrap onto another line",
                    window,
                    cx,
                );
                area
            });
            Page(area, TextAlign::Left)
        });
        for (align, fraction) in [
            (TextAlign::Left, 0.),
            (TextAlign::Center, 0.5),
            (TextAlign::Right, 1.),
            (TextAlign::Left, 0.),
        ] {
            page.update(cx, |page, cx| {
                page.1 = align;
                cx.notify();
            });
            crate::testing::settle(cx);
            page.read_with(cx, |page, cx| {
                let area = page.0.read(cx);
                let layout = area.layout.as_ref().unwrap();
                assert!(layout.rows.len() > 2);
                for (index, row) in layout.rows.iter().enumerate() {
                    let start = row.range.start;
                    let expected = layout.bounds.left()
                        + (layout.bounds.size.width - px(2.) - row.width) * fraction;
                    let caret = layout.selection_rects(start..start, false)[0];
                    assert_eq!(caret.left(), expected);
                    assert_eq!(layout.underline_origin(index).x, expected);
                    let selection = layout.selection_rects(row.range.clone(), false)[0];
                    assert_eq!(selection.left(), expected);
                    assert!((selection.size.width - row.width).abs() < px(0.01));
                    assert_eq!(layout.hit(caret.center()).1, start);
                    assert_eq!(
                        layout.hit(point(selection.right(), caret.center().y)).1,
                        row.range.end
                    );
                }
            });
        }
    }

    // The test context's NoopTextSystem advances every glyph left to right.
    // Exercise real Linux shaping, including fallback fonts and descending x.
    #[cfg(target_os = "linux")]
    #[test]
    fn wrapped_rtl_rows_follow_painted_glyphs_hits_and_ime_bounds() {
        let mut app = TestAppContext::build_with_text_system(
            gpui::TestDispatcher::new(0),
            None,
            gpui_platform::current_platform(true).text_system(),
        );
        let (area, cx) = app.add_window_view(|window, cx| {
            let area = Textarea::new(
                TextareaOptions {
                    right_to_left: true,
                    auto_resize: true,
                    ..Default::default()
                },
                cx,
            );
            area.focus.focus(window, cx);
            area
        });
        cx.simulate_resize(size(px(84.), px(640.)));
        let text = "אבג דהו זחט יכל מנס עפצ קרש תאב\nnext";
        area.update_in(cx, |area, window, cx| {
            area.set_value(text, window, cx);
            area.set_selected_text_range(0..0, window, cx);
        });
        crate::testing::settle(cx);
        area.update_in(cx, |area, window, cx| {
            let layout = area.layout.as_ref().unwrap();
            assert!(layout.rows.len() >= 4, "{:?}", layout.bounds);
            assert_eq!(
                layout.bounds.size.height,
                layout.rows.len() * layout.line_height
            );
            let mut painted = 0;
            for line in &layout.lines {
                let mut wraps = line.wrap_boundaries().iter().peekable();
                let base = layout.rows[painted].line_start;
                for (run_ix, run) in line.runs().iter().enumerate() {
                    for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
                        if wraps
                            .next_if(|b| b.run_ix == run_ix && b.glyph_ix == glyph_ix)
                            .is_some()
                        {
                            painted += 1;
                        }
                        let row = &layout.rows[painted];
                        assert!(
                            row.range.contains(&(base + glyph.index)),
                            "glyph {} outside painted row {painted} {:?}",
                            base + glyph.index,
                            row.range
                        );
                    }
                }
                painted += 1;
            }
            let mut next = 0;
            for row in &layout.rows {
                assert_eq!(row.range.start, next);
                assert!(row.range.end > next);
                assert!(row.width <= layout.bounds.size.width, "{row:?}");
                assert_eq!(row.hard_break, row.range.end == text.find('\n').unwrap());
                next = row.range.end + usize::from(row.hard_break);
            }
            assert_eq!(next, text.len());
            let bounds = layout.bounds;
            let second = &layout.rows[1];
            let at = second.range.start
                + text[second.range.clone()]
                    .chars()
                    .next()
                    .unwrap()
                    .len_utf8();
            let utf16 = text[..at].encode_utf16().count();
            let top = layout.row_top(1);
            let x = bounds.left() + layout.x_for(1, at);
            let caret = area
                .bounds_for_range(utf16..utf16, bounds, window, cx)
                .unwrap();
            assert_eq!(caret.origin, point(x, top));
            assert_eq!(
                area.character_index_for_point(caret.center(), window, cx),
                Some(utf16)
            );
            area.set_selected_text_range(utf16..utf16, window, cx);
        });
        cx.simulate_keystrokes("right right");
        area.update_in(cx, |area, window, cx| {
            let layout = area.layout.as_ref().unwrap();
            assert_eq!(area.document.caret, layout.rows[0].range.end);
            assert!(area.upstream_caret);
            let first = text.split_once('\n').unwrap().0;
            let len = first.encode_utf16().count();
            area.replace_and_mark_text_in_range(Some(0..len), first, Some(0..len), window, cx);
        });
        crate::testing::settle(cx);
        area.update_in(cx, |area, window, cx| {
            let layout = area.layout.as_ref().unwrap();
            let bounds = layout.bounds;
            let tops: Vec<_> = (0..layout.rows.len() - 1)
                .map(|i| layout.row_top(i))
                .collect();
            let marked = area.marked_text_range(window, cx).unwrap();
            let rects = area.selection_bounds_for_range(marked, bounds, window, cx);
            assert_eq!(rects.iter().map(Bounds::top).collect::<Vec<_>>(), tops);
        });
        app.quit();
    }

    #[gpui::test]
    fn plain_arrows_collapse_multiline_selections_in_visual_order(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let area = Textarea::new(TextareaOptions::default(), cx);
            area.focus.focus(window, cx);
            area
        });
        for (text, selection, left, right) in [
            ("אב", 0..2, 4, 0),
            ("aאבגz", 2..3, 5, 3),
            ("aאבגz", 1..4, 1, 7),
            ("ab", 0..2, 0, 2),
            ("אב\nגד", 0..5, 9, 0),
            ("ab\nגד", 0..5, 0, 7),
            ("אב\nab", 0..5, 7, 0),
        ] {
            for (key, expected) in [("left", left), ("right", right)] {
                area.update_in(cx, |area, window, cx| {
                    area.set_value(text, window, cx);
                    area.set_selected_text_range(selection.clone(), window, cx);
                });
                crate::testing::settle(cx);
                cx.simulate_keystrokes(key);
                area.read_with(cx, |area, _| {
                    assert_eq!(
                        area.document.selection(),
                        expected..expected,
                        "{text} {key}"
                    );
                    if !text.contains('\n') {
                        let layout = area.layout.as_ref().unwrap();
                        assert!(layout.x_for(0, left) < layout.x_for(0, right));
                    }
                });
            }
        }
    }

    #[gpui::test]
    fn mixed_direction_arrows_hits_and_selection_share_visual_positions(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let area = Textarea::new(TextareaOptions::default(), cx);
            area.focus.focus(window, cx);
            area
        });
        area.update_in(cx, |area, window, cx| {
            area.set_value("aאבגz", window, cx);
            area.set_selected_text_range(0..0, window, cx);
        });
        crate::testing::settle(cx);
        let mut previous = px(-1.);
        for offset in [1, 5, 3, 7, 8] {
            cx.simulate_keystrokes("right");
            area.read_with(cx, |area, _| {
                assert_eq!(area.document.caret, offset);
                let layout = area.layout.as_ref().unwrap();
                let x = layout.x_for(0, offset);
                assert!(x > previous, "{offset} at {x:?} after {previous:?}");
                assert_eq!(layout.index_at(0, x), offset);
                previous = x;
            });
        }
        cx.simulate_keystrokes("left left");
        area.read_with(cx, |area, _| {
            assert_eq!(area.document.caret, 3);
            let layout = area.layout.as_ref().unwrap();
            let spans = layout.selection_rects(0..3, false);
            assert_eq!(spans.len(), 2);
            assert!(spans[0].right() < spans[1].left());
        });
    }

    #[gpui::test]
    fn rtl_arrows_cross_hard_breaks_in_paragraph_order(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let area = Textarea::new(TextareaOptions::default(), cx);
            area.focus.focus(window, cx);
            area
        });
        area.update_in(cx, |area, window, cx| {
            area.set_value("אב\nגד", window, cx);
            area.set_selected_text_range(0..0, window, cx);
        });
        crate::testing::settle(cx);
        for (key, expected) in [("left", [2, 4, 5, 7, 9]), ("right", [7, 5, 4, 2, 0])] {
            for offset in expected {
                cx.simulate_keystrokes(key);
                area.read_with(cx, |area, _| {
                    assert_eq!(area.document.caret, offset, "{key}")
                });
            }
        }
    }

    #[gpui::test]
    fn history_recalls_only_at_visual_edges_with_a_collapsed_caret(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let mut area = Textarea::new(TextareaOptions::default(), cx);
            area.set_history(["one"]);
            area.focus.focus(window, cx);
            area
        });
        cx.simulate_input("first\nsecond");
        area.update_in(cx, |area, window, cx| {
            area.set_selected_text_range(9..9, window, cx)
        });
        cx.simulate_keystrokes("up");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "first\nsecond"));
        area.update_in(cx, |area, window, cx| {
            area.set_selected_text_range(2..2, window, cx)
        });
        cx.simulate_keystrokes("down");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "first\nsecond"));
        area.update_in(cx, |area, window, cx| {
            area.set_selected_text_range(0..3, window, cx)
        });
        cx.simulate_keystrokes("up");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "first\nsecond"));
        area.update_in(cx, |area, window, cx| {
            area.set_selected_text_range(2..2, window, cx)
        });
        cx.simulate_keystrokes("up");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "one"));
        cx.simulate_keystrokes("down");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "first\nsecond"));
    }

    #[gpui::test]
    fn fieldsubmit_shortcut_without_callback_or_form_inserts_newline(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let area = Textarea::new(
                TextareaOptions {
                    submit_shortcut: Some(TextareaShortcut::Enter),
                    ..Default::default()
                },
                cx,
            );
            area.focus.focus(window, cx);
            area
        });
        cx.simulate_input("draft");
        cx.simulate_keystrokes("enter");
        area.read_with(cx, |area, _| assert_eq!(area.value(), "draft\n"));
    }

    #[gpui::test]
    fn submit_shortcut_reports_the_keystroke_and_value_after_composition(cx: &mut TestAppContext) {
        let submissions = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = submissions.clone();
        let (area, cx) = cx.add_window_view(|window, cx| {
            let mut area = Textarea::new(
                TextareaOptions {
                    submit_shortcut: Some(TextareaShortcut::Enter),
                    ..Default::default()
                },
                cx,
            );
            area.on_submit(move |value, details, _, _| {
                observed
                    .borrow_mut()
                    .push((value.to_owned(), details.clone()))
            });
            area.focus.focus(window, cx);
            area
        });
        cx.simulate_input("draft");
        cx.simulate_keystrokes("shift-enter");
        assert!(submissions.borrow().is_empty());
        area.update_in(cx, |area, window, cx| {
            assert_eq!(area.value(), "draft\n");
            area.replace_and_mark_text_in_range(None, "日", None, window, cx);
        });
        cx.simulate_keystrokes("enter");
        assert!(submissions.borrow().is_empty());
        area.update_in(cx, |area, window, cx| {
            area.replace_text_in_range(None, "日本", window, cx);
        });
        cx.simulate_keystrokes("enter");
        let submissions = submissions.borrow();
        assert_eq!(submissions.len(), 1);
        assert_eq!(submissions[0].0, "draft\n日本");
        assert_eq!(submissions[0].1.event.keystroke.key, "enter");
        assert!(!submissions[0].1.event.keystroke.modifiers.shift);
        area.read_with(cx, |area, _| assert_eq!(area.value(), "draft\n日本"));
    }

    #[gpui::test]
    fn typing_moves_across_lines_and_undoes_native_input(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|window, cx| {
            let area = Textarea::new(TextareaOptions::default(), cx);
            area.focus.focus(window, cx);
            area
        });
        cx.simulate_input("abc");
        cx.simulate_keystrokes("enter");
        cx.simulate_input("def");
        cx.simulate_keystrokes("home up right");
        cx.simulate_input("X");
        cx.update(|_, cx| assert_eq!(area.read(cx).value(), "aXbc\ndef"));
        cx.simulate_keystrokes("secondary-z");
        cx.update(|_, cx| assert_eq!(area.read(cx).value(), "abc\ndef"));
        cx.simulate_keystrokes("secondary-shift-z");
        cx.update(|_, cx| assert_eq!(area.read(cx).value(), "aXbc\ndef"));
    }

    #[gpui::test]
    fn composition_tracks_utf16_and_commits_as_one_undo(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: "a🚀\nb".into(),
                    ..TextareaOptions::default()
                },
                cx,
            )
        });
        cx.update(|window, cx| {
            area.update(cx, |input, cx| {
                input.set_selected_text_range(1..3, window, cx);
                input.replace_and_mark_text_in_range(None, "👩\u{200d}🔬", Some(5..5), window, cx);
                assert_eq!(input.marked_text_range(window, cx), Some(1..6));
                assert_eq!(
                    input.selected_text_range(false, window, cx).unwrap().range,
                    6..6
                );
                input.replace_and_mark_text_in_range(None, "科学", Some(2..2), window, cx);
                input.replace_text_in_range(None, "科学者", window, cx);
                assert_eq!(input.value(), "a科学者\nb");
                input.history(false, window, cx);
                assert_eq!(input.value(), "a🚀\nb");
                assert_eq!(
                    input.selected_text_range(false, window, cx).unwrap().range,
                    1..3
                );
            })
        });
    }

    #[gpui::test]
    fn wrapping_grows_until_the_row_limit_and_reports_accessible_state(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    label: "Message".into(),
                    default_value: "word ".repeat(150),
                    auto_resize: true,
                    max_rows: Some(3),
                    required: true,
                    read_only: true,
                    ..TextareaOptions::default()
                },
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            let layout = area.read(cx).layout.as_ref().expect("textarea was painted");
            assert!(layout.rows.len() > 3);
            assert!(layout.max_scroll() > px(0.));
            assert_eq!(layout.bounds.size.height, 3 * layout.line_height);
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("MultilineTextInput"), "{tree}");
            assert!(tree.contains("Message"), "{tree}");
            let mut node = Node::new(Role::MultilineTextInput);
            set_accessible_state(&mut node, area.read(cx).accessible_state());
            assert!(node.is_read_only());
            assert!(node.is_required());
        });
    }

    #[gpui::test]
    fn pointer_drag_extends_outside_and_clipboard_preserves_line_breaks(cx: &mut TestAppContext) {
        let (area, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: "abc
def
ghi"
                    .into(),
                    ..TextareaOptions::default()
                },
                cx,
            )
        });
        let (origin, outside) = cx.update(|_, cx| {
            let bounds = area.read(cx).layout.as_ref().unwrap().bounds;
            (
                bounds.origin + point(px(0.), px(1.)),
                bounds.bottom_right() + point(px(20.), px(20.)),
            )
        });
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(origin, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(outside, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(outside, MouseButton::Left, modifiers);
        cx.simulate_keystrokes("secondary-c secondary-end secondary-v");
        cx.update(|_, cx| {
            assert_eq!(
                area.read(cx).value(),
                "abc
def
ghiabc
def
ghi"
            )
        });
    }
}
