//! Public parts and controller for the native token editor.
use super::*;
use crate::kernel::{InputEvent, PropKind, PropSchema, UndoStackOptions};

/// Text runs and atomic tokens in document order.
pub type TokenInputValue = Vec<TokenSegment>;
/// Encode text and tokens for the clipboard or a form.
#[must_use]
#[doc(alias = "toText")]
pub fn to_text(value: &[TokenSegment], codec: TokenCodec) -> String {
    codec.encode(value)
}
/// Read the editor as displayed text.
#[must_use]
#[doc(alias = "toLabel")]
pub fn to_label(value: &[TokenSegment]) -> String {
    labels(value)
}
/// Decode an external text value.
#[must_use]
#[doc(alias = "fromText")]
pub fn from_text(text: &str, codec: TokenCodec) -> TokenInputValue {
    (codec.parse)(text)
}

/// Serialize the static editor markup, omitting client-owned identities.
#[must_use]
#[doc(alias = "renderStaticHtml")]
pub fn render_static_html(value: &[TokenSegment]) -> String {
    use std::fmt::Write;
    fn escape(text: &str) -> String {
        text.replace('&', "&#38;")
            .replace('<', "&#60;")
            .replace('>', "&#62;")
            .replace('"', "&#34;")
    }
    let mut html = String::new();
    let mut index = 0;
    for segment in value {
        match segment {
            TokenSegment::Text(text) => html.push_str(&escape(text)),
            TokenSegment::Token(token) => {
                let _ = write!(
                    html,
                    "\u{200b}<span contenteditable=\"false\" spellcheck=\"false\" data-slot=\"token-input-host\" data-token-index=\"{index}\" data-token-type=\"{}\"><span>{}</span></span>\u{200b}",
                    escape(&token.r#type),
                    escape(&token.label)
                );
                index += 1;
            }
        }
    }
    if matches!(value.last(), Some(TokenSegment::Token(_)))
        || matches!(value.last(),Some(TokenSegment::Text(text)) if text.ends_with('\n'))
    {
        html.push_str("<br data-ui-sentinel=\"\">");
    }
    html
}

/// Clipboard text format.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TokenCopy {
    /// Reversible codec representation.
    #[default]
    Codec,
    /// Human-readable token labels.
    Label,
}
/// A token editor change reason.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TokenInputValueChangeReason {
    /// A cut operation.
    #[doc(alias = "cut")]
    Cut,
    /// Content dropped on the editor.
    #[doc(alias = "drop")]
    Drop,
    /// A controller write.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
    /// Text or IME input.
    #[doc(alias = "input-change")]
    InputChange,
    /// A menu completion.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Clipboard insertion.
    #[doc(alias = "paste")]
    Paste,
    /// Replay the next edit.
    #[doc(alias = "redo")]
    Redo,
    /// A token's remove action.
    #[doc(alias = "remove-press")]
    RemovePress,
    /// Reset the form.
    #[doc(alias = "reset")]
    Reset,
    /// Restore a saved value.
    #[doc(alias = "restore")]
    Restore,
    /// Undo the previous edit.
    #[doc(alias = "undo")]
    Undo,
}
impl From<TokenEdit> for TokenInputValueChangeReason {
    fn from(edit: TokenEdit) -> Self {
        match edit {
            TokenEdit::Input => Self::InputChange,
            TokenEdit::Completion => Self::ItemPress,
            TokenEdit::Remove => Self::RemovePress,
            TokenEdit::Imperative => Self::Imperative,
            TokenEdit::Paste => Self::Paste,
            TokenEdit::Cut => Self::Cut,
            TokenEdit::Undo => Self::Undo,
            TokenEdit::Redo => Self::Redo,
            TokenEdit::Reset => Self::Reset,
        }
    }
}
/// Overrides for a controller edit.
#[derive(Debug, Default, Clone)]
pub struct TokenInputChangeOptions {
    /// Native initiating event.
    pub event: Option<InputEvent>,
    /// Reason for this write.
    pub reason: Option<TokenInputValueChangeReason>,
}
/// Details of a proposed edit. A value listener can cancel the proposal.
#[derive(Debug, Clone)]
pub struct TokenInputValueChangeDetails {
    /// Native initiating event.
    pub event: Option<InputEvent>,
    /// Cause of the edit.
    pub reason: TokenInputValueChangeReason,
    /// Tokens no longer present.
    pub removed: Vec<Token>,
    /// Native source.
    pub source: ChangeSource,
    /// An editor input type, such as `insertText` or `deleteContentBackward`.
    #[doc(alias = "inputType")]
    pub input_type: Option<&'static str>,
    canceled: bool,
}
impl TokenInputValueChangeDetails {
    pub(super) fn new(change: &TokenChanged, options: Option<&TokenInputChangeOptions>) -> Self {
        let event = options.and_then(|o| o.event.clone());
        let reason = options
            .and_then(|o| o.reason)
            .unwrap_or_else(|| change.reason.into());
        let source = if matches!(
            reason,
            TokenInputValueChangeReason::Imperative
                | TokenInputValueChangeReason::Reset
                | TokenInputValueChangeReason::Restore
        ) {
            crate::kernel::ChangeReason::Imperative.source(None, Default::default())
        } else {
            crate::kernel::ChangeReason::InputChange.source(
                event
                    .as_ref()
                    .map(InputEvent::source)
                    .or(Some(change.source)),
                Default::default(),
            )
        };
        Self {
            source,
            event,
            reason,
            removed: change.removed.clone(),
            input_type: change.input_type,
            canceled: false,
        }
    }

