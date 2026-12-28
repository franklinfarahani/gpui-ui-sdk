//! Upstream `components/token-input/token-input.ts`.
//! Use `to_label(&from_text("Hello", DEFAULT_CODEC))` for the readable text.
//! A GPUI entity owns native input, IME composition, selection and token hosts.
//! Caret positions count scalar values and convert to UTF-16 for the platform.

mod codec;
mod form;
pub use codec::{DEFAULT_CODEC, TokenCodec};
mod api;
use crate::editors::{input_surface, native_input, scalar_offset, scalar_range, utf16_offset};
pub use crate::inputs::TokenSegment;
pub use api::*;
use gpui::{
    AccessibleAction, AnyElement, App, Bounds, ClipboardItem, Context, Entity, EntityInputHandler,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, Render, Role, SharedString, UTF16Selection, Window, div,
    prelude::*, px,
};
use std::ops::Range;
/// The behavior of a deletion key next to a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenDeletion {
    /// Remove the token in one press.
    #[doc(alias = "whole")]
    Whole,
    /// Select the token first. A second press removes it.
    #[doc(alias = "select")]
    Select,
    /// Replace the token with its trigger prefix and label.
    #[doc(alias = "revert")]
    Revert,
}

use crate::text::{Token, TokenPatch};
use crate::{
    inputs::TokenInput as Model,
    kernel::{Cause, ChangeSource},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    future::Future,
    rc::Rc,
    time::Duration,
};
use unicode_segmentation::UnicodeSegmentation;
use web_time::Instant;

const TOKEN_CHAR: char = '\u{fffc}';

/// Why a `TokenInput` value changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenEdit {
    /// Text entry, deletion or composition.
    Input,
    /// Insertion from the clipboard.
    Paste,
    /// Selection removed through the clipboard.
    Cut,
    /// The removal control on a token.
    Remove,
    /// Completion chosen from an external menu.
    Completion,
    /// A programmatic edit.
    Imperative,
    /// An edit was undone.
    Undo,
    /// An undone edit was reapplied.
    Redo,
    /// Restoring the initial value.
    Reset,
}

/// A `TokenInput` edit and the tokens removed by that edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenChanged {
    /// Current value.
    pub value: Vec<TokenSegment>,
    /// How the change occurred.
    pub reason: TokenEdit,
    /// Source of the edit, retained if the owner writes back a canceled proposal.
    pub source: ChangeSource,
    /// Native input type when the change represents text editing.
    pub input_type: Option<&'static str>,
    /// Old tokens whose identity is absent from the new value.
    pub removed: Vec<Token>,
}

/// A submit shortcut dispatched by the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenSubmitted(pub Vec<TokenSegment>);

/// Determines when Enter submits instead of inserting a line break.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TokenSubmitShortcut {
    /// Insert line breaks with Enter.
    #[default]
    None,
    /// Submit on Enter, with Shift+Enter for a line break.
    Enter,
    /// Submit on Command+Enter or Ctrl+Enter.
    ModEnter,
}

const TOKEN_CLIPBOARD_PREFIX: &str = "gpui-ui-sdk/token-input:";

type TokenChangeHandler = dyn Fn(&TokenChanged) -> bool;
type TokenRenderer = dyn Fn(&Token, bool) -> AnyElement;

#[derive(Debug)]
struct Composition {
    original: Model,
    marked: Range<usize>,
}

#[derive(Debug)]
struct CanceledEdit {
    model: Model,
    change: TokenChanged,
}

#[derive(Debug)]
struct ControlledSnapshot {
    model: Model,
    undo: Vec<Model>,
    redo: Vec<Model>,
    group: Option<(&'static str, Instant, usize)>,
}

/// An accessible multiline editor for text interleaved with atomic tokens.
pub struct TokenInput {
    model: Model,
    on_change: Option<Box<TokenChangeHandler>>,
    controlled: bool,
    revision: u64,
    controlled_snapshot: Option<ControlledSnapshot>,
    canceled: Option<CanceledEdit>,
    pending: HashMap<String, gpui::Task<()>>,
    initial: Vec<TokenSegment>,
    label: SharedString,
    placeholder: SharedString,
    focus: FocusHandle,
    disabled: bool,
    owner_disabled: bool,
    form_disabled: bool,
    read_only: bool,
    required: bool,
    completion_open: bool,
    deletion: TokenDeletion,
    revert_prefix: Box<dyn Fn(&Token) -> String>,
    describe: Box<dyn Fn(&Token) -> String>,
    announcement: Option<(u64, String)>,
    render_token: Option<Box<TokenRenderer>>,
    codec: TokenCodec,
    copy_labels: bool,
    submit: TokenSubmitShortcut,
    undo: Vec<Model>,
    redo: Vec<Model>,
    history_limit: usize,
    group_delay: Duration,
    submit_handler: Option<SubmitHandler>,
    removal: Option<TokenRemoveRenderer>,
    slot: Option<TokenSlotRenderer>,
    write_options: Option<TokenInputChangeOptions>,
    value_handler: Option<ValueHandler>,
    form: Option<std::rc::Weak<crate::kernel::PrimitiveInstance<crate::form::FormApi>>>,
    submit_requires_handler: bool,
    form_name: Option<SharedString>,
    form_id: Option<SharedString>,
    group: Option<(&'static str, Instant, usize)>,
    composition: Option<Composition>,
    settled: Vec<(String, Result<TokenPatch, String>)>,
    anchor: usize,
    head: usize,
    dragging: bool,
    next_id: u64,
    geometry: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

impl std::fmt::Debug for TokenInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenInput")
            .field("model", &self.model)
            .field("controlled", &self.controlled)
            .field("revision", &self.revision)
            .field("controlled_snapshot", &self.controlled_snapshot)
            .field("canceled", &self.canceled)
            .field("pending", &self.pending)
            .field("initial", &self.initial)
            .field("label", &self.label)
            .field("placeholder", &self.placeholder)
            .field("focus", &self.focus)
            .field("disabled", &self.disabled)
            .field("owner_disabled", &self.owner_disabled)
            .field("form_disabled", &self.form_disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("completion_open", &self.completion_open)
            .field("deletion", &self.deletion)
            .field("announcement", &self.announcement)
            .field("codec", &self.codec)
            .field("copy_labels", &self.copy_labels)
            .field("submit", &self.submit)
            .field("undo", &self.undo)
            .field("redo", &self.redo)
            .field("history_limit", &self.history_limit)
            .field("group", &self.group)
            .field("composition", &self.composition)
            .field("settled", &self.settled)
            .field("anchor", &self.anchor)
            .field("head", &self.head)
            .field("dragging", &self.dragging)
            .field("next_id", &self.next_id)
            .field("geometry", &self.geometry)
            .finish_non_exhaustive()
    }
}

impl TokenInput {
    /// Creates a multiline editor from text and tokens.
    pub fn new(
        label: impl Into<SharedString>,
        value: Vec<TokenSegment>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        cx.on_focus(&focus, window, |this, _, cx| {
            if this.disabled {
                return;
            }
            this.model.set_focused(true);
            cx.notify();
        })
        .detach();
        cx.on_blur(&focus, window, |this, _, cx| {
            this.commit_mark(cx);
            this.model.set_focused(false);
            this.dragging = false;
            this.group = None;
            cx.notify();
        })
        .detach();
        let mut this = Self {
            model: Model::default(),
            on_change: None,
            controlled: false,
            revision: 0,
            controlled_snapshot: None,
            canceled: None,
            pending: HashMap::new(),
            initial: Vec::new(),
            label: label.into(),
            placeholder: "".into(),
            focus,
            disabled: false,
            owner_disabled: false,
            form_disabled: false,
            read_only: false,
            required: false,
            completion_open: false,
            deletion: TokenDeletion::Whole,
            revert_prefix: Box::new(|_| String::new()),
            describe: Box::new(|token| token.r#type.clone()),
            announcement: None,
            render_token: None,
            codec: TokenCodec::default(),
            copy_labels: false,
            submit: TokenSubmitShortcut::None,
            undo: Vec::new(),
            redo: Vec::new(),
            history_limit: 100,
            group_delay: Duration::from_millis(500),
            submit_handler: None,
            removal: None,
            slot: None,
            write_options: None,
            value_handler: None,
            form: None,
            submit_requires_handler: false,
            form_name: None,
            form_id: None,
            group: None,
            composition: None,
            settled: Vec::new(),
            anchor: 0,
            head: 0,
            dragging: false,
            next_id: 0,
            geometry: Default::default(),
        };
        this.initial = this.normalize(value, Vec::new());
        this.model = Model::new(this.initial.clone());
        this.collapse_tracking();
        this
    }

    /// Sets the placeholder shown when the value is empty.
    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Sets whether the editor can receive focus or user edits.
    #[must_use]
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.owner_disabled = disabled;
        self.disabled = disabled || self.form_disabled;
        self
    }

    /// Sets whether the editor accepts user edits.
    #[must_use]
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Requires a nonempty value for the submit shortcut.
    #[must_use]
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Configures deletion of a token adjacent to the caret.
    #[must_use]
    pub fn with_token_deletion(
        mut self,
        deletion: TokenDeletion,
        prefix: impl Fn(&Token) -> String + 'static,
    ) -> Self {
        self.deletion = deletion;
        self.revert_prefix = Box::new(prefix);
        self
    }

    /// Configures clipboard serialization and whether copy outputs visible labels.
    #[must_use]
    pub fn with_clipboard(mut self, codec: TokenCodec, copy_labels: bool) -> Self {
        self.codec = codec;
        self.copy_labels = copy_labels;
        self
    }

    /// Configures the submit shortcut.
    #[must_use]
    pub fn with_submit_shortcut(mut self, shortcut: TokenSubmitShortcut) -> Self {
        self.submit = shortcut;
        self
    }

    /// Limits the number of undo steps.
    #[must_use]
    pub fn with_history_limit(mut self, steps: usize) -> Self {
        self.history_limit = steps;
        self
    }

    /// Customizes the accessible description of a token.
    #[must_use]
    pub fn with_token_description(mut self, describe: impl Fn(&Token) -> String + 'static) -> Self {
        self.describe = Box::new(describe);
        self
    }

    /// Customizes token contents, receiving whether the token is selected.
    #[must_use]
    pub fn with_token_slot<E: IntoElement>(
        mut self,
        render: impl Fn(&Token, bool) -> E + 'static,
    ) -> Self {
        self.render_token = Some(Box::new(move |token, selected| {
            render(token, selected).into_any_element()
        }));
        self
    }

    /// Pauses submission while an associated completion menu is open.
    pub fn set_completion_open(&mut self, open: bool) {
        self.completion_open = open;
    }

    /// Returns normalized text and tokens in order.
    #[must_use]
    pub fn value(&self) -> Vec<TokenSegment> {
        self.model.value()
    }

    /// Returns the value as clipboard codec text.
    #[must_use]
    pub fn text(&self) -> String {
        self.codec.encode(&self.value())
    }

    /// Returns the visible value, using token labels.
    #[must_use]
    pub fn label_text(&self) -> String {
        labels(&self.value())
    }

    /// Returns text with one U+FFFC placeholder for each atomic token.
    #[must_use]
    pub fn offset_text(&self) -> String {
        self.value()
            .iter()
            .map(|segment| match segment {
                TokenSegment::Text(text) => text.clone(),
                TokenSegment::Token(_) => TOKEN_CHAR.to_string(),
            })
            .collect()
    }

    /// Returns the selection in Unicode scalar offsets, with each token occupying one.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.model.selection()
    }

