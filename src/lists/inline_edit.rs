//! Editing a displayed value from `foundation/lists/inline-edit.ts`.
//!
//! Use [`create_inline_edit`] with the owner's store and wire the mounted
//! input through [`InlineEdit::bind_input`]. The native adapter receives
//! focus handles and IME state from the application.

use std::{fmt, rc::Rc};

type EditValue = Rc<dyn Fn(&str) -> String>;
type EditCommit = Rc<dyn Fn(&str, &str, InlineEditReason, Option<InputEvent>) -> bool>;
type EditDisabled = Rc<dyn Fn(&str) -> bool>;

/// The typed store key and field setter for the optional editing id.
pub type InlineEditField<S, K> = (K, fn(&mut S) -> &mut Option<SharedString>);

/// How a primitive reads and saves a displayed value.
pub struct InlineEditOptions<S, K> {
    /// Store key and setter for the optional editing id.
    pub key: InlineEditField<S, K>,
    /// Reads the text currently shown for an item.
    pub value: EditValue,
    /// Saves a draft. Return false to retain the editor.
    pub commit: EditCommit,
    /// Prevents starting edits for particular items.
    pub disabled: Option<EditDisabled>,
}

impl<S, K: fmt::Debug> fmt::Debug for InlineEditOptions<S, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InlineEditOptions")
            .field("key", &self.key.0)
            .finish_non_exhaustive()
    }
}

struct EditBinding {
    set: Box<dyn Fn(Option<SharedString>)>,
    value: EditValue,
    commit: EditCommit,
    disabled: Option<EditDisabled>,
}

impl fmt::Debug for EditBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EditBinding").finish_non_exhaustive()
    }
}

/// Creates a controller that synchronizes the editing id with the owner's store.
#[must_use]
#[doc(alias = "createInlineEdit")]
pub fn create_inline_edit<S, K>(store: Store<S, K>, options: InlineEditOptions<S, K>) -> InlineEdit
where
    S: Clone + PartialEq + 'static,
    K: Clone + PartialEq + 'static,
{
    let (key, field) = options.key;
    InlineEdit {
        binding: Some(EditBinding {
            set: Box::new(move |id| {
                store.update(vec![key.clone()], false, |state| *field(state) = id);
            }),
            value: options.value,
            commit: options.commit,
            disabled: options.disabled,
        }),
        ..Default::default()
    }
}

use std::ops::Range;

use crate::kernel::{InputEvent, Store};
use gpui::{App, FocusHandle, KeyDownEvent, MouseDownEvent, SharedString, Window};

/// The input or command that started or finished an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineEditReason {
    /// Enter or F2 on the display value.
    #[doc(alias = "edit-key")]
    EditKey,
    /// Typing a printable character on the display value.
    #[allow(non_camel_case_types)]
    r#type,
    /// Double-clicking the display value.
    #[doc(alias = "double-click")]
    DoubleClick,
    /// Enter in the editor.
    #[doc(alias = "enter-key")]
    EnterKey,
    /// Escape in the editor.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// Focus moved outside the editor.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// Tab or Shift+Tab in the editor.
    #[doc(alias = "tab-key")]
    TabKey,
    /// An explicit application command.
    #[doc(alias = "imperative")]
    Imperative,
}

/// The result of dispatching a key to the active editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineEditKey {
    /// This key belongs to the editor or another interaction.
    Ignored,
    /// Save succeeded. Tab can move to the next or previous cell.
    Saved(InlineEditReason),
    /// Save was rejected. Keep the editor mounted.
    Rejected,
    /// The draft was discarded.
    Cancelled,
}

/// The current inline edit and the input state to render for it.
#[derive(Clone, Debug)]
pub struct InlineDraft {
    /// Identity of the edited value.
    pub id: SharedString,
    /// Current draft text.
    pub text: String,
    /// Why the editing session was started.
    pub reason: InlineEditReason,
    select_all: bool,
}

impl InlineDraft {
    /// Initial byte selection for a bound input. Typed starts use an end caret.
    #[must_use]
    pub fn initial_selection(&self) -> Range<usize> {
        if self.select_all {
            0..self.text.len()
        } else {
            self.text.len()..self.text.len()
        }
    }
}