    /// Veto the edit and keep the previous value and selection.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// Whether the edit was vetoed.
    #[must_use]
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}
/// Details of the shortcut which submitted this editor.
#[derive(Debug, Clone)]
pub struct TokenInputSubmitDetails {
    /// Original key press.
    pub event: KeyDownEvent,
}
pub(super) type ValueHandler = Rc<dyn Fn(&[TokenSegment], &mut TokenInputValueChangeDetails)>;
pub(super) type SubmitHandler = Rc<dyn Fn(&[TokenSegment], &TokenInputSubmitDetails)>;
/// Root options for the native editor.
#[derive(Default, Clone)]
pub struct TokenInputOptions {
    /// Current controlled value.
    pub value: Option<TokenInputValue>,
    /// Uncontrolled value, also used by reset.
    #[doc(alias = "defaultValue")]
    pub default_value: TokenInputValue,
    /// Veto a proposed edit by returning false.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ValueHandler>,
    /// Observe submissions.
    #[doc(alias = "onSubmit")]
    pub on_submit: Option<SubmitHandler>,
    /// Override the default Enter shortcut.
    #[doc(alias = "submitShortcut")]
    pub submit_shortcut: Option<TokenSubmitShortcut>,
    /// How a deletion adjacent to a token behaves.
    #[doc(alias = "tokenDeletion")]
    pub token_deletion: Option<TokenDeletion>,
    /// Clipboard representation.
    pub copy: TokenCopy,
    /// Parser and serializer for clipboard and form values.
    pub codec: TokenCodec,
    /// Describe token metadata to assistive technology.
    #[doc(alias = "getTokenDescription")]
    pub get_token_description: Option<TokenDescription>,
    /// Undo stack size and typing group duration.
    pub history: UndoStackOptions,
    /// Disable editing and focus.
    pub disabled: bool,
    /// Permit reading without edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Require a value.
    pub required: bool,
    /// Form entry name.
    pub name: Option<SharedString>,
    /// Explicit native form identity.
    pub form: Option<SharedString>,
    /// Detached controller.
    pub controller: Option<TokenInputController>,
    /// Enable diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for TokenInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenInputOptions")
            .field("name", &self.name)
            .field("disabled", &self.disabled)
            .field("required", &self.required)
            .finish_non_exhaustive()
    }
}

/// Props for the editable region.
#[derive(Debug, Default, Clone)]
pub struct TokenInputEditorProps {
    /// Text shown in an empty document.
    pub placeholder: SharedString,
}
/// Current state of the editor.
#[derive(Debug, Clone)]
pub struct TokenInputEditorState {
    /// Disabled by the root or field.
    pub disabled: bool,
    /// Empty document.
    pub empty: bool,
    /// Editing is locked.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
}
/// Token provided to a custom renderer.
#[derive(Debug, Clone)]
pub struct TokenInputTokenProps {
    /// Original token.
    pub token: Token,
}
/// Token targeted by a remove action.
#[derive(Debug, Clone)]
pub struct TokenInputTokenRemoveProps {
    /// Original token.
    pub token: Token,
}
/// State of a mounted token.
#[derive(Debug, Clone)]
pub struct TokenInputTokenState {
    /// Original token.
    pub token: Token,
    /// Selection covers the token.
    pub selected: bool,
    /// Waiting for resolution.
    pub pending: bool,
    /// Resolution needs user action.
    pub unresolved: bool,
    /// Editor is disabled.
    pub disabled: bool,
    /// Editor cannot be changed.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
}