    /// Selects the given scalar range.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        if self.disabled {
            return;
        }
        self.model.select(range);
        self.collapse_tracking();
        self.group = None;
        cx.notify();
    }

    /// Consults the callback before committing a proposed change. Returning false cancels it.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        handler: impl Fn(&TokenChanged) -> bool + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Requires the owner to write accepted proposals back with [`Self::set_controlled_value`].
    #[must_use]
    pub fn with_controlled_value(mut self) -> Self {
        self.controlled = true;
        self
    }

    /// Applies the owner's value without emitting a change proposal.
    ///
    /// Acknowledging the current proposal preserves its selection and history.
    pub fn set_controlled_value(&mut self, value: Vec<TokenSegment>, cx: &mut Context<Self>) {
        self.revision += 1;
        self.controlled_snapshot = None;
        let value = self.normalize(value, Vec::new());
        let mut next = Model::new(value);
        let canceled = self
            .canceled
            .take()
            .filter(|canceled| canceled.change.value == next.value());
        if let Some(canceled) = &canceled {
            next.select(canceled.model.selection());
        }
        if next.value() == self.value() {
            return;
        }
        if let Some(composition) = self.composition.take() {
            self.model = composition.original;
        }
        next.set_focused(self.model.is_focused());
        let before = std::mem::replace(&mut self.model, next);
        let change = canceled
            .map(|edit| edit.change)
            .unwrap_or_else(|| Self::change(&before, self.value(), TokenEdit::Imperative, None));
        self.record_history(before, None);
        self.collapse_tracking();
        cx.emit(change);
        self.apply_settlements(cx);
        cx.notify();
    }

    /// Returns whether the token is awaiting asynchronous resolution.
    #[must_use]
    pub fn is_token_pending(&self, id: &str) -> bool {
        self.pending.contains_key(id)
            && self
                .value()
                .iter()
                .any(|segment| matches!(segment, TokenSegment::Token(token) if token.id == id))
    }

    /// Inserts a pending token at the selection. A failed resolution removes the token.
    pub fn insert_pending_token(
        &mut self,
        token: Token,
        resolve: impl Future<Output = Result<TokenPatch, String>> + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        self.commit_mark(cx);
        self.insert_pending(self.selection(), token, TokenEdit::Imperative, resolve, cx)
    }

    /// Completes a query with a pending token and closes the completion menu.
    pub fn complete_pending(
        &mut self,
        query: Range<usize>,
        token: Token,
        resolve: impl Future<Output = Result<TokenPatch, String>> + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled || self.read_only {
            return false;
        }
        self.completion_open = false;
        self.commit_mark(cx);
        self.insert_pending(query, token, TokenEdit::Completion, resolve, cx)
    }

    fn insert_pending(
        &mut self,
        range: Range<usize>,
        token: Token,
        reason: TokenEdit,
        resolve: impl Future<Output = Result<TokenPatch, String>> + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut token = token;
        let mut reserved: HashSet<_> = self
            .initial
            .iter()
            .filter_map(|segment| match segment {
                TokenSegment::Token(t) => Some(t.id.clone()),
                _ => None,
            })
            .chain(self.pending.keys().cloned())
            .collect();
        for model in self
            .undo
            .iter()
            .chain(&self.redo)
            .chain(std::iter::once(&self.model))
        {
            for segment in model.value() {
                if let TokenSegment::Token(t) = segment {
                    reserved.insert(t.id);
                }
            }
        }
        while token.id.is_empty() || reserved.contains(&token.id) {
            self.next_id += 1;
            token.id = format!("t{}", self.next_id);
        }
        let id = token.id.clone();
        if !self.insert_spaced(range, token, reason, cx) {
            return false;
        }
        let pending_id = id.clone();
        let task = cx.spawn(async move |editor, cx| {
            let result = resolve.await;
            let _ = editor.update(cx, |editor, cx| {
                editor.settle_pending(&pending_id, result, cx);
            });
        });
        self.pending.insert(id, task);
        true
    }

    fn settle_pending(
        &mut self,
        id: &str,
        result: Result<TokenPatch, String>,
        cx: &mut Context<Self>,
    ) {
        if self.composition.is_some() {
            self.settled.push((id.to_string(), result));
            return;
        }
        let rewrite = |model: &mut Model| match &result {
            Ok(patch) => {
                patch_token(model, id, |token| {
                    if let Some(kind) = &patch.r#type {
                        token.r#type.clone_from(kind);
                    }
                    if let Some(value) = &patch.value {
                        token.value.clone_from(value);
                    }
                    if let Some(label) = &patch.label {
                        token.label.clone_from(label);
                    }
                    if let Some(status) = patch.status {
                        token.status = Some(status);
                    }
                    if let Some(data) = &patch.data {
                        token.data = Some(data.clone());
                    }
                });
            }
            Err(_) => remove_pending_token(model, id),
        };
        self.pending.remove(id);
        for model in self.undo.iter_mut().chain(&mut self.redo) {
            rewrite(model);
        }
        let before = self.model.clone();
        rewrite(&mut self.model);
        self.emit_change(&before, TokenEdit::Imperative, None, cx);
        self.collapse_tracking();
    }

    /// Replaces the entire value as one undoable edit.
    pub fn set_value(&mut self, value: Vec<TokenSegment>, cx: &mut Context<Self>) -> bool {
        self.commit_mark(cx);
        let current = self.value();
        let mut next = Model::new(self.normalize_replacement(value, &current, 0..usize::MAX));
        if next.value() == current {
            return false;
        }
        if let Some(canceled) = self.canceled.as_ref()
            && canceled.change.value == next.value()
        {
            next.select(canceled.model.selection());
        }
        next.set_focused(self.model.is_focused());
        let before = std::mem::replace(&mut self.model, next);
        self.finish_edit(before, TokenEdit::Imperative, None, cx)
    }

    /// Restores the initial value and clears the undo history.
    pub fn reset(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(composition) = self.composition.take() {
            self.model = composition.original;
        }
        let before = self.model.clone();
        self.model = Model::new(self.initial.clone());
        self.model.select(0..0);
        self.model.set_focused(before.is_focused());
        let changed = before.value() != self.value();
        if changed && !self.emit_change(&before, TokenEdit::Reset, None, cx) {
            self.apply_settlements(cx);
            return false;
        }
        if self.controlled && changed {
            let revision = self.revision;
            let editor = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = editor.update(cx, |editor, cx| {
                    if editor.revision != revision && editor.value() == editor.initial {
                        editor.pending.clear();
                        editor.settled.clear();
                    } else {
                        editor.apply_settlements(cx);
                    }
                });
            });
        } else {
            self.pending.clear();
            self.settled.clear();
        }
        self.undo.clear();
        self.redo.clear();
        self.canceled = None;
        self.group = None;
        self.collapse_tracking();
        cx.notify();
        changed
    }

    /// Replaces an explicit range as one undoable edit.
    pub fn replace_range(
        &mut self,
        range: Range<usize>,
        value: Vec<TokenSegment>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.replace(range, value, TokenEdit::Imperative, None, cx)
    }

    /// Inserts one token at the selection, placing the caret after a following space.
    pub fn insert_token(&mut self, token: Token, cx: &mut Context<Self>) -> bool {
        self.insert_spaced(self.selection(), token, TokenEdit::Imperative, cx)
    }

    /// Replaces a trigger query with the chosen token and places the caret after a space.
    pub fn complete(&mut self, query: Range<usize>, token: Token, cx: &mut Context<Self>) -> bool {
        if self.disabled || self.read_only {
            return false;
        }
        self.completion_open = false;
        self.insert_spaced(query, token, TokenEdit::Completion, cx)
    }

    /// Removes a token by identity as one undoable edit.
    pub fn remove_token(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        self.remove(id, TokenEdit::Imperative, cx)
    }

    /// Updates token metadata by identity, retaining the caret and undo position.
    pub fn update_token(&mut self, token: Token, cx: &mut Context<Self>) -> bool {
        self.commit_mark(cx);
        let before = self.model.clone();
        let id = token.id.clone();
        let changed = patch_token(&mut self.model, &id, |current| *current = token.clone());
        if changed && !self.emit_change(&before, TokenEdit::Imperative, None, cx) {
            return false;
        }
        let mut updated = changed;
        for model in self.undo.iter_mut().chain(&mut self.redo) {
            updated |= patch_token(model, &id, |current| *current = token.clone());
        }
        updated
    }

    /// Decodes clipboard text and inserts it over the selection.
    pub fn paste(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.disabled || self.read_only || text.is_empty() {
            return false;
        }
        self.commit_mark(cx);
        let value = (self.codec.parse)(text);
        if value
            .iter()
            .all(|segment| matches!(segment, TokenSegment::Text(text) if text.is_empty()))
        {
            return false;
        }
        self.replace(
            self.selection(),
            value,
            TokenEdit::Paste,
            Some("insertFromPaste"),
            cx,
        )
    }

    fn paste_clipboard(&mut self, item: ClipboardItem, cx: &mut Context<Self>) {
        if let Some(text) = item
            .metadata()
            .and_then(|metadata| metadata.strip_prefix(TOKEN_CLIPBOARD_PREFIX))
        {
            self.paste(text, cx);
        } else if let Some(text) = item.text() {
            self.paste(&text, cx);
        }
    }

    /// Returns whether there is an edit to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        let value = self.value();
        self.undo.iter().any(|model| model.value() != value)
    }

    /// Returns whether an edit can be redone.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        let value = self.value();
        self.redo.iter().any(|model| model.value() != value)
    }

    /// Undoes the last edit.
    pub fn undo(&mut self, cx: &mut Context<Self>) -> bool {
        self.history(false, cx)
    }

    /// Redoes the last undone edit.
    pub fn redo(&mut self, cx: &mut Context<Self>) -> bool {
        self.history(true, cx)
    }

    fn insert_spaced(
        &mut self,
        range: Range<usize>,
        token: Token,
        reason: TokenEdit,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut value = vec![TokenSegment::Token(token)];
        let follows_space = self
            .offset_text()
            .chars()
            .nth(range.start.max(range.end))
            .is_some_and(char::is_whitespace);
        if !follows_space {
            value.push(TokenSegment::Text(" ".into()));
        }
        let changed = self.replace(range, value, reason, None, cx);
        if changed && follows_space {
            let end = self.selection().end + 1;
            self.move_to(end, false, cx);
        }
        changed
    }

    fn remove(&mut self, id: &str, reason: TokenEdit, cx: &mut Context<Self>) -> bool {
        self.commit_mark(cx);
        let before = self.model.clone();
        if self.model.remove_token(id).is_none() {
            return false;
        }
        self.finish_edit(before, reason, None, cx)
    }

    fn normalize(
        &mut self,
        mut value: Vec<TokenSegment>,
        existing: Vec<TokenSegment>,
    ) -> Vec<TokenSegment> {
        let mut reserved: HashSet<_> = value
            .iter()
            .chain(&existing)
            .filter_map(|segment| {
                if let TokenSegment::Token(token) = segment {
                    Some(token.id.clone())
                } else {
                    None
                }
            })
            .chain(self.pending.keys().cloned())
            .collect();
        let mut used: HashSet<_> = existing
            .into_iter()
            .filter_map(|segment| {
                if let TokenSegment::Token(token) = segment {
                    Some(token.id)
                } else {
                    None
                }
            })
            .collect();
        for segment in &mut value {
            if let TokenSegment::Token(token) = segment
                && (token.id.is_empty() || !used.insert(token.id.clone()))
            {
                loop {
                    self.next_id += 1;
                    let id = format!("t{}", self.next_id);
                    if reserved.insert(id.clone()) {
                        token.id = id;
                        break;
                    }
                }
            }
        }
        value
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        value: Vec<TokenSegment>,
        reason: TokenEdit,
        input_type: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.commit_mark(cx);
        let before = self.model.clone();
        self.model.select(range);
        let range = self.selection();
        let value = self.normalize_replacement(value, &self.value(), range);
        let announcement = matches!(reason, TokenEdit::Imperative | TokenEdit::Completion)
            .then(|| {
                value
                    .iter()
                    .filter_map(|segment| match segment {
                        TokenSegment::Token(token) => Some(format!(
                            "Inserted {} {}",
                            (self.describe)(token),
                            token.label
                        )),
                        TokenSegment::Text(_) => None,
                    })
                    .collect::<Vec<_>>()
                    .join(". ")
            })
            .filter(|message| !message.is_empty());
        self.model.replace_selection(value);
        if !self.finish_edit(before, reason, input_type, cx) {
            return false;
        }
        if let Some(message) = announcement {
            let version = self
                .announcement
                .as_ref()
                .map_or(1, |(version, _)| version.wrapping_add(1));
            self.announcement = Some((version, message));
        }
        true
    }

    fn normalize_replacement(
        &mut self,
        value: Vec<TokenSegment>,
        current: &[TokenSegment],
        range: Range<usize>,
    ) -> Vec<TokenSegment> {
        let value = value
            .into_iter()
            .map(|mut segment| {
                if let TokenSegment::Token(token) = &mut segment
                    && self.pending.contains_key(&token.id)
                    && !current.contains(&TokenSegment::Token(token.clone()))
                {
                    token.id.clear();
                }
                segment
            })
            .collect();
        let mut existing = slice(current, 0..range.start);
        existing.extend(slice(current, range.end..usize::MAX));
        self.normalize(value, existing)
    }

    fn finish_edit(
        &mut self,
        before: Model,
        reason: TokenEdit,
        input_type: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.collapse_tracking();
        if !self.emit_change(&before, reason, input_type, cx) {
            self.group = None;
            return false;
        }
        self.record_history(before, input_type);
        true
    }

    fn record_history(&mut self, before: Model, input_type: Option<&'static str>) {
        let group = input_type.filter(|kind| {
            matches!(
                *kind,
                "insertText" | "deleteContentBackward" | "deleteContentForward"
            )
        });
        let now = Instant::now();
        let coalesces = group.is_some_and(|kind| {
            self.group.is_some_and(|(last_kind, at, offset)| {
                last_kind == kind
                    && now.duration_since(at) < self.group_delay
                    && before.selection() == (offset..offset)
            })
        });
        self.group = group.map(|kind| (kind, now, self.selection().end));
        if !coalesces && self.history_limit > 0 {
            if self.undo.len() >= self.history_limit {
                self.undo.remove(0);
            }
            self.undo.push(before);
        }
        self.redo.clear();
    }

    fn change(
        before: &Model,
        value: Vec<TokenSegment>,
        reason: TokenEdit,
        input_type: Option<&'static str>,
    ) -> TokenChanged {
        let previous = before.value();
        let ids: HashSet<_> = value
            .iter()
            .filter_map(|segment| {
                if let TokenSegment::Token(token) = segment {
                    Some(token.id.as_str())
                } else {
                    None
                }
            })
            .collect();
        let removed = previous
            .into_iter()
            .filter_map(|segment| {
                if let TokenSegment::Token(token) = segment
                    && !ids.contains(token.id.as_str())
                {
                    Some(token)
                } else {
                    None
                }
            })
            .collect();
        let source = Cause::current().source.unwrap_or(match reason {
            TokenEdit::Input
            | TokenEdit::Paste
            | TokenEdit::Cut
            | TokenEdit::Undo
            | TokenEdit::Redo => ChangeSource::Keyboard,
            TokenEdit::Remove | TokenEdit::Completion => ChangeSource::Virtual,
            TokenEdit::Imperative | TokenEdit::Reset => ChangeSource::Programmatic,
        });
        TokenChanged {
            value,
            reason,
            input_type,
            removed,
            source,
        }
    }

    fn emit_change(
        &mut self,
        before: &Model,
        reason: TokenEdit,
        input_type: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = self.value();
        cx.notify();
        if before.value() == value {
            return false;
        }
        let change = Self::change(before, value, reason, input_type);
        let writeback = reason == TokenEdit::Imperative
            && change.source == ChangeSource::Programmatic
            && self
                .canceled
                .as_ref()
                .is_some_and(|edit| edit.change.value == change.value);
        let mut details = TokenInputValueChangeDetails::new(&change, self.write_options.as_ref());
        let cause = Cause {
            source: Some(details.source),
            ..Cause::current()
        };
        if self.value_handler.as_ref().is_some_and(|handler| {
            cause.run(|| handler(&change.value, &mut details));
            details.canceled()
        }) || self
            .on_change
            .as_ref()
            .is_some_and(|handler| !cause.run(|| handler(&change)))
        {
            self.canceled = Some(CanceledEdit {
                model: std::mem::replace(&mut self.model, before.clone()),
                change,
            });
            self.collapse_tracking();
            return false;
        }
        let canceled = self.canceled.take();
        cx.emit(if let Some(edit) = canceled.filter(|_| writeback) {
            edit.change
        } else {
            change
        });
        if self.controlled {
            self.revision += 1;
            let revision = self.revision;
            self.controlled_snapshot
                .get_or_insert_with(|| ControlledSnapshot {
                    model: before.clone(),
                    undo: self.undo.clone(),
                    redo: self.redo.clone(),
                    group: self.group,
                });
            let editor = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = editor.update(cx, |editor, cx| {
                    if editor.revision == revision
                        && let Some(snapshot) = editor.controlled_snapshot.take()
                    {
                        editor.model = snapshot.model;
                        editor.undo = snapshot.undo;
                        editor.redo = snapshot.redo;
                        editor.group = snapshot.group;
                        editor.collapse_tracking();
                        cx.notify();
                    }
                });
            });
        }
        true
    }

    fn history(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        self.commit_mark(cx);
        let (source, reason) = if redo {
            (&self.redo, TokenEdit::Redo)
        } else {
            (&self.undo, TokenEdit::Undo)
        };
        let value = self.value();
        let Some(index) = source.iter().rposition(|model| model.value() != value) else {
            return false;
        };
        let mut next = source[index].clone();
        next.set_focused(self.model.is_focused());
        let before = std::mem::replace(&mut self.model, next);
        if !self.emit_change(&before, reason, None, cx) {
            self.model = before;
            self.collapse_tracking();
            return false;
        }
        let (source, destination) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        source.truncate(index);
        destination.push(before);
        self.group = None;
        self.collapse_tracking();
        true
    }

    fn collapse_tracking(&mut self) {
        let range = self.selection();
        self.anchor = range.start;
        self.head = range.end;
    }

    fn move_to(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        self.group = None;
        if !extend {
            self.anchor = index;
        }
        self.head = index;
        self.model
            .select(self.anchor.min(index)..self.anchor.max(index));
        cx.notify();
    }

    fn delete_key(&mut self, backwards: bool, word: bool, line: bool, cx: &mut Context<Self>) {
        let before = self.model.clone();
        let range = self.selection();
        if range.is_empty() {
            let offset = range.start;
            let text = self.offset_text();
            let adjacent = if backwards {
                offset.checked_sub(1)
            } else {
                Some(offset)
            };
            let token = adjacent
                .and_then(|index| slice(&self.value(), index..index + 1).into_iter().next())
                .and_then(|segment| {
                    if let TokenSegment::Token(token) = segment {
                        Some(token)
                    } else {
                        None
                    }
                });
            if let Some(token) = token {
                let prefix = (self.revert_prefix)(&token);
                self.model.delete(backwards, self.deletion, &prefix);
            } else {
                let other = if line {
                    let edge = line_edge(&text, offset, backwards);
                    if edge != offset {
                        edge
                    } else if backwards {
                        offset.saturating_sub(1)
                    } else {
                        (offset + 1).min(text.chars().count())
                    }
                } else if word {
                    word_edge(&text, offset, backwards)
                } else {
                    grapheme_edge(&text, offset, backwards)
                };
                self.model.select(offset.min(other)..offset.max(other));
                self.model.replace_selection(Vec::new());
            }
        } else {
            self.model.replace_selection(Vec::new());
        }
        let kind = match (backwards, word, line) {
            (true, _, true) => "deleteSoftLineBackward",
            (false, _, true) => "deleteSoftLineForward",
            (true, true, _) => "deleteWordBackward",
            (false, true, _) => "deleteWordForward",
            (true, _, _) => "deleteContentBackward",
            (false, _, _) => "deleteContentForward",
        };
        self.finish_edit(before, TokenEdit::Input, Some(kind), cx);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.composition.is_some() {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.completion_open && matches!(key, "enter" | "up" | "down" | "escape") {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let command = modifiers.platform || modifiers.control;
        let editable = !self.read_only;
        match key {
            "a" if command => self.select(0..self.offset_text().chars().count(), cx),
            "c" | "x" if command => {
                let range = self.selection();
                if !range.is_empty() {
                    let value = slice(&self.value(), range.clone());
                    if key == "x" && !editable {
                        return;
                    }
                    let encoded = self.codec.encode(&value);
                    let item = if self.copy_labels {
                        ClipboardItem::new_string_with_metadata(
                            labels(&value),
                            format!("{TOKEN_CLIPBOARD_PREFIX}{encoded}"),
                        )
                    } else {
                        ClipboardItem::new_string(encoded)
                    };
                    cx.write_to_clipboard(item);
                    if key == "x" {
                        self.replace(range, Vec::new(), TokenEdit::Cut, Some("deleteByCut"), cx);
                    }
                }
            }
            "v" if command && editable => {
                if let Some(item) = cx.read_from_clipboard() {
                    self.paste_clipboard(item, cx);
                }
            }
            "z" if command && editable => {
                self.history(modifiers.shift, cx);
            }
            "y" if command && editable => {
                self.redo(cx);
            }
            "b" | "i" | "u" if command => {}
            "backspace" | "delete" if editable => {
                self.delete_key(
                    key == "backspace",
                    modifiers.control || modifiers.alt,
                    modifiers.platform,
                    cx,
                );
            }
            "left" | "right" | "up" | "down" | "home" | "end" => {
                let backwards = matches!(key, "left" | "up" | "home");
                let range = self.selection();
                let text = self.offset_text();
                let target = match key {
                    "up" | "down" => self.vertical_target(backwards),
                    "home" | "end" if command => {
                        if backwards {
                            0
                        } else {
                            text.chars().count()
                        }
                    }
                    "home" | "end" => line_edge(&text, self.head, backwards),
                    _ if !modifiers.shift && !range.is_empty() => {
                        if backwards {
                            range.start
                        } else {
                            range.end
                        }
                    }
                    _ if modifiers.platform => line_edge(&text, self.head, backwards),
                    _ if modifiers.control || modifiers.alt => {
                        word_edge(&text, self.head, backwards)
                    }
                    _ => grapheme_edge(&text, self.head, backwards),
                };
                self.move_to(target, modifiers.shift, cx);
            }
            "enter" if editable => {
                let form = self.form.as_ref().and_then(std::rc::Weak::upgrade);
                let submit_modifier = if crate::platform::is_apple(cx) {
                    modifiers.platform
                } else {
                    modifiers.control
                };
                let submit = (!self.submit_requires_handler
                    || form.is_some()
                    || self.submit_handler.is_some())
                    && !modifiers.shift
                    && match self.submit {
                        TokenSubmitShortcut::None => false,
                        TokenSubmitShortcut::Enter => !submit_modifier && !modifiers.alt,
                        TokenSubmitShortcut::ModEnter => submit_modifier,
                    };
                if submit {
                    let value = self.value();
                    if let Some(handler) = &self.submit_handler {
                        handler(
                            &value,
                            &TokenInputSubmitDetails {
                                event: event.clone(),
                            },
                        );
                        cx.emit(TokenSubmitted(value));
                    } else {
                        if !self.required || !value.is_empty() {
                            cx.emit(TokenSubmitted(value));
                        }
                        if let Some(form) = form {
                            window.defer(cx, move |window, cx| form.request_submit(window, cx));
                        }
                    }
                } else {
                    self.replace(
                        self.selection(),
                        vec![TokenSegment::Text("\n".into())],
                        TokenEdit::Input,
                        Some("insertLineBreak"),
                        cx,
                    );
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn selection_reversed(&self) -> bool {
        self.head < self.anchor
    }

    fn marked_range(&self) -> Option<Range<usize>> {
        self.composition
            .as_ref()
            .map(|composition| composition.marked.clone())
    }

    fn apply_settlements(&mut self, cx: &mut Context<Self>) {
        for (id, result) in std::mem::take(&mut self.settled) {
            self.settle_pending(&id, result, cx);
        }
    }

    fn commit_mark(&mut self, cx: &mut Context<Self>) {
        if let Some(composition) = self.composition.take() {
            self.finish_edit(
                composition.original,
                TokenEdit::Input,
                Some("insertCompositionText"),
                cx,
            );
            self.apply_settlements(cx);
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
        let composition = self.composition.take();
        let composing = composition.is_some();
        let explicit = range.is_some();
        let range = range
            .or_else(|| {
                composition
                    .as_ref()
                    .map(|composition| composition.marked.clone())
            })
            .unwrap_or_else(|| self.selection());
        let original =
            composition.map_or_else(|| self.model.clone(), |composition| composition.original);
        if composing && !explicit && text.is_empty() && marked.is_none() {
            self.model = original;
            self.collapse_tracking();
            self.group = None;
            self.apply_settlements(cx);
            cx.notify();
            return;
        }
        self.model.select(range);
        let range = self.selection();
        let start = range.start;
        self.model
            .replace_selection(vec![TokenSegment::Text(text.into())]);
        if let Some(selected) = marked {
            self.model
                .select(start + selected.start..start + selected.end);
            self.composition = Some(Composition {
                original,
                marked: start..start + text.chars().count(),
            });
            self.collapse_tracking();
            cx.notify();
        } else {
            let input_type = if composing {
                "insertCompositionText"
            } else {
                "insertText"
            };
            self.finish_edit(original, TokenEdit::Input, Some(input_type), cx);
            self.apply_settlements(cx);
        }
    }

    /// Window-space insertion point, including the trailing caret cell.
    pub(crate) fn caret_bounds(&self) -> Option<Bounds<Pixels>> {
        let cells = self.geometry.borrow();
        let mut caret = if let Some(cell) = cells.get(self.head) {
            *cell
        } else {
            let mut last = *cells.last()?;
            last.origin.x = last.right();
            last
        };
        caret.size.width = px(1.);
        Some(caret)
    }

    fn pointer_index(&self, point: Point<Pixels>) -> usize {
        let bounds = self.geometry.borrow();
        let nearest = bounds.iter().enumerate().min_by_key(|(_, bounds)| {
            let y = (point.y - bounds.center().y).abs();
            let x = (point.x - bounds.center().x).abs();
            (y, x)
        });
        let Some((index, cell)) = nearest else {
            return 0;
        };
        if point.x > cell.center().x {
            bounds
                .iter()
                .skip(index + 1)
                .position(|next| next != cell)
                .map_or(bounds.len().saturating_sub(1), |next| index + next + 1)
        } else {
            bounds
                .iter()
                .position(|bounds| bounds == cell)
                .unwrap_or(index)
        }
    }

    fn vertical_target(&self, backwards: bool) -> usize {
        let bounds = self.geometry.borrow();
        let Some(current) = bounds.get(self.head) else {
            return self.head;
        };
        let row = bounds
            .iter()
            .filter_map(|candidate| {
                let offset = candidate.top() - current.top();
                (if backwards {
                    offset < px(-4.)
                } else {
                    offset > px(4.)
                })
                .then_some(offset.abs())
            })
            .min();
        let Some(distance) = row else {
            return self.head;
        };
        let y = current.top() + if backwards { -distance } else { distance };
        bounds
            .iter()
            .enumerate()
            .filter(|(_, bounds)| (bounds.top() - y).abs() < px(4.))
            .min_by_key(|(_, bounds)| (bounds.left() - current.left()).abs())
            .map_or(self.head, |(index, _)| index)
    }
}

fn labels(value: &[TokenSegment]) -> String {
    value
        .iter()
        .map(|segment| match segment {
            TokenSegment::Text(text) => text.as_str(),
            TokenSegment::Token(token) => token.label.as_str(),
        })
        .collect()
}

fn slice(value: &[TokenSegment], range: Range<usize>) -> Vec<TokenSegment> {
    let mut result = Vec::new();
    let mut offset = 0;
    for segment in value {
        match segment {
            TokenSegment::Token(token) => {
                if range.contains(&offset) {
                    result.push(TokenSegment::Token(token.clone()));
                }
                offset += 1;
            }
            TokenSegment::Text(text) => {
                let len = text.chars().count();
                let start = range.start.saturating_sub(offset).min(len);
                let end = range.end.saturating_sub(offset).min(len);
                if start < end {
                    result.push(TokenSegment::Text(
                        text.chars().skip(start).take(end - start).collect(),
                    ));
                }
                offset += len;
            }
        }
        if offset >= range.end {
            break;
        }
    }
    result
}

fn grapheme_edge(text: &str, offset: usize, backwards: bool) -> usize {
    let mut at = 0;
    for grapheme in text.split_inclusive(TOKEN_CHAR).flat_map(|run| {
        let text = run.strip_suffix(TOKEN_CHAR).unwrap_or(run);
        text.graphemes(true)
            .chain((text != run).then_some("\u{fffc}"))
    }) {
        let next = at + grapheme.chars().count();
        if (backwards && next >= offset) || (!backwards && next > offset) {
            return if backwards { at } else { next };
        }
        at = next;
    }
    at
}

fn word_edge(text: &str, offset: usize, backwards: bool) -> usize {
    let chars: Vec<_> = text.chars().collect();
    let mut at = offset;
    let get = |at: usize| {
        if backwards {
            at.checked_sub(1).and_then(|i| chars.get(i))
        } else {
            chars.get(at)
        }
    };
    let step = |at| if backwards { at - 1 } else { at + 1 };
    if get(at) == Some(&TOKEN_CHAR) {
        return step(at);
    }
    while get(at).is_some_and(|ch| ch.is_whitespace() && *ch != '\n') {
        at = step(at);
    }
    while get(at).is_some_and(|ch| !ch.is_whitespace() && *ch != TOKEN_CHAR) {
        at = step(at);
    }
    if at == offset && get(at).is_some() {
        step(at)
    } else {
        at
    }
}

fn line_edge(text: &str, offset: usize, backwards: bool) -> usize {
    let chars: Vec<_> = text.chars().collect();
    if backwards {
        chars[..offset]
            .iter()
            .rposition(|&ch| ch == '\n')
            .map_or(0, |at| at + 1)
    } else {
        chars[offset..]
            .iter()
            .position(|&ch| ch == '\n')
            .map_or(chars.len(), |at| offset + at)
    }
}

native_input!(TokenInput);

impl EventEmitter<TokenChanged> for TokenInput {}
impl EventEmitter<TokenSubmitted> for TokenInput {}

impl Focusable for TokenInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TokenInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = window.text_style().color;
        let line_height = window.line_height();
        let value = self.value();
        let selection = self.selection();
        let focused = !self.disabled && self.focus.is_focused(window);
        let marked = self.marked_range();
        let editable = !self.disabled && !self.read_only;
        let mut items = Vec::new();
        let mut lengths = Vec::new();
        let mut offset = 0;
        for segment in &value {
            match segment {
                TokenSegment::Text(text) => {
                    for grapheme in text.graphemes(true) {
                        let len = grapheme.chars().count();
                        let selected = selection.start < offset + len && selection.end > offset;
                        let composing = marked
                            .as_ref()
                            .is_some_and(|range| range.start < offset + len && range.end > offset);
                        let newline = grapheme.ends_with('\n');
                        let cell = div()
                            .relative()
                            .flex()
                            .items_center()
                            .min_h(line_height)
                            .flex_none()
                            .when(selected && focused, |div| div.bg(ink.opacity(0.2)))
                            .when(composing, |div| div.border_b_1().border_color(ink))
                            .when(
                                focused && selection.is_empty() && offset == self.head,
                                |div| div.child(caret(ink)),
                            )
                            .when(newline, |div| div.min_w(line_height / 4.).flex_grow(1.))
                            .child(
                                if newline {
                                    ""
                                } else if grapheme == " " {
                                    "\u{a0}"
                                } else if grapheme == "\t" {
                                    "\u{a0}\u{a0}\u{a0}\u{a0}"
                                } else {
                                    grapheme
                                }
                                .to_string(),
                            );
                        items.push(cell.into_any_element());
                        lengths.push(len);
                        if newline {
                            items.push(div().w_full().h(px(0.)).flex_none().into_any_element());
                            lengths.push(0);
                        }
                        offset += len;
                    }
                }
                TokenSegment::Token(token) => {
                    let selected = selection.contains(&offset);
                    let mut description = (self.describe)(token);
                    if self.pending.contains_key(&token.id) {
                        description.push_str(", loading");
                    }
                    let token_id = token.id.clone();
                    let action_id = token.id.clone();
                    let editor = cx.weak_entity();
                    let state = TokenInputTokenState {
                        token: token.clone(),
                        selected,
                        disabled: self.disabled,
                        read_only: self.read_only,
                        pending: self.pending.contains_key(&token.id)
                            || token.status == Some(crate::text::TokenStatus::Pending),
                        unresolved: token.status == Some(crate::text::TokenStatus::Unresolved),
                    };
                    let content = if let Some(render) = &self.slot {
                        render(&state)
                    } else if let Some(render) = &self.render_token {
                        render(token, selected)
                    } else {
                        token.label.clone().into_any_element()
                    };
                    let removal = self
                        .removal
                        .as_ref()
                        .filter(|_| editable)
                        .map(|render| render(token));
                    let chip = div()
                        .id(("token", offset))
                        .role(Role::Group)
                        .aria_label(token.label.clone())
                        .aria_description(description)
                        .flex()
                        .items_center()
                        .child(content)
                        .when_some(removal, |chip, removal| {
                            chip.child(
                                div()
                                    .id("remove")
                                    .role(Role::Button)
                                    .aria_label(format!("Remove {}", token.label))
                                    .debug_selector({
                                        let id = token.id.clone();
                                        move || format!("token-remove-{id}")
                                    })
                                    .cursor_pointer()
                                    .child(removal)
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.disabled || this.read_only {
                                            return;
                                        }
                                        this.focus.focus(window, cx);
                                        this.remove(&token_id, TokenEdit::Remove, cx);
                                        cx.stop_propagation();
                                    }))
                                    .on_a11y_action(
                                        AccessibleAction::Click,
                                        move |_, window, cx| {
                                            let _ = editor.update(cx, |this, cx| {
                                                if this.disabled || this.read_only {
                                                    return;
                                                }
                                                this.focus.focus(window, cx);
                                                this.remove(&action_id, TokenEdit::Remove, cx);
                                            });
                                        },
                                    ),
                            )
                        });
                    items.push(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .min_h(line_height)
                            .flex_none()
                            .when(
                                focused && selection.is_empty() && offset == self.head,
                                |div| div.child(caret(ink)),
                            )
                            .child(chip)
                            .into_any_element(),
                    );
                    lengths.push(1);
                    offset += 1;
                }
            }
        }
        items.push(
            div()
                .relative()
                .flex_none()
                .w(px(2.))
                .min_h(line_height)
                .when(
                    focused && selection.is_empty() && self.head == offset,
                    |div| div.child(caret(ink)),
                )
                .into_any_element(),
        );
        lengths.push(1);

        let geometry = self.geometry.clone();
        let focus = self.focus.clone();
        let editor = cx.weak_entity();
        let announcement = self.announcement.clone();
        let (disabled, read_only) = (self.disabled, self.read_only);
        div()
            .id("token-input")
            .a11y_synthetic_children(move |builder| {
                if disabled {
                    builder.parent_node().set_disabled();
                }
                if read_only {
                    builder.parent_node().set_read_only();
                }
                if let Some((version, message)) = announcement {
                    let mut node = gpui::accesskit::Node::new(Role::Status);
                    node.set_live(gpui::accesskit::Live::Polite);
                    node.set_live_atomic();
                    node.set_label(message);
                    builder.push_child(builder.synthetic_node_id(("token-insert", version)), node);
                }
            })
            .relative()
            .w_full()
            .cursor_text()
            .when(!self.disabled, |div| div.track_focus(&focus).tab_stop(true))
            .role(Role::MultilineTextInput)
            .aria_label(self.label.clone())
            .aria_placeholder(self.placeholder.clone())
            .aria_value(labels(&value))
            .on_a11y_action(AccessibleAction::Focus, move |_, window, cx| {
                let _ = editor.update(cx, |this, cx| {
                    if !this.disabled {
                        this.focus.focus(window, cx);
                    }
                });
            })
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if this.disabled {
                        return;
                    }
                    this.commit_mark(cx);
                    this.focus.focus(window, cx);
                    let index = this.pointer_index(event.position);
                    this.move_to(index, event.modifiers.shift, cx);
                    if event.click_count >= 2 {
                        let text = this.offset_text();
                        let start = word_edge(&text, index, true);
                        let end = word_edge(&text, index, false);
                        this.select(start..end, cx);
                    }
                    this.dragging = true;
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.dragging && event.dragging() {
                    let index = this.pointer_index(event.position);
                    this.move_to(index, true, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .when(!self.disabled, |div| {
                div.child(input_surface(cx.entity(), focus))
            })
            .when(value.is_empty(), |root| {
                root.child(
                    div()
                        .absolute()
                        .top(px(0.))
                        .left(px(0.))
                        .child(self.placeholder.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .on_children_prepainted(move |children, _, _| {
                        let mut bounds = geometry.borrow_mut();
                        bounds.clear();
                        for (rect, len) in children.iter().zip(&lengths) {
                            bounds.extend(std::iter::repeat_n(*rect, *len));
                        }
                    })
                    .children(items),
            )
    }
}

fn caret(ink: gpui::Hsla) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(px(1.))
        .bg(ink)
}

fn remove_pending_token(model: &mut Model, id: &str) {
    let mut offset = 0;
    for segment in model.value() {
        match segment {
            TokenSegment::Text(text) => offset += text.chars().count(),
            TokenSegment::Token(token) if token.id == id => {
                let selection = model.selection();
                let adjust = |point| point - usize::from(point > offset);
                model.remove_token(id);
                model.select(adjust(selection.start)..adjust(selection.end));
                break;
            }
            TokenSegment::Token(_) => offset += 1,
        }
    }
}

fn patch_token(model: &mut Model, id: &str, patch: impl FnOnce(&mut Token)) -> bool {
    let mut value = model.value();
    let Some(token) = value.iter_mut().find_map(|segment| match segment {
        TokenSegment::Token(token) if token.id == id => Some(token),
        _ => None,
    }) else {
        return false;
    };
    patch(token);
    let mut next = Model::new(value);
    next.set_focused(model.is_focused());
    next.select(model.selection());
    *model = next;
    true
}

fn agent_segment(value: &serde_json::Value) -> Option<TokenSegment> {
    if let Some(text) = value.as_str() {
        return Some(TokenSegment::Text(text.into()));
    }
    let token = value.as_object()?;
    Some(TokenSegment::Token(Token {
        id: match token.get("id") {
            Some(id) => id.as_str()?.into(),
            None => String::new(),
        },
        r#type: token.get("type")?.as_str()?.into(),
        value: token.get("value")?.as_str()?.into(),
        label: token.get("label")?.as_str()?.into(),
        ..Token::default()
    }))
}

fn agent_segments(value: &[serde_json::Value]) -> Result<Vec<TokenSegment>, String> {
    value
        .iter()
        .map(agent_segment)
        .collect::<Option<_>>()
        .ok_or_else(|| "Expected text or tokens with a type, value, and label".into())
}

impl crate::agent::Control for TokenInput {
    fn name(&self) -> (&str, &str) {
        ("token-input", &self.label)
    }

    fn resolve_choice(&self, value: &serde_json::Value) -> Result<serde_json::Value, String> {
        if let Some(parts) = value.as_array() {
            Ok(self
                .codec
                .encode(&Model::new(agent_segments(parts)?).value())
                .into())
        } else {
            Ok(value.clone())
        }
    }

    fn inspect(&self) -> crate::agent::State {
        let value = self
            .composition
            .as_ref()
            .map_or_else(|| self.value(), |edit| edit.original.value());
        let mut state = crate::agent::State::writable(self.codec.encode(&value));
        state
            .properties
            .insert("disabled".into(), (self.disabled || self.read_only).into());
        state
            .properties
            .insert("readOnly".into(), self.read_only.into());
        if value.is_empty() && !self.placeholder.is_empty() {
            state
                .properties
                .insert("placeholder".into(), self.placeholder.to_string().into());
        }
        if self.disabled || self.read_only {
            state.actions.clear();
        } else {
            state.actions.extend(["insert", "removeToken", "clear"]);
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
        use serde_json::Value;

        if self.disabled || self.read_only {
            return Err("Token input is not editable".into());
        }
        let changed = match (action, args) {
            ("setValue", [Value::String(text)]) => {
                if self.composition.is_none() && self.text() == *text {
                    return Ok(());
                }
                let value = (self.codec.parse)(text);
                self.set_value(value, cx)
            }
            ("setValue", [Value::Array(values)]) => {
                let value = agent_segments(values)?;
                if self.composition.is_none() && self.value() == Model::new(value.clone()).value() {
                    return Ok(());
                }
                self.set_value(value, cx)
            }
            ("insert", [content]) => {
                let value = match content {
                    Value::Array(values) => agent_segments(values)?,
                    value => agent_segments(std::slice::from_ref(value))?,
                };
                let value = Model::new(value).value();
                match value.as_slice() {
                    [] => return Ok(()),
                    [TokenSegment::Token(token)] => self.insert_token(token.clone(), cx),
                    _ => self.replace_range(self.selection(), value, cx),
                }
            }
            ("removeToken", [Value::String(id)]) => self.remove_token(id, cx),
            ("clear", []) => {
                if self.value().is_empty() && self.composition.is_none() {
                    return Ok(());
                }
                self.set_value(Vec::new(), cx)
            }
            _ => {
                return Err("Expected setValue, insert, removeToken with an ID, or clear".into());
            }
        };
        if changed {
            Ok(())
        } else {
            Err("Token edit did not take".into())
        }
    }
}

impl crate::forms::FormControl for TokenInput {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.form_disabled == disabled {
            return;
        }
        self.form_disabled = disabled;
        self.disabled = self.owner_disabled || disabled;
        if self.disabled {
            self.commit_mark(cx);
            self.dragging = false;
            self.group = None;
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

    #[cfg(test)]
    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        if self.disabled {
            return Vec::new();
        }
        vec![crate::forms::FormValue::Text(self.text().into())]
    }

    #[cfg(test)]
    fn violations(&self) -> Vec<crate::forms::Violation> {
        if self.required && !self.disabled && !self.read_only && self.value().is_empty() {
            vec![crate::forms::Violation::new(
                "valueMissing",
                "Enter a value",
            )]
        } else {
            Vec::new()
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        TokenInput::reset(self, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "token_input")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::{cell::RefCell, rc::Rc};

    struct TokenForm {
        editor: Entity<TokenInput>,
        invalid: Rc<std::cell::Cell<bool>>,
        submitted: Rc<RefCell<Vec<crate::form::FormData>>>,
    }

    impl Render for TokenForm {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use crate::{
                field::{Field, FieldError},
                form::Form,
            };

            let invalid = self.invalid.clone();
            let submitted = self.submitted.clone();
            Form::new()
                .on_submit(move |data, _, _| submitted.borrow_mut().push(data.clone()))
                .child(
                    Field::new()
                        .name("prompt")
                        .with_state(move |element, state| {
                            invalid.set(state.invalid);
                            element
                        })
                        .child(TokenInputEditor(self.editor.clone()))
                        .child(FieldError::new()),
                )
        }
    }

    #[gpui::test]
    fn mounted_token_editor_guards_input_and_agent_under_both_disable_sources(
        app: &mut TestAppContext,
    ) {
        use crate::{
            agent::{Access, Agent},
            field::FieldSet,
            page::AgentStep,
        };
        use serde_json::json;

        struct Tags {
            editor: Entity<TokenInput>,
            inherited: bool,
        }

        impl Render for Tags {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                FieldSet::new().disabled(self.inherited).child(
                    div()
                        .w(px(180.))
                        .debug_selector(|| "mounted-tags-editor".into())
                        .child(TokenInputEditor(self.editor.clone())),
                )
            }
        }

        for direct in [true, false] {
            let mut page = crate::testing::mount(app, |window, cx| Tags {
                editor: cx.new(|cx| {
                    TokenInput::new("Tags", Vec::new(), window, cx).with_disabled(direct)
                }),
                inherited: !direct,
            });
            let editor = page.read(|tags, _, _| tags.editor.clone());
            let view = page.root().clone();
            let cx = page.context();
            let agent = cx.new(|cx| {
                let mut agent = Agent::new(8);
                agent.track(&editor, Access::Interactive, cx);
                agent
            });

            for inherited in [!direct, direct, !direct] {
                view.update(cx, |tags, cx| {
                    tags.inherited = inherited;
                    cx.notify();
                });
                crate::testing::settle(cx);
                let disabled = direct || inherited;
                let point = cx.debug_bounds("mounted-tags-editor").unwrap().center();
                cx.simulate_click(point, gpui::Modifiers::none());
                crate::testing::settle(cx);
                editor.update_in(cx, |editor, window, cx| {
                    assert_eq!(editor.focus.is_rendered(window), !disabled);
                    assert_eq!(editor.focus.is_focused(window), !disabled);
                    assert_eq!(editor.accepts_text_input(window, cx), !disabled);
                });
                cx.simulate_input("native");
                crate::testing::settle(cx);
                assert_eq!(
                    editor.read_with(cx, |editor, _| editor.text()),
                    if disabled { "" } else { "native" }
                );
                agent.update(cx, |agent, cx| {
                    let snapshot = agent.snapshot(cx);
                    assert_eq!(snapshot.len(), 1);
                    assert_eq!(snapshot[0].state.properties["disabled"], disabled);
                    assert_eq!(snapshot[0].state.actions.is_empty(), disabled);
                    let set = |value| AgentStep {
                        r#ref: "Tags".into(),
                        action: "setValue".into(),
                        args: vec![json!(value)],
                    };
                    let result = agent.act(&[set("agent")], cx);
                    assert_eq!(result.is_err(), disabled);
                    assert_eq!(editor.read(cx).text(), if disabled { "" } else { "agent" });
                    if !disabled {
                        agent.act(&[set("")], cx).unwrap();
                    }
                });
            }
        }
    }

    #[gpui::test]
    fn token_submit_routes_required_validation_and_form_values(cx: &mut TestAppContext) {
        let mut page = crate::testing::mount(cx, |window, cx| TokenForm {
            editor: cx.new(|cx| {
                TokenInput::bind(
                    "Prompt",
                    TokenInputOptions {
                        required: true,
                        ..Default::default()
                    },
                    Default::default(),
                    window,
                    cx,
                )
            }),
            invalid: Rc::default(),
            submitted: Rc::default(),
        });
        let (editor, invalid, submitted) = page.read(|host, _, _| {
            (
                host.editor.clone(),
                host.invalid.clone(),
                host.submitted.clone(),
            )
        });
        page.context()
            .update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        assert!(!invalid.get());

        page.keys("enter");
        assert!(invalid.get());
        assert!(submitted.borrow().is_empty());

        page.context().simulate_input("draft");
        page.keys("enter");
        let submitted = submitted.borrow();
        assert_eq!(submitted.len(), 1);
        assert_eq!(
            submitted[0].iter().next(),
            Some((
                &SharedString::from("prompt"),
                &crate::forms::FormValue::Text("draft".into())
            ))
        );
    }

    #[gpui::test]
    fn token_submit_callback_overrides_required_form_submission(cx: &mut TestAppContext) {
        let submissions = Rc::new(RefCell::new(Vec::new()));
        let observed = submissions.clone();
        let mut page = crate::testing::mount(cx, |window, cx| TokenForm {
            editor: cx.new(|cx| {
                TokenInput::bind(
                    "Prompt",
                    TokenInputOptions {
                        required: true,
                        submit_shortcut: Some(TokenSubmitShortcut::ModEnter),
                        on_submit: Some(Rc::new(move |value, details| {
                            observed
                                .borrow_mut()
                                .push((value.to_vec(), details.event.clone()));
                        })),
                        ..Default::default()
                    },
                    Default::default(),
                    window,
                    cx,
                )
            }),
            invalid: Rc::default(),
            submitted: Rc::default(),
        });
        let (editor, invalid, form_submissions) = page.read(|host, _, _| {
            (
                host.editor.clone(),
                host.invalid.clone(),
                host.submitted.clone(),
            )
        });
        let shortcut = page.context().update(|window, cx| {
            editor.read(cx).focus_handle(cx).focus(window, cx);
            if crate::platform::is_apple(cx) {
                "cmd-alt-enter"
            } else {
                "ctrl-alt-enter"
            }
        });

        editor.update(page.context(), |editor, _| editor.set_completion_open(true));
        page.keys(shortcut);
        assert!(submissions.borrow().is_empty());

        editor.update(page.context(), |editor, _| {
            editor.set_completion_open(false)
        });
        page.keys(shortcut);
        let submissions = submissions.borrow();
        assert_eq!(submissions.len(), 1);
        assert!(submissions[0].0.is_empty());
        assert_eq!(submissions[0].1.keystroke.key, "enter");
        assert!(!invalid.get());
        assert!(form_submissions.borrow().is_empty());
    }

    fn ada() -> Token {
        Token {
            id: "ada".into(),
            r#type: "mention".into(),
            value: "ada".into(),
            label: "Ada".into(),
            ..Token::default()
        }
    }

    #[test]
    fn static_tokens_escape_sentinel_text_and_only_index_token_hosts() {
        let text = r#"<br data-ui-sentinel="">"#;
        let html =
            render_static_html(&[TokenSegment::Text(text.into()), TokenSegment::Token(ada())]);
        assert!(html.starts_with("&#60;br data-ui-sentinel=&#34;&#34;&#62;"));
        assert_eq!(html.matches("data-token-index=\"0\"").count(), 1);
        assert_eq!(html.matches(text).count(), 1);
        assert!(html.ends_with(text));
    }
    #[test]
    fn custom_token_codec_encodes_and_decodes_its_own_format() {
        let codec = TokenCodec {
            format: |token| format!("<{}>", token.value),
            parse: |s| match s {
                "<ada>" => vec![TokenSegment::Token(ada())],
                _ => vec![TokenSegment::Text(s.to_string())],
            },
            escape: None,
        };
        let value = vec![TokenSegment::Token(ada())];
        assert_eq!(to_text(&value, codec), "<ada>");
        assert_eq!(to_label(&from_text("<ada>", codec)), "Ada");
        assert_eq!(from_text("<ada>", codec), value);
    }
    #[gpui::test]
    fn token_controller_edits_and_restores_the_mounted_document(cx: &mut TestAppContext) {
        let controller = create_token_input_controller();
        let (editor, cx) = cx.add_window_view(|w, cx| {
            TokenInput::bind(
                "Prompt",
                TokenInputOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                Default::default(),
                w,
                cx,
            )
        });
        cx.update(|_, cx| {
            assert!(controller.set_value(vec![TokenSegment::Token(ada())], Default::default(), cx));
            assert_eq!(controller.get_label(cx), "Ada");
            assert_eq!(controller.get_text(None, cx), editor.read(cx).text());
            assert!(controller.remove_token("ada", Default::default(), cx));
            assert!(controller.get_value(cx).is_empty());
            assert!(controller.undo(cx));
            assert_eq!(controller.get_label(cx), "Ada");
            assert!(controller.redo(cx));
            assert_eq!(controller.get_label(cx), "");
        });
    }

    #[gpui::test]
    fn token_controller_writes_are_distinct_and_allow_a_details_veto(cx: &mut TestAppContext) {
        use crate::kernel::InputEvent;

        let controller = create_token_input_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (editor, cx) = cx.add_window_view(|window, cx| {
            let proposals = proposals.clone();
            TokenInput::bind(
                "Prompt",
                TokenInputOptions {
                    controller: Some(controller.clone()),
                    on_value_change: Some(Rc::new(move |value, details| {
                        if value == [TokenSegment::Text("blocked".into())] {
                            details.cancel();
                        }
                        proposals.borrow_mut().push(details.clone());
                    })),
                    ..Default::default()
                },
                Default::default(),
                window,
                cx,
            )
        });
        let event = InputEvent::Key(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        let options = TokenInputChangeOptions {
            event: Some(event),
            reason: Some(TokenInputValueChangeReason::Imperative),
        };
        cx.update(|_, cx| {
            let value = vec![TokenSegment::Token(ada())];
            assert!(controller.set_value(value.clone(), options.clone(), cx));
            assert!(!controller.set_value(value.clone(), options.clone(), cx));
            assert!(!controller.set_value(
                vec![TokenSegment::Text("blocked".into())],
                options.clone(),
                cx
            ));
            assert_eq!(controller.get_value(cx), value);
            assert!(controller.clear(options.clone(), cx));
            assert!(!controller.clear(options, cx));
            editor.update(cx, |editor, cx| assert!(editor.paste("hello", cx)));
            assert_eq!(controller.get_label(cx), "hello");
        });
        let proposals = proposals.borrow();
        assert_eq!(proposals.len(), 4);
        assert!(!proposals[0].canceled());
        assert!(
            matches!(&proposals[0].event, Some(InputEvent::Key(event)) if event.keystroke.key == "enter")
        );
        assert_eq!(proposals[0].source, ChangeSource::Programmatic);
        assert!(proposals[1].canceled());
        assert_eq!(proposals[2].removed, [ada()]);
        assert_eq!(proposals[3].reason, TokenInputValueChangeReason::Paste);
        assert_eq!(proposals[3].input_type, Some("insertFromPaste"));
    }

    #[gpui::test]
    fn agent_reports_read_only_tokens_as_unavailable(cx: &mut TestAppContext) {
        use crate::agent::Control;

        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx).with_read_only(true)
        });
        editor.update(cx, |editor, cx| {
            let state = editor.inspect();
            assert_eq!(state.properties["disabled"], true);
            assert_eq!(state.properties["readOnly"], true);
            assert!(state.actions.is_empty());
            assert!(editor.apply("setValue", &["other".into()], cx).is_err());
            assert!(editor.text().is_empty());
        });
    }

    #[gpui::test]
    fn agent_set_value_decodes_token_text(cx: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };
        use serde_json::json;

        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx).with_change_handler(|change| {
                assert_eq!(change.source, ChangeSource::Agent);
                assert_eq!(Cause::current().source, Some(ChangeSource::Agent));
                !change.value.is_empty()
            })
        });
        cx.update(|_, cx| {
            let agent = cx.new(|_| Agent::new(10));
            agent.update(cx, |agent, cx| {
                agent.track(&editor, Access::Interactive, cx);
                for action in ["setValue","setValue","expect"] {
                    agent.act(&[AgentStep {r#ref:"Prompt".into(),action:action.into(),args:vec![json!(["Hello"])]}],cx).unwrap();
                }
                let set = AgentStep {
                    r#ref: "Prompt".into(),
                    action: "setValue".into(),
                    args: vec![json!("Ask [@Ada](mention:ada)")],
                };
                assert!(agent.act(std::slice::from_ref(&set), cx).is_ok());
                assert!(agent.act(&[set], cx).is_ok());
                let clear = AgentStep {
                    r#ref: "Prompt".into(),
                    action: "clear".into(),
                    args: vec![],
                };
                assert!(agent.act(&[clear], cx).is_err());
                let snapshot = agent.snapshot(cx);
                assert_eq!(snapshot[0].component, "token-input");
                assert_eq!(snapshot[0].state.value, json!("Ask [@Ada](mention:ada)"));
            });
            let value = editor.read(cx).value();
            assert!(matches!(value.as_slice(), [
                TokenSegment::Text(text), TokenSegment::Token(token)
            ] if text == "Ask " && token.r#type == "mention" && token.label == "Ada" && token.value == "ada"));
        });
    }

    #[gpui::test]
    fn invalid_agent_token_values_leave_value_and_callbacks_untouched(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use serde_json::json;

        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("Ask ".into())],
                window,
                cx,
            )
            .with_change_handler(|_| panic!("invalid input reached the change handler"))
        });
        editor.update(cx, |editor, cx| {
            for (action, arg) in [
                ("setValue", json!([{"type": "mention", "value": "ada"}])),
                ("setValue", json!([3])),
                ("insert", json!({"type": "mention", "value": "ada"})),
                ("insert", json!(3)),
                ("insert", json!(null)),
            ] {
                assert!(editor.apply(action, &[arg], cx).is_err());
            }
            assert_eq!(editor.value(), vec![TokenSegment::Text("Ask ".into())]);
        });
    }

    #[gpui::test]
    fn canceled_token_edit_writeback_opens_its_trigger_menu(cx: &mut TestAppContext) {
        use crate::menus::{TriggerDefinition, TriggerMenu, TriggerSuggestion};

        for controlled in [false, true] {
            let (editor, cx) = cx.add_window_view(|window, cx| {
                let editor =
                    TokenInput::new("Prompt", vec![TokenSegment::Text("Hi ".into())], window, cx)
                        .with_change_handler(|change| change.reason != TokenEdit::Input);
                if controlled {
                    editor.with_controlled_value()
                } else {
                    editor
                }
            });
            let menu = cx.update(|window, cx| {
                let focus = editor.read(cx).focus_handle(cx);
                focus.focus(window, cx);
                cx.new(|cx| {
                    let mut menu = TriggerMenu::new(
                        "Mentions",
                        vec![TriggerDefinition::new(
                            "@",
                            vec![TriggerSuggestion::new("ada", "Ada")],
                        )],
                        focus,
                    );
                    menu.follow_token_editor(Some(&editor), cx);
                    menu
                })
            });
            cx.simulate_input("@");
            assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
            assert_eq!(editor.read_with(cx, |editor, _| editor.label_text()), "Hi ");

            editor.update(cx, |editor, cx| {
                let value = vec![TokenSegment::Text("Hi @".into())];
                if controlled {
                    editor.set_controlled_value(value, cx);
                } else {
                    assert!(editor.set_value(value, cx));
                }
            });
            assert!(menu.read_with(cx, |menu, _| menu.is_open()));
            assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 4..4);

            editor.update(cx, |editor, cx| {
                editor.set_controlled_value(vec![TokenSegment::Text("Bye".into())], cx);
            });
            assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
            editor.update(cx, |editor, cx| {
                editor.set_controlled_value(vec![TokenSegment::Text("Bye @".into())], cx);
            });
            assert!(!menu.read_with(cx, |menu, _| menu.is_open()));
        }
    }

    #[gpui::test]
    fn inherited_field_disabling_blocks_native_token_edits(cx: &mut TestAppContext) {
        use crate::forms::{FormControl, FormValue};

        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Recipients", Vec::new(), window, cx).with_required(true)
        });
        cx.update(|window, cx| window.focus_next(cx));
        editor.update(cx, |editor, cx| editor.set_field_disabled(true, cx));
        cx.update(|window, cx| {
            window.focus_next(cx);
            editor.update(cx, |editor, cx| {
                assert!(!editor.focus_handle(cx).is_focused(window));
                assert!(!editor.accepts_text_input(window, cx));
                editor.replace_and_mark_text_in_range(None, "blocked", None, window, cx);
                editor.replace_text_in_range(None, "blocked", window, cx);
                assert!(!editor.paste("blocked", cx));
                assert!(editor.text().is_empty());
                assert!(editor.violations().is_empty());
                assert!(editor.set_value(vec![TokenSegment::Text("owner".into())], cx));
                assert!(editor.form_values().is_empty());
                editor.set_field_disabled(false, cx);
                assert_eq!(editor.form_values(), vec![FormValue::Text("owner".into())]);
            });
        });
    }

    #[gpui::test]
    fn canceled_edits_preserve_selection_and_undo(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", vec![TokenSegment::Text("abc".into())], window, cx)
                .with_change_handler(|change| {
                    change.reason != TokenEdit::Undo && change.removed.is_empty()
                })
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.insert_token(ada(), cx));
            let before = editor.value();
            editor.select(0..2, cx);
            assert!(!editor.remove_token("ada", cx));
            assert_eq!(editor.selection(), 0..2);
            assert!(!editor.undo(cx));
            assert!(editor.can_undo());
            assert_eq!(editor.selection(), 0..2);
            assert_eq!(editor.value(), before);
        });
    }

    #[gpui::test]
    fn controlled_proposal_requires_owner_acknowledgment(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx).with_controlled_value()
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.insert_token(ada(), cx));
            assert!(editor.replace_range(2..2, vec![TokenSegment::Text("draft".into())], cx));
        });
        assert!(editor.read_with(cx, |editor, _| editor.value().is_empty()));
        assert!(!editor.read_with(cx, |editor, _| editor.can_undo()));
        let weak = editor.downgrade();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&editor, move |_, change: &TokenChanged, cx| {
                weak.update(cx, |editor, cx| {
                    editor.set_controlled_value(change.value.clone(), cx)
                })
                .unwrap();
            })
        });
        editor.update(cx, |editor, cx| assert!(editor.insert_token(ada(), cx)));
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.label_text(), "Ada ");
            assert_eq!(editor.selection(), 2..2);
            assert!(editor.can_undo());
        });
    }

    #[gpui::test]
    fn reset_cancels_pending_replacements_without_touching_the_original(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", vec![TokenSegment::Token(ada())], window, cx)
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.remove_token("ada", cx));
            assert!(editor.insert_pending_token(ada(), async { Err("missing".into()) }, cx));
            assert!(!editor.is_token_pending("ada"));
            assert!(editor.reset(cx));
            assert!(editor.pending.is_empty());
        });
        cx.run_until_parked();
        editor.read_with(cx, |editor, _| {
            assert_eq!(editor.value(), vec![TokenSegment::Token(ada())]);
            assert!(!editor.can_undo());
        });
    }

    #[gpui::test]
    fn resolution_updates_history_and_rejection_preserves_other_edits(cx: &mut TestAppContext) {
        let (editor, cx) =
            cx.add_window_view(|window, cx| TokenInput::new("Prompt", Vec::new(), window, cx));
        editor.update(cx, |editor, cx| {
            assert!(editor.insert_pending_token(
                ada(),
                async {
                    Ok(TokenPatch {
                        label: Some("Resolved".into()),
                        ..Default::default()
                    })
                },
                cx
            ));
            assert!(editor.is_token_pending("ada"));
            assert!(editor.remove_token("ada", cx));
        });
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "Resolved ");
            assert!(!editor.is_token_pending("ada"));
            let mut token = ada();
            token.id = "rejected".into();
            editor.select(0..0, cx);
            assert!(editor.insert_pending_token(token, async { Err("missing".into()) }, cx));
            assert!(editor.replace_range(4..4, vec![TokenSegment::Text("tail".into())], cx));
        });
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.label_text(), " Resolved tail");
            assert_eq!(editor.selection(), 7..7);
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), " Resolved ");
        });
    }

    #[gpui::test]
    fn equal_set_value_preserves_the_caret_and_history(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("draft".into())],
                window,
                cx,
            )
        });
        editor.update(cx, |editor, cx| {
            editor.select(2..2, cx);
            assert!(!editor.set_value(
                vec![
                    TokenSegment::Text("dr".into()),
                    TokenSegment::Text(String::new()),
                    TokenSegment::Text("aft".into()),
                ],
                cx
            ));
            assert_eq!(editor.selection(), 2..2);
            assert!(!editor.can_undo());
            assert!(editor.set_value(vec![TokenSegment::Text("second".into())], cx));
            assert_eq!(editor.selection(), 6..6);
            assert!(editor.undo(cx));
            assert_eq!(editor.selection(), 2..2);
            assert!(editor.redo(cx));
            assert_eq!(editor.label_text(), "second");
            assert!(editor.undo(cx));
            assert!(editor.set_value(vec![TokenSegment::Text("third".into())], cx));
            assert!(!editor.can_redo());
        });
    }

    #[gpui::test]
    fn keyboard_line_deletion_can_join_lines_at_the_boundary(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("first\nsecond".into())],
                window,
                cx,
            )
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.label_text()),
            "first\n"
        );
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.label_text()),
            "first"
        );
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 5..5);
    }

    #[gpui::test]
    fn normalization_reserves_supplied_ids_and_keeps_the_first_duplicate(cx: &mut TestAppContext) {
        let mut generated = ada();
        generated.id.clear();
        let mut supplied = ada();
        supplied.id = "t1".into();
        supplied.label = "supplied".into();
        let duplicate = Token {
            label: "duplicate".into(),
            ..supplied.clone()
        };
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![
                    TokenSegment::Text("a".into()),
                    TokenSegment::Text(String::new()),
                    TokenSegment::Text("b".into()),
                    TokenSegment::Token(generated),
                    TokenSegment::Token(supplied.clone()),
                    TokenSegment::Token(duplicate),
                ],
                window,
                cx,
            )
        });
        editor.update(cx, |editor, cx| {
            let value = editor.value();
            let [
                TokenSegment::Text(text),
                TokenSegment::Token(generated),
                TokenSegment::Token(first),
                TokenSegment::Token(second),
            ] = value.as_slice()
            else {
                panic!("unexpected segments {value:?}");
            };
            assert_eq!(text, "ab");
            assert_eq!(generated.id, "t2");
            assert_eq!(first, &supplied);
            assert_ne!(second.id, supplied.id);
            assert_eq!(editor.offset_text(), "ab\u{fffc}\u{fffc}\u{fffc}");
            assert!(editor.update_token(
                Token {
                    label: "updated".into(),
                    ..supplied.clone()
                },
                cx
            ));
            assert_eq!(editor.label_text(), "abAdaupdatedduplicate");
            assert!(editor.remove_token(&supplied.id, cx));
            assert_eq!(editor.label_text(), "abAdaduplicate");
        });
    }

    #[gpui::test]
    fn accepting_a_canceled_native_edit_restores_its_caret(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("plan".into())],
                window,
                cx,
            )
            .with_change_handler(|change| change.reason != TokenEdit::Input)
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.select(1..1, cx));
        cx.simulate_input("X");
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.label_text(), "plan");
            assert_eq!(editor.selection(), 1..1);
            assert!(editor.set_value(vec![TokenSegment::Text("pXlan".into())], cx));
            assert_eq!(editor.selection(), 2..2);
            assert!(editor.set_value(vec![TokenSegment::Text("later".into())], cx));
            assert_eq!(editor.selection(), 5..5);
        });
    }

    #[gpui::test]
    fn rejected_token_does_not_block_undo_or_remove_a_supplied_id(cx: &mut TestAppContext) {
        let mut supplied = ada();
        supplied.id = "t1".into();
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Token(supplied.clone())],
                window,
                cx,
            )
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.replace_range(1..1, vec![TokenSegment::Text(" draft ".into())], cx));
            let pending = Token {
                id: supplied.id.clone(),
                ..ada()
            };
            editor.select(0..0, cx);
            assert!(editor.insert_pending_token(pending, async { Err("offline".into()) }, cx));
            assert!(editor.is_token_pending("t2"));
            assert!(editor.remove_token("t2", cx));
        });
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.label_text(), " Ada draft ");
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "Ada draft ");
            assert!(editor.undo(cx));
            assert_eq!(editor.value(), vec![TokenSegment::Token(supplied)]);
            assert!(!editor.can_undo());
        });
    }

    #[gpui::test]
    fn native_explicit_range_updates_the_draft_and_emits_only_on_commit(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("a🙂z".into())],
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let seen = events.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&editor, move |_, event: &TokenChanged, _| {
                seen.borrow_mut().push(event.clone())
            })
        });
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_and_mark_text_in_range(Some(1..3), "漢字", None, window, cx);
                assert_eq!(editor.marked_text_range(window, cx), Some(1..3));
                editor.replace_and_mark_text_in_range(Some(2..3), "語", None, window, cx);
                assert_eq!(editor.label_text(), "a漢語z");
                assert_eq!(editor.marked_text_range(window, cx), Some(2..3));
            })
        });
        assert!(events.borrow().is_empty());
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_text_in_range(None, "文", window, cx);
                assert!(editor.marked_text_range(window, cx).is_none());
            })
        });
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(
            events.borrow()[0].value,
            vec![TokenSegment::Text("a漢文z".into())]
        );
        assert_eq!(events.borrow()[0].input_type, Some("insertCompositionText"));
        editor.update(cx, |editor, cx| {
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "a🙂z");
        });
    }

    #[gpui::test]
    fn pending_rejection_keeps_the_supplied_identity(cx: &mut TestAppContext) {
        for (supplied_id, pending_id) in [("t1", ""), ("a", "a")] {
            let supplied = Token {
                id: supplied_id.into(),
                label: "supplied".into(),
                ..ada()
            };
            let (editor, cx) = cx.add_window_view(|window, cx| {
                TokenInput::new(
                    "Prompt",
                    vec![TokenSegment::Token(supplied.clone())],
                    window,
                    cx,
                )
            });
            editor.update(cx, |editor, cx| {
                let pending = Token {
                    id: pending_id.into(),
                    ..ada()
                };
                assert!(editor.insert_pending_token(pending, async { Err("offline".into()) }, cx));
                assert!(!editor.is_token_pending(supplied_id));
            });
            cx.run_until_parked();
            editor.read_with(cx, |editor, _| {
                assert_eq!(editor.value().first(), Some(&TokenSegment::Token(supplied)));
                assert_eq!(
                    editor
                        .value()
                        .iter()
                        .filter(|item| matches!(item, TokenSegment::Token(_)))
                        .count(),
                    1
                );
            });
        }
    }

    #[gpui::test]
    fn a_large_supplied_identity_does_not_exhaust_generated_ids(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Token(Token {
                    id: "t99999999999999999999".into(),
                    ..ada()
                })],
                window,
                cx,
            )
        });
        editor.update(cx, |editor, cx| {
            let generated = Token {
                id: String::new(),
                ..ada()
            };
            assert!(editor.insert_token(generated.clone(), cx));
            assert!(editor.insert_token(generated, cx));
            let ids: Vec<_> = editor
                .value()
                .into_iter()
                .filter_map(|item| match item {
                    TokenSegment::Token(token) => Some(token.id),
                    _ => None,
                })
                .collect();
            assert_eq!(ids[0], "t99999999999999999999");
            assert_ne!(ids[1], ids[2]);
        });
    }

    #[gpui::test]
    fn reentrant_owner_replacement_survives_a_failed_resolution(cx: &mut TestAppContext) {
        let (editor, cx) =
            cx.add_window_view(|window, cx| TokenInput::new("Prompt", Vec::new(), window, cx));
        let owner = editor.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&editor, move |_, event: &TokenChanged, cx| {
                if event.value.contains(&TokenSegment::Token(ada())) {
                    owner.update(cx, |editor, cx| {
                        assert!(editor.set_value(
                            vec![TokenSegment::Token(Token {
                                id: "replacement".into(),
                                label: "Replacement".into(),
                                ..ada()
                            })],
                            cx,
                        ));
                    });
                }
            })
        });
        editor.update(cx, |editor, cx| {
            assert!(editor.insert_pending_token(ada(), async { Err("offline".into()) }, cx));
        });
        cx.run_until_parked();
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.label_text(), "Replacement");
            assert!(editor.undo(cx));
            assert_eq!(editor.value(), vec![TokenSegment::Text(" ".into())]);
        });
    }

    #[gpui::test]
    fn resolution_waits_for_native_composition_and_keeps_its_undo_step(cx: &mut TestAppContext) {
        let (editor, cx) =
            cx.add_window_view(|window, cx| TokenInput::new("Prompt", Vec::new(), window, cx));
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                assert!(editor.insert_pending_token(
                    ada(),
                    async {
                        Ok(TokenPatch {
                            label: Some("Ready".into()),
                            ..Default::default()
                        })
                    },
                    cx,
                ));
                editor.replace_and_mark_text_in_range(None, "漢", None, window, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                assert_eq!(editor.marked_text_range(window, cx), Some(2..3));
                assert_eq!(editor.label_text(), "Ada 漢");
                editor.replace_text_in_range(None, "字", window, cx);
                assert_eq!(editor.label_text(), "Ready 字");
                assert!(editor.undo(cx));
                assert_eq!(editor.label_text(), "Ready ");
                assert!(editor.redo(cx));
                assert_eq!(editor.label_text(), "Ready 字");
                editor.replace_and_mark_text_in_range(Some(0..1), "Draft", None, window, cx);
                editor.replace_text_in_range(None, "", window, cx);
                assert_eq!(editor.label_text(), "Ready 字");
                assert_eq!(editor.selection(), 3..3);
            })
        });
    }

    #[gpui::test]
    fn inserting_a_token_or_token_range_announces_its_description(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", vec![TokenSegment::Text("Hi ".into())], window, cx)
                .with_token_description(|_| "mention of Ada".into())
        });
        cx.simulate_accessibility_activation();
        for insert_range in [false, true] {
            editor.update(cx, |editor, cx| {
                let token = Token {
                    label: "@ada".into(),
                    ..ada()
                };
                if insert_range {
                    assert!(editor.replace_range(
                        3..5,
                        vec![TokenSegment::Token(token), TokenSegment::Text(" !".into())],
                        cx
                    ));
                } else {
                    assert!(editor.insert_token(token, cx));
                }
                assert_eq!(
                    editor.announcement.as_ref().unwrap().0,
                    if insert_range { 2 } else { 1 }
                );
            });
            let tree = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            assert!(tree.contains("Inserted mention of Ada @ada"), "{tree}");
        }
    }

    #[gpui::test]
    fn clipboard_copies_labels_and_pastes_atomic_tokens(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![TokenSegment::Text("a".into()), TokenSegment::Token(ada())],
                window,
                cx,
            )
            .with_clipboard(TokenCodec::default(), true)
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.select(1..2, cx));
        cx.simulate_keystrokes("ctrl-c");
        cx.update(|_, cx| {
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().as_deref(),
                Some("Ada")
            );
        });
        editor.update(cx, |editor, cx| editor.select(2..2, cx));
        cx.simulate_keystrokes("ctrl-v");
        editor.update(cx, |editor, cx| {
            let value = editor.value();
            assert_eq!(editor.offset_text(), "a\u{fffc}\u{fffc}");
            let [_, TokenSegment::Token(first), TokenSegment::Token(copy)] = &value[..] else {
                panic!("expected two atomic tokens");
            };
            assert_ne!(first.id, copy.id);
            assert_eq!(copy.label, first.label);
            assert!(editor.undo(cx));
            assert_eq!(editor.value(), value[..2]);
            assert!(editor.redo(cx));
            assert_eq!(editor.value(), value);
        });
    }

    #[gpui::test]
    fn token_history_groups_typing_and_respects_boundaries_and_limits(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx).with_history_limit(2)
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        for text in ["a", "b", "c"] {
            cx.simulate_input(text);
        }
        editor.update(cx, |editor, cx| {
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "");
            assert!(!editor.can_undo());
            assert!(editor.redo(cx));
        });
        cx.simulate_input("d");
        editor.update(cx, |editor, _| {
            editor.group.as_mut().unwrap().1 -= Duration::from_millis(700);
        });
        cx.simulate_input("e");
        editor.update(cx, |editor, cx| {
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "abcd");
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "abc");
            assert!(!editor.can_undo());
            assert!(editor.redo(cx));
            editor.select(4..4, cx);
        });
        cx.simulate_input("f");
        editor.update(cx, |editor, cx| {
            assert!(!editor.can_redo());
            assert!(editor.undo(cx));
            assert_eq!(editor.label_text(), "abcd");
        });
    }

    #[test]
    fn token_slice_and_word_boundaries_use_whole_token_offsets() {
        let alice = TokenSegment::Token(ada());
        let value = [
            TokenSegment::Text("hi ".into()),
            alice.clone(),
            TokenSegment::Text("!".into()),
        ];
        assert_eq!(
            slice(&value, 2..4),
            vec![TokenSegment::Text(" ".into()), alice]
        );
        assert_eq!(
            slice(&value, 4..usize::MAX),
            vec![TokenSegment::Text("!".into())]
        );

        let text = "one \u{fffc}two three";
        for (offset, expected) in [(14, 9), (8, 5), (5, 4), (4, 0)] {
            assert_eq!(word_edge(text, offset, true), expected);
        }
        assert_eq!(word_edge(text, 4, false), 5);
    }

    #[gpui::test]
    fn token_editor_submits_codec_text_and_is_a_tab_stop(cx: &mut TestAppContext) {
        use crate::forms::{FormControl, FormValue};

        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx)
                .with_required(true)
                .with_submit_shortcut(TokenSubmitShortcut::Enter)
        });
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, cx| assert!(editor.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("enter enter");
        editor.update(cx, |editor, cx| {
            assert!(editor.value().is_empty());
            assert_eq!(editor.violations()[0].code.as_ref(), "valueMissing");
            assert!(editor.insert_token(ada(), cx));
            assert_eq!(
                editor.form_values(),
                vec![FormValue::Text("[@Ada](mention:ada) ".into())]
            );
            assert!(editor.violations().is_empty());
            FormControl::reset(editor, cx);
            assert!(editor.value().is_empty());
        });
    }

    #[gpui::test]
    fn keyboard_edits_graphemes_and_undo_restores_removed_tokens(cx: &mut TestAppContext) {
        let token = ada();
        let initial = vec![
            TokenSegment::Token(token.clone()),
            TokenSegment::Text("👩‍🔬".into()),
        ];
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", initial, window, cx)
                .with_token_deletion(TokenDeletion::Select, |_| "@".into())
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let _subscription = cx.update(|window, cx| {
            editor.read(cx).focus_handle(cx).focus(window, cx);
            cx.subscribe(&editor, move |_, event: &TokenChanged, _| {
                observed.borrow_mut().push(event.clone())
            })
        });

        cx.simulate_keystrokes("backspace backspace");
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 0..1);
        assert_eq!(editor.read_with(cx, |editor, _| editor.label_text()), "Ada");
        cx.simulate_keystrokes("backspace");
        assert!(editor.read_with(cx, |editor, _| editor.value()).is_empty());
        assert_eq!(events.borrow().last().unwrap().removed, vec![token.clone()]);
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.value()),
            vec![TokenSegment::Token(token)]
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn pointer_removal_keeps_the_editor_focused(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", vec![TokenSegment::Token(ada())], window, cx)
                .with_remove_slot(|_| "×")
        });
        let point = cx.debug_bounds("token-remove-ada").unwrap().center();
        cx.simulate_mouse_down(point, MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(point, MouseButton::Left, gpui::Modifiers::default());
        assert!(editor.read_with(cx, |editor, _| editor.value()).is_empty());
        cx.simulate_input("x");
        assert_eq!(editor.read_with(cx, |editor, _| editor.label_text()), "x");
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn pressing_inside_a_token_remove_accessory_preserves_the_editor_caret(
        cx: &mut TestAppContext,
    ) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new(
                "Prompt",
                vec![
                    TokenSegment::Text("Before ".into()),
                    TokenSegment::Token(ada()),
                    TokenSegment::Text(" after".into()),
                ],
                window,
                cx,
            )
            .with_remove_slot(|_| {
                div().child(
                    div()
                        .debug_selector(|| "token-remove-inner".into())
                        .child("×"),
                )
            })
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        editor.update(cx, |editor, cx| editor.select(2..2, cx));

        let point = cx.debug_bounds("token-remove-inner").unwrap().center();
        cx.simulate_mouse_down(point, MouseButton::Left, gpui::Modifiers::default());
        assert!(cx.update(|window, cx| editor.read(cx).focus_handle(cx).is_focused(window)));
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 2..2);
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.label_text()),
            "Before Ada after"
        );

        cx.simulate_mouse_up(point, MouseButton::Left, gpui::Modifiers::default());
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.label_text()),
            "Before  after"
        );
    }

    #[gpui::test]
    fn completion_clipboard_and_accessible_remove_controls(cx: &mut TestAppContext) {
        let (editor, cx) = cx.add_window_view(|window, cx| {
            TokenInput::new("Prompt", Vec::new(), window, cx).with_remove_slot(|_| "×")
        });
        cx.update(|window, cx| editor.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_input("@ad");
        editor.update(cx, |editor, cx| assert!(editor.complete(0..3, ada(), cx)));
        assert_eq!(editor.read_with(cx, |editor, _| editor.selection()), 2..2);
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.text()),
            "[@Ada](mention:ada) "
        );
        cx.simulate_keystrokes("ctrl-a ctrl-c ctrl-v");
        assert_eq!(
            editor.read_with(cx, |editor, _| editor.label_text()),
            "Ada "
        );
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("MultilineTextInput") && tree.contains("Remove Ada"),
            "{tree}"
        );
    }
}

type TokenRemoveRenderer = Rc<dyn Fn(&Token) -> AnyElement>;
type TokenSlotRenderer = Rc<dyn Fn(&TokenInputTokenState) -> AnyElement>;
type TokenDescription = Rc<dyn Fn(&Token) -> String>;