/// A composable inline edit controller for a cell, row, or other value holder.
///
/// Bind the draft to the application's text input, and pass its key and
/// focus-out events to this controller along with its current saved value.
#[derive(Debug, Default)]
pub struct InlineEdit {
    draft: Option<InlineDraft>,
    binding: Option<EditBinding>,
    origin: Option<FocusHandle>,
    holder: Option<FocusHandle>,
    editor: Option<FocusHandle>,
}

impl InlineEdit {
    /// Identifies the current editor.
    #[must_use]
    pub fn editing(&self) -> Option<&SharedString> {
        self.draft.as_ref().map(|draft| &draft.id)
    }

    /// Starts an edit using the owner's current value and disabled predicate.
    pub fn start(
        &mut self,
        id: impl Into<SharedString>,
        text: Option<&str>,
        reason: InlineEditReason,
    ) -> bool {
        let id = id.into();
        let Some(binding) = &self.binding else {
            return false;
        };
        let disabled = binding
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(&id));
        let value = (binding.value)(&id);
        self.start_draft(id, &value, disabled, text, reason)
    }

    /// Handles Enter, F2 and printable keys on an item using the owner's options.
    pub fn keydown(&mut self, id: impl Into<SharedString>, event: &KeyDownEvent) -> bool {
        let id = id.into();
        let Some(binding) = &self.binding else {
            return false;
        };
        let disabled = binding
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(&id));
        let value = (binding.value)(&id);
        self.display_key(id, &value, disabled, event)
    }

    /// Opens the editor after a double-click on a value.
    pub fn dblclick(&mut self, id: impl Into<SharedString>, event: &MouseDownEvent) -> bool {
        event.click_count == 2 && self.start(id, None, InlineEditReason::DoubleClick)
    }

    /// Saves the current edit using the owner's value and commit callbacks.
    pub fn end(&mut self, reason: InlineEditReason, event: Option<InputEvent>) -> bool {
        let (Some(binding), Some(id)) = (&self.binding, self.editing()) else {
            return false;
        };
        let saved = (binding.value)(id);
        let save = binding.commit.clone();
        self.commit_draft(&saved, reason, |id, text, reason| {
            save(id, text, reason, event)
        })
    }

    /// Handles an editor key, passing the native input event to the owner's save callback.
    #[doc(alias = "inputKeydown")]
    pub fn input_keydown(
        &mut self,
        event: &KeyDownEvent,
        mode: EditorMode,
        window: &mut Window,
        cx: &mut App,
    ) -> InlineEditKey {
        let (Some(binding), Some(id)) = (&self.binding, self.editing()) else {
            return InlineEditKey::Ignored;
        };
        let saved = (binding.value)(id);
        let save = binding.commit.clone();
        self.input_key(
            event,
            mode,
            &saved,
            |id, text, reason| save(id, text, reason, Some(InputEvent::Key(event.clone()))),
            window,
            cx,
        )
    }

    /// The active draft, if any.
    #[must_use]
    pub fn draft(&self) -> Option<&InlineDraft> {
        self.draft.as_ref()
    }

    /// Starts an edit with the displayed value or typed replacement.
    fn start_draft(
        &mut self,
        id: impl Into<SharedString>,
        value: &str,
        disabled: bool,
        replacement: Option<&str>,
        reason: InlineEditReason,
    ) -> bool {
        let id = id.into();
        if disabled || self.draft.as_ref().is_some_and(|draft| draft.id == id) {
            return false;
        }
        self.draft = Some(InlineDraft {
            id,
            text: replacement.unwrap_or(value).into(),
            reason,
            select_all: replacement.is_none(),
        });
        self.origin = None;
        self.holder = None;
        self.editor = None;
        if let Some(binding) = &self.binding {
            (binding.set)(self.editing().cloned());
        }
        true
    }

    /// Starts editing from Enter, F2, or a printable non-space character.
    fn display_key(
        &mut self,
        id: impl Into<SharedString>,
        value: &str,
        disabled: bool,
        event: &KeyDownEvent,
    ) -> bool {
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        if self.draft.is_some() || modifiers.control || modifiers.platform || modifiers.alt {
            return false;
        }
        match stroke.key.as_str() {
            "enter" | "f2" => {
                self.start_draft(id, value, disabled, None, InlineEditReason::EditKey)
            }
            _ => crate::printable_key(stroke)
                .filter(|character| *character != ' ')
                .is_some_and(|character| {
                    let mut buffer = [0; 4];
                    self.start_draft(
                        id,
                        value,
                        disabled,
                        Some(character.encode_utf8(&mut buffer)),
                        InlineEditReason::r#type,
                    )
                }),
        }
    }

    /// Attaches focus restoration and focuses the input after it mounts.
    #[doc(alias = "bindInput")]
    pub fn bind_input(
        &mut self,
        input: FocusHandle,
        origin: Option<FocusHandle>,
        holder: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        let selection = self.draft.as_ref()?.initial_selection();
        self.origin = origin;
        self.holder = holder;
        self.editor = Some(input.clone());
        input.focus(window, cx);
        Some(selection)
    }

    /// Updates the draft from the text input.
    pub fn set_text(&mut self, text: impl Into<String>) {
        if let Some(draft) = &mut self.draft {
            draft.text = text.into();
        }
    }

    /// Commits a changed draft. An unchanged value succeeds without validation.
    fn commit_draft(
        &mut self,
        saved: &str,
        reason: InlineEditReason,
        commit: impl FnOnce(&str, &str, InlineEditReason) -> bool,
    ) -> bool {
        let Some(draft) = &self.draft else {
            return false;
        };
        if draft.text != saved && !commit(&draft.id, &draft.text, reason) {
            return false;
        }
        self.cancel();
        true
    }

    /// Discards the draft and unbinds the input.
    pub fn cancel(&mut self) {
        self.draft = None;
        if let Some(binding) = &self.binding {
            (binding.set)(None);
        }
        self.editor = None;
        self.origin = None;
        self.holder = None;
    }

    /// Saves on blur while keeping a rejected edit available for correction.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
    fn focus_out(
        &mut self,
        saved: &str,
        commit: impl FnOnce(&str, &str, InlineEditReason) -> bool,
    ) -> bool {
        self.commit_draft(saved, InlineEditReason::FocusOut, commit)
    }

    /// Handles input keys and restores focus when the originating control still owns it.
    /// The caller supplies the input's current IME composition and multiline status.
    fn input_key(
        &mut self,
        event: &KeyDownEvent,
        mode: EditorMode,
        saved: &str,
        commit: impl FnOnce(&str, &str, InlineEditReason) -> bool,
        window: &mut Window,
        cx: &mut App,
    ) -> InlineEditKey {
        if self.draft.is_none() || mode.composing {
            return InlineEditKey::Ignored;
        }
        let stroke = &event.keystroke;
        let reason = match stroke.key.as_str() {
            "enter" if !(mode.multiline && stroke.modifiers.shift) => InlineEditReason::EnterKey,
            "escape" => InlineEditReason::EscapeKey,
            "tab" => InlineEditReason::TabKey,
            _ => return InlineEditKey::Ignored,
        };
        let focused = self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.is_focused(window));
        let back = self
            .origin
            .as_ref()
            .filter(|origin| origin.is_rendered(window))
            .or(self.holder.as_ref())
            .filter(|handle| handle.is_rendered(window))
            .cloned();
        window.prevent_default();
        cx.stop_propagation();
        let result = if reason == InlineEditReason::EscapeKey {
            self.cancel();
            InlineEditKey::Cancelled
        } else if self.commit_draft(saved, reason, commit) {
            InlineEditKey::Saved(reason)
        } else {
            if focused && let Some(editor) = &self.editor {
                editor.focus(window, cx);
            }
            return InlineEditKey::Rejected;
        };
        if focused && let Some(back) = back {
            back.focus(window, cx);
        }
        result
    }
}