/// The native editor part. Place the editor entity inside any application layout.
#[derive(Debug, Clone, IntoElement)]
pub struct TokenInputEditor(pub Entity<TokenInput>);
/// Custom content for each token.
#[derive(Debug)]
pub struct TokenInputToken;
impl TokenInputToken {
    /// Render the token using the current selection and resolution state.
    #[must_use]
    pub fn bind<E: IntoElement>(
        mut editor: TokenInput,
        render: impl Fn(&TokenInputTokenState) -> E + 'static,
    ) -> TokenInput {
        editor.slot = Some(Rc::new(move |state| render(state).into_any_element()));
        editor
    }
}
/// A removal control composed into each editable token.
#[derive(Debug)]
pub struct TokenInputTokenRemove;
impl TokenInputTokenRemove {
    /// Supply the control's visual content. The editor handles focus and removal.
    #[must_use]
    pub fn bind<E: IntoElement>(
        editor: TokenInput,
        render: impl Fn(&Token) -> E + 'static,
    ) -> TokenInput {
        editor.with_remove_slot(render)
    }
}

impl TokenInput {
    /// Create an editor from root options and editor slot props.
    pub fn bind(
        label: impl Into<SharedString>,
        options: TokenInputOptions,
        editor: TokenInputEditorProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let controlled = options.value.is_some();
        let mut root = Self::new(
            label,
            options.value.unwrap_or(options.default_value),
            window,
            cx,
        )
        .with_disabled(options.disabled)
        .with_read_only(options.read_only)
        .with_required(options.required)
        .with_placeholder(editor.placeholder)
        .with_history_limit(options.history.limit)
        .with_clipboard(options.codec, options.copy == TokenCopy::Label);
        root.group_delay = options.history.group_delay;
        root.deletion = options.token_deletion.unwrap_or(TokenDeletion::Whole);
        root.controlled = controlled;
        root.form_id = options.form;
        root.form_name = options.name;
        root.submit = options
            .submit_shortcut
            .unwrap_or(TokenSubmitShortcut::Enter);
        root.submit_requires_handler = true;
        root.submit_handler = options.on_submit;
        root.value_handler = options.on_value_change;
        if let Some(describe) = options.get_token_description {
            root.describe = Box::new(move |token| describe(token));
        }
        if let Some(controller) = options.controller {
            controller.0.replace(Some(cx.weak_entity()));
        }
        root
    }
    /// State for a custom editor host.
    #[must_use]
    pub fn editor_state(&self) -> TokenInputEditorState {
        TokenInputEditorState {
            disabled: self.disabled,
            read_only: self.read_only,
            empty: self.value().is_empty(),
        }
    }
    pub(super) fn with_remove_slot<E: IntoElement>(
        mut self,
        render: impl Fn(&Token) -> E + 'static,
    ) -> Self {
        self.removal = Some(Rc::new(move |t| render(t).into_any_element()));
        self
    }
}

/// Metadata for token input adapters.
#[derive(Debug)]
pub struct TokenInputPrimitive;
impl TokenInputPrimitive {
    /// Native editor parts.
    #[must_use]
    pub const fn slots() -> [&'static str; 4] {
        ["root", "editor", "token", "token-remove"]
    }
    /// Option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        let mut schema = PropSchema::default();
        for key in ["value", "defaultValue", "controller", "codec", "history"] {
            schema = schema.with(key, PropKind::Value);
        }
        for key in ["onSubmit", "onValueChange", "getTokenDescription"] {
            schema = schema.with(key, PropKind::Callback);
        }
        for key in ["disabled", "readOnly", "required", "debug"] {
            schema = schema.with(key, PropKind::Boolean);
        }
        for key in ["submitShortcut", "tokenDeletion", "copy", "name", "form"] {
            schema = schema.with(key, PropKind::String);
        }
        schema
    }
}
/// A detached editor controller. It does not keep the view alive.
#[derive(Clone, Debug, Default)]
pub struct TokenInputController(Rc<RefCell<Option<gpui::WeakEntity<TokenInput>>>>);
/// Create a detached controller.
#[must_use]
#[doc(alias = "createTokenInputController")]
pub fn create_token_input_controller() -> TokenInputController {
    TokenInputController::default()
}
/// Bound native editor API.
#[derive(Debug, Clone)]
pub struct TokenInputApi(Entity<TokenInput>);
impl TokenInputApi {
    /// Read and edit an existing native editor.
    #[must_use]
    pub fn new(editor: Entity<TokenInput>) -> Self {
        Self(editor)
    }
    /// Stable native identity.
    #[must_use]
    pub fn id(&self) -> gpui::EntityId {
        self.0.entity_id()
    }
    /// Editor used by trigger menus.
    #[must_use]
    pub fn editor(&self) -> Option<Entity<TokenInput>> {
        Some(self.0.clone())
    }
}
impl TokenInputController {
    /// The editor while mounted.
    #[must_use]
    pub fn editor(&self) -> Option<Entity<TokenInput>> {
        self.0.borrow().as_ref()?.upgrade()
    }
}
macro_rules! editor_methods {
    ($ty:ty) => {
        impl $ty {
            /// Current document.
            #[must_use]
            #[doc(alias = "getValue")]
            pub fn get_value(&self, cx: &App) -> TokenInputValue {
                self.editor()
                    .map(|e| e.read(cx).value())
                    .unwrap_or_default()
            }
            /// Encoded document.
            #[must_use]
            #[doc(alias = "getText")]
            pub fn get_text(&self, codec: Option<TokenCodec>, cx: &App) -> String {
                self.editor()
                    .map(|e| {
                        let e = e.read(cx);
                        to_text(&e.value(), codec.unwrap_or(e.codec))
                    })
                    .unwrap_or_default()
            }
            /// Human-readable document.
            #[must_use]
            #[doc(alias = "getLabel")]
            pub fn get_label(&self, cx: &App) -> String {
                to_label(&self.get_value(cx))
            }
            /// Can undo the previous edit.
            #[must_use]
            #[doc(alias = "canUndo")]
            pub fn can_undo(&self, cx: &App) -> bool {
                self.editor().is_some_and(|e| e.read(cx).can_undo())
            }
            /// Can redo the next edit.
            #[must_use]
            #[doc(alias = "canRedo")]
            pub fn can_redo(&self, cx: &App) -> bool {
                self.editor().is_some_and(|e| e.read(cx).can_redo())
            }
            /// Undo one step.
            pub fn undo(&self, cx: &mut App) -> bool {
                self.editor()
                    .is_some_and(|e| e.update(cx, TokenInput::undo))
            }
            /// Redo one step.
            pub fn redo(&self, cx: &mut App) -> bool {
                self.editor()
                    .is_some_and(|e| e.update(cx, TokenInput::redo))
            }
            fn write(
                &self,
                options: TokenInputChangeOptions,
                cx: &mut App,
                apply: impl FnOnce(&mut TokenInput, &mut Context<TokenInput>) -> bool,
            ) -> bool {
                self.editor().is_some_and(|e| {
                    e.update(cx, |editor, cx| {
                        editor.write_options = Some(options);
                        let accepted = apply(editor, cx);
                        editor.write_options = None;
                        accepted
                    })
                })
            }
            /// Replace the document as a single undoable change.
            #[doc(alias = "setValue")]
            pub fn set_value(
                &self,
                value: TokenInputValue,
                options: TokenInputChangeOptions,
                cx: &mut App,
            ) -> bool {
                self.write(options, cx, |e, cx| e.set_value(value, cx))
            }
            /// Remove the token with this id.
            #[doc(alias = "removeToken")]
            pub fn remove_token(
                &self,
                id: &str,
                options: TokenInputChangeOptions,
                cx: &mut App,
            ) -> bool {
                self.write(options, cx, |e, cx| e.remove_token(id, cx))
            }
            /// Insert at the selected range or an explicit range.
            pub fn insert(
                &self,
                content: TokenInputValue,
                at: Option<Range<usize>>,
                options: TokenInputChangeOptions,
                cx: &mut App,
            ) -> bool {
                self.write(options, cx, |e, cx| {
                    let range = at.unwrap_or_else(|| e.selection());
                    if let [TokenSegment::Token(token)] = content.as_slice() {
                        e.insert_spaced(range, token.clone(), TokenEdit::Imperative, cx)
                    } else {
                        e.replace_range(range, content, cx)
                    }
                })
            }
            /// Patch a token without adding an undo step.
            #[doc(alias = "updateToken")]
            pub fn update_token(&self, id: &str, patch: TokenPatch, cx: &mut App) -> bool {
                self.editor().is_some_and(|e| {
                    e.update(cx, |e, cx| {
                        let Some(mut token) = e.value().into_iter().find_map(|s| match s {
                            TokenSegment::Token(t) if t.id == id => Some(t),
                            _ => None,
                        }) else {
                            return false;
                        };
                        if let Some(label) = patch.label {
                            token.label = label;
                        }
                        if let Some(value) = patch.value {
                            token.value = value;
                        }
                        if let Some(kind) = patch.r#type {
                            token.r#type = kind;
                        }
                        if patch.status.is_some() {
                            token.status = patch.status;
                        }
                        if patch.data.is_some() {
                            token.data = patch.data;
                        }
                        e.update_token(token, cx)
                    })
                })
            }
            /// Empty the editor.
            pub fn clear(&self, options: TokenInputChangeOptions, cx: &mut App) -> bool {
                self.set_value(Vec::new(), options, cx)
            }
            /// Focus at the start or end of the editor.
            pub fn focus(&self, end: bool, window: &mut Window, cx: &mut App) {
                if let Some(e) = self.editor() {
                    e.update(cx, |e, cx| {
                        if !e.disabled {
                            let pos = if end {
                                e.offset_text().chars().count()
                            } else {
                                0
                            };
                            e.select(pos..pos, cx);
                            e.focus.focus(window, cx);
                        }
                    });
                }
            }
        }
    };
}
editor_methods!(TokenInputApi);
editor_methods!(TokenInputController);