/// State of the bound editor when a key arrives.
#[derive(Debug, Default, Clone, Copy)]
pub struct EditorMode {
    /// A native input method owns the current key.
    pub composing: bool,
    /// Shift+Enter inserts a newline.
    pub multiline: bool,
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;

    #[test]
    fn inline_edit_binding_updates_the_owner_and_retries_a_rejected_commit() {
        let store = Store::new(None::<SharedString>, []);
        let mut edit = create_inline_edit(
            store.clone(),
            InlineEditOptions {
                key: ("editing", |state| state),
                value: Rc::new(|_| "Report".into()),
                commit: Rc::new(|id, text, reason, _| {
                    assert_eq!(id, "report");
                    assert_eq!(reason, InlineEditReason::EnterKey);
                    !text.is_empty()
                }),
                disabled: Some(Rc::new(|id| id == "locked")),
            },
        );
        assert!(!edit.start("locked", None, InlineEditReason::Imperative));
        assert!(edit.start("report", Some(""), InlineEditReason::r#type));
        assert_eq!(store.get().as_deref(), Some("report"));
        assert!(!edit.end(InlineEditReason::EnterKey, None));
        assert_eq!(store.get().as_deref(), Some("report"));
        edit.set_text("New report");
        assert!(edit.end(InlineEditReason::EnterKey, None));
        assert_eq!(store.get(), None);
    }

    #[test]
    fn validation_keeps_draft_and_unchanged_save_skips_callback() {
        let mut edit = InlineEdit::default();
        assert!(edit.start_draft("file", "report", false, None, InlineEditReason::EditKey));
        assert_eq!(edit.draft().unwrap().initial_selection(), 0..6);
        edit.set_text("");
        assert!(!edit.focus_out("report", |id, text, reason| {
            assert_eq!((id, text, reason), ("file", "", InlineEditReason::FocusOut));
            false
        }));
        assert!(edit.draft().is_some());
        edit.set_text("report");
        assert!(
            edit.commit_draft("report", InlineEditReason::TabKey, |_, _, _| panic!(
                "unchanged"
            ))
        );
        assert!(edit.draft().is_none());
    }

    #[gpui::test]
    fn inline_edit_commits_once_after_composition(cx: &mut gpui::TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| TestEditor);
        visual.update(|window, cx| {
            let mut edit = InlineEdit::default();
            let typed = KeyDownEvent {
                keystroke: gpui::Keystroke::parse("x").unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            assert!(edit.display_key("cell", "old", false, &typed));
            assert_eq!(edit.draft().unwrap().initial_selection(), 1..1);
            let tab = KeyDownEvent {
                keystroke: gpui::Keystroke::parse("tab").unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            let mut commits = Vec::new();
            let mut commit = |id: &str, text: &str, reason| {
                commits.push((id.to_owned(), text.to_owned(), reason));
                true
            };
            assert_eq!(
                edit.input_key(
                    &tab,
                    EditorMode {
                        composing: true,
                        multiline: false
                    },
                    "old",
                    &mut commit,
                    window,
                    cx,
                ),
                InlineEditKey::Ignored
            );
            assert_eq!(
                edit.input_key(&tab, EditorMode::default(), "old", &mut commit, window, cx),
                InlineEditKey::Saved(InlineEditReason::TabKey)
            );
            assert_eq!(
                commits,
                [("cell".into(), "x".into(), InlineEditReason::TabKey)]
            );
            assert!(edit.draft().is_none());

            let enter = key_event("enter");
            assert!(edit.display_key("cell", "old", false, &enter));
            edit.set_text("東京");
            assert_eq!(
                edit.input_key(
                    &enter,
                    EditorMode {
                        composing: true,
                        multiline: false
                    },
                    "old",
                    |_, _, _| panic!("composition must not commit"),
                    window,
                    cx,
                ),
                InlineEditKey::Ignored,
            );
            assert_eq!(edit.draft().unwrap().text, "東京");
            assert_eq!(
                edit.input_key(
                    &enter,
                    EditorMode::default(),
                    "old",
                    |id, text, reason| {
                        assert_eq!(
                            (id, text, reason),
                            ("cell", "東京", InlineEditReason::EnterKey)
                        );
                        true
                    },
                    window,
                    cx
                ),
                InlineEditKey::Saved(InlineEditReason::EnterKey),
            );
        });
    }

    struct TestEditor;

    impl gpui::Render for TestEditor {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div()
        }
    }

    #[test]
    fn typed_start_collapses_selection_and_cancel_discards_draft() {
        let mut edit = InlineEdit::default();
        assert!(edit.start_draft("file", "report", false, Some("é"), InlineEditReason::r#type));
        assert_eq!(edit.draft().unwrap().initial_selection(), 2..2);
        assert!(!edit.start_draft("file", "report", false, None, InlineEditReason::DoubleClick));
        edit.cancel();
        assert!(edit.draft().is_none());
    }

    #[gpui::test]
    fn inline_edit_restores_mounted_focus_after_save_or_cancel(cx: &mut gpui::TestAppContext) {
        use gpui::{InteractiveElement, ParentElement};
        struct FocusTargets {
            holder: FocusHandle,
            input: FocusHandle,
            origin: FocusHandle,
            next: FocusHandle,
            origin_mounted: bool,
        }

        impl gpui::Render for FocusTargets {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                gpui::div()
                    .id("holder")
                    .track_focus(&self.holder)
                    .children(
                        self.origin_mounted
                            .then(|| gpui::div().id("origin").track_focus(&self.origin)),
                    )
                    .child(gpui::div().id("input").track_focus(&self.input))
                    .child(gpui::div().id("next").track_focus(&self.next))
            }
        }

        let (view, visual) = cx.add_window_view(|_, cx| FocusTargets {
            holder: cx.focus_handle(),
            input: cx.focus_handle(),
            origin: cx.focus_handle(),
            next: cx.focus_handle(),
            origin_mounted: true,
        });
        for (key, origin_mounted) in [
            ("enter", true),
            ("enter", false),
            ("escape", false),
            ("tab", false),
        ] {
            view.update(visual, |view, cx| {
                view.origin_mounted = origin_mounted;
                cx.notify();
            });
            visual.run_until_parked();
            let (holder, origin, input, next) = view.read_with(visual, |view, _| {
                (
                    view.holder.clone(),
                    view.origin.clone(),
                    view.input.clone(),
                    view.next.clone(),
                )
            });
            visual.update(|window, cx| {
                let mut edit = InlineEdit::default();
                let start = if key == "escape" { "x" } else { "enter" };
                assert!(edit.display_key("a", "Alpha", false, &key_event(start)));
                let (text, selection) = if key == "escape" {
                    ("x", 1..1)
                } else {
                    ("Alpha", 0..5)
                };
                assert_eq!(edit.draft().unwrap().text, text);
                assert_eq!(
                    edit.bind_input(
                        input.clone(),
                        Some(origin.clone()),
                        Some(holder.clone()),
                        window,
                        cx
                    ),
                    Some(selection)
                );
                assert!(input.is_focused(window));
                edit.set_text("Alpha 2");
                let mut saved = None;
                let result = edit.input_key(
                    &key_event(key),
                    EditorMode::default(),
                    "Alpha",
                    |_, text, reason| {
                        saved = Some((text.to_owned(), reason));
                        true
                    },
                    window,
                    cx,
                );
                assert!(edit.draft().is_none());
                match key {
                    "enter" => {
                        assert_eq!(saved, Some(("Alpha 2".into(), InlineEditReason::EnterKey)))
                    }
                    "escape" => {
                        assert_eq!(result, InlineEditKey::Cancelled);
                        assert!(saved.is_none());
                    }
                    _ => {
                        assert_eq!(result, InlineEditKey::Saved(InlineEditReason::TabKey));
                        assert!(if origin_mounted { &origin } else { &holder }.is_focused(window));
                        next.focus(window, cx);
                    }
                }
                assert!(
                    if key == "tab" {
                        &next
                    } else if origin_mounted {
                        &origin
                    } else {
                        &holder
                    }
                    .is_focused(window)
                );
            });
            if key == "tab" {
                visual.run_until_parked();
                visual.update(|window, _| assert!(next.is_focused(window)));
            }
        }
    }

    fn key_event(key: &'static str) -> KeyDownEvent {
        KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }
    }
}
