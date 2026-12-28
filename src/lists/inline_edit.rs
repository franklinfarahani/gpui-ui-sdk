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
    get: Box<dyn Fn() -> Option<SharedString>>,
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
    let read = store.clone();
    InlineEdit {
        binding: EditBinding {
            get: Box::new(move || field(&mut read.get()).take()),
            set: Box::new(move |id| {
                store.update(vec![key.clone()], false, |state| *field(state) = id);
            }),
            value: options.value,
            commit: options.commit,
            disabled: options.disabled,
        },
        text: String::new(),
        typed: false,
        origin: None,
        holder: None,
        editor: None,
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

/// A composable inline edit controller for a cell, row, or other value holder.
///
/// Create with [`create_inline_edit`]. Mount [`Self::draft`] in a native input
/// and report the input text through [`Self::set_text`] before saving.
#[derive(Debug)]
pub struct InlineEdit {
    binding: EditBinding,
    text: String,
    typed: bool,
    origin: Option<FocusHandle>,
    holder: Option<FocusHandle>,
    editor: Option<FocusHandle>,
}

impl InlineEdit {
    /// Reads the editing id from the owner's current store snapshot.
    #[must_use]
    pub fn editing(&self) -> Option<SharedString> {
        (self.binding.get)()
    }

    /// Starts an edit using the owner's current value or a typed replacement.
    pub fn start(
        &mut self,
        id: impl Into<SharedString>,
        text: Option<&str>,
        _reason: InlineEditReason,
    ) -> bool {
        let id = id.into();
        if self
            .binding
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(&id))
            || self.editing().as_ref() == Some(&id)
        {
            return false;
        }
        self.text = text.map_or_else(|| (self.binding.value)(&id), str::to_owned);
        self.typed = text.is_some();
        self.unbind();
        (self.binding.set)(Some(id));
        true
    }

    /// Handles Enter, F2 and printable keys on an item using the owner's options.
    pub fn keydown(&mut self, id: impl Into<SharedString>, event: &KeyDownEvent) -> bool {
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt || self.editing().is_some() {
            return false;
        }
        match stroke.key.as_str() {
            "enter" | "f2" => self.start(id, None, InlineEditReason::EditKey),
            _ => crate::printable_key(stroke)
                .filter(|character| *character != ' ')
                .is_some_and(|character| {
                    let mut buffer = [0; 4];
                    self.start(
                        id,
                        Some(character.encode_utf8(&mut buffer)),
                        InlineEditReason::r#type,
                    )
                }),
        }
    }

    /// Opens the editor after a double-click on a value.
    pub fn dblclick(&mut self, id: impl Into<SharedString>, event: &MouseDownEvent) -> bool {
        event.click_count == 2 && self.start(id, None, InlineEditReason::DoubleClick)
    }

    /// Saves a changed draft. A rejected save keeps the editor available for correction.
    pub fn end(&mut self, reason: InlineEditReason, event: Option<InputEvent>) -> bool {
        let Some(id) = self.editing() else {
            return false;
        };
        if self.text != (self.binding.value)(&id)
            && !(self.binding.commit)(&id, &self.text, reason, event)
        {
            return false;
        }
        self.cancel();
        true
    }

    /// The text to mount in the native input during an active edit.
    #[must_use]
    pub fn draft(&self) -> Option<&str> {
        self.editing().and(Some(self.text.as_str()))
    }

    /// Focuses the mounted input and returns its initial UTF-8 byte selection.
    #[doc(alias = "bindInput")]
    pub fn bind_input(
        &mut self,
        input: FocusHandle,
        origin: Option<FocusHandle>,
        holder: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        let len = self.draft()?.len();
        self.origin = origin;
        self.holder = holder;
        self.editor = Some(input.clone());
        input.focus(window, cx);
        Some(if self.typed { len..len } else { 0..len })
    }

    /// Updates the draft from the text input.
    pub fn set_text(&mut self, text: impl Into<String>) {
        if self.editing().is_some() {
            self.text = text.into();
        }
    }

    /// Discards the draft and unbinds the input.
    pub fn cancel(&mut self) {
        self.unbind();
        self.text.clear();
        self.typed = false;
        (self.binding.set)(None);
    }

    fn unbind(&mut self) {
        self.editor = None;
        self.origin = None;
        self.holder = None;
    }

    /// Handles editor keys, forwarding save events and restoring focus to the initiating control.
    #[doc(alias = "inputKeydown")]
    pub fn input_keydown(
        &mut self,
        event: &KeyDownEvent,
        mode: EditorMode,
        window: &mut Window,
        cx: &mut App,
    ) -> InlineEditKey {
        if mode.composing || self.editing().is_none() {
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
        // GPUI can dispatch a second action on the newly focused control
        // after prevent_default, including Enter or Tab in the web host.
        cx.stop_propagation();
        let result = if reason == InlineEditReason::EscapeKey {
            self.cancel();
            InlineEditKey::Cancelled
        } else if self.end(reason, Some(InputEvent::Key(event.clone()))) {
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
    use std::cell::{Cell, RefCell};

    #[test]
    fn bound_edit_reads_owner_id_and_discards_a_cleared_draft() {
        let store = Store::new(None::<SharedString>, []);
        let mut edit = create_inline_edit(
            store.clone(),
            InlineEditOptions {
                key: ("editing", |state| state),
                value: Rc::new(|_| "old".into()),
                commit: Rc::new(|_, _, _, _| panic!("cleared drafts cannot commit")),
                disabled: None,
            },
        );

        store.update(vec!["editing"], false, |id| *id = Some("cell".into()));
        assert_eq!(edit.editing().as_deref(), Some("cell"));
        assert!(!edit.start("cell", None, InlineEditReason::Imperative));
        assert!(!edit.keydown("other", &key_event("enter")));

        store.update(vec!["editing"], false, |id| *id = None);
        assert!(edit.start("cell", Some("changed"), InlineEditReason::Imperative));
        store.update(vec!["editing"], false, |id| *id = None);
        assert!(edit.editing().is_none());
        assert!(!edit.end(InlineEditReason::FocusOut, None));
        assert!(edit.start("cell", None, InlineEditReason::Imperative));
        assert_eq!(store.get().as_deref(), Some("cell"));
    }

    #[gpui::test]
    fn bound_edit_only_calls_options_for_eligible_starts_and_saves(cx: &mut gpui::TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| TestEditor);
        visual.update(|window, cx| {
            let disabled = Rc::new(Cell::new(0));
            let value = Rc::new(Cell::new(0));
            let commits = Rc::new(Cell::new(0));
            let store = Store::new(None::<SharedString>, []);
            let mut edit = create_inline_edit(
                store,
                InlineEditOptions {
                    key: ("editing", |state| state),
                    value: Rc::new({
                        let value = value.clone();
                        move |_| {
                            value.set(value.get() + 1);
                            "old".into()
                        }
                    }),
                    commit: Rc::new({
                        let commits = commits.clone();
                        move |id, text, reason, event| {
                            assert_eq!(
                                (id, text, reason),
                                ("cell", "x", InlineEditReason::EnterKey)
                            );
                            assert!(matches!(event, Some(InputEvent::Key(_))));
                            commits.set(commits.get() + 1);
                            true
                        }
                    }),
                    disabled: Some(Rc::new({
                        let disabled = disabled.clone();
                        move |id| {
                            disabled.set(disabled.get() + 1);
                            id == "locked"
                        }
                    })),
                },
            );
            let counts = || (disabled.get(), value.get(), commits.get());
            for key in ["up", "space", "ctrl-x"] {
                assert!(!edit.keydown("cell", &key_event(key)));
            }
            assert_eq!(counts(), (0, 0, 0));
            assert!(!edit.keydown("locked", &key_event("enter")));
            assert_eq!(counts(), (1, 0, 0));
            assert!(edit.keydown("cell", &key_event("x")));
            assert!(!edit.start("cell", None, InlineEditReason::Imperative));
            assert_eq!(counts(), (3, 0, 0));

            let standard = EditorMode {
                composing: false,
                multiline: false,
            };
            for (key, composing) in [("left", false), ("enter", true), ("escape", true)] {
                assert_eq!(
                    edit.input_keydown(
                        &key_event(key),
                        EditorMode {
                            composing,
                            ..standard
                        },
                        window,
                        cx
                    ),
                    InlineEditKey::Ignored
                );
            }
            assert_eq!(
                edit.input_keydown(&key_event("escape"), standard, window, cx),
                InlineEditKey::Cancelled
            );
            assert_eq!(counts(), (3, 0, 0));

            assert!(edit.keydown("cell", &key_event("x")));
            assert_eq!(
                edit.input_keydown(&key_event("enter"), standard, window, cx),
                InlineEditKey::Saved(InlineEditReason::EnterKey)
            );
            assert_eq!(counts(), (4, 1, 1));
        });
    }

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

    fn editor(value: &'static str, commit: EditCommit) -> InlineEdit {
        create_inline_edit(
            Store::new(None, []),
            InlineEditOptions {
                key: ((), |editing| editing),
                value: Rc::new(move |_| value.to_owned()),
                commit,
                disabled: None,
            },
        )
    }

    #[test]
    fn validation_keeps_draft_and_unchanged_save_skips_callback() {
        let calls = Rc::new(Cell::new(0));
        let seen = calls.clone();
        let mut edit = editor(
            "report",
            Rc::new(move |id, text, reason, _| {
                assert_eq!((id, text, reason), ("file", "", InlineEditReason::FocusOut));
                seen.set(seen.get() + 1);
                false
            }),
        );
        assert!(edit.start("file", None, InlineEditReason::EditKey));
        edit.set_text("");
        assert!(!edit.end(InlineEditReason::FocusOut, None));
        assert_eq!(edit.draft(), Some(""));
        edit.set_text("report");
        assert!(edit.end(InlineEditReason::TabKey, None));
        assert_eq!(calls.get(), 1);
        assert!(edit.draft().is_none());
    }

    #[gpui::test]
    fn inline_edit_commits_once_after_composition(cx: &mut gpui::TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| TestEditor);
        visual.update(|window, cx| {
            let commits = Rc::new(RefCell::new(Vec::new()));
            let log = commits.clone();
            let mut edit = editor(
                "old",
                Rc::new(move |id, text, reason, _| {
                    assert_eq!(id, "cell");
                    log.borrow_mut().push((text.to_owned(), reason));
                    true
                }),
            );
            for (start, key, text, reason) in [
                ("x", "tab", "x", InlineEditReason::TabKey),
                ("enter", "enter", "東京", InlineEditReason::EnterKey),
            ] {
                assert!(edit.keydown("cell", &key_event(start)));
                if start == "enter" {
                    edit.set_text(text);
                }
                let key = key_event(key);
                assert_eq!(
                    edit.input_keydown(
                        &key,
                        EditorMode {
                            composing: true,
                            multiline: false
                        },
                        window,
                        cx
                    ),
                    InlineEditKey::Ignored
                );
                assert!(commits.borrow().is_empty());
                assert_eq!(edit.draft(), Some(text));
                assert_eq!(
                    edit.input_keydown(&key, EditorMode::default(), window, cx),
                    InlineEditKey::Saved(reason)
                );
                assert_eq!(commits.take(), [(text.to_owned(), reason)]);
                assert!(edit.draft().is_none());
            }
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

    #[gpui::test]
    fn typed_start_collapses_selection_and_cancel_discards_draft(cx: &mut gpui::TestAppContext) {
        let (_, visual) = cx.add_window_view(|_, _| TestEditor);
        visual.update(|window, cx| {
            let mut edit = editor(
                "report",
                Rc::new(|_, _, _, _| panic!("cancel does not save")),
            );
            assert!(edit.start("file", Some("é"), InlineEditReason::r#type));
            assert_eq!(
                edit.bind_input(cx.focus_handle(), None, None, window, cx),
                Some(2..2)
            );
            assert!(!edit.start("file", None, InlineEditReason::DoubleClick));
            edit.cancel();
            assert!(edit.draft().is_none());
        });
    }

    #[gpui::test]
    fn handled_edit_keys_do_not_activate_the_enclosing_control(cx: &mut gpui::TestAppContext) {
        use gpui::{InteractiveElement, ParentElement};
        struct EnclosingControl {
            edit: InlineEdit,
            input: FocusHandle,
            bubbled: Vec<String>,
        }
        impl gpui::Render for EnclosingControl {
            fn render(
                &mut self,
                _: &mut Window,
                cx: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                gpui::div()
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                        this.bubbled.push(event.keystroke.key.clone())
                    }))
                    .child(
                        gpui::div()
                            .id("input")
                            .track_focus(&self.input)
                            .capture_key_down(cx.listener(|this, event, window, cx| {
                                this.edit
                                    .input_keydown(event, EditorMode::default(), window, cx);
                            })),
                    )
            }
        }
        let (parent, visual) = cx.add_window_view(|_, cx| EnclosingControl {
            edit: editor("old", Rc::new(|_, _, _, _| true)),
            input: cx.focus_handle(),
            bubbled: vec![],
        });
        for key in ["enter", "tab", "escape"] {
            parent.update_in(visual, |this, window, cx| {
                assert!(this.edit.start("cell", None, InlineEditReason::Imperative));
                this.edit
                    .bind_input(this.input.clone(), None, None, window, cx);
            });
            visual.simulate_keystrokes("left");
            visual.simulate_keystrokes(key);
            parent.read_with(visual, |this, _| assert!(this.edit.editing().is_none()));
        }
        parent.read_with(visual, |this, _| {
            assert_eq!(this.bubbled, ["left", "left", "left"])
        });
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
                let saved = Rc::new(RefCell::new(None));
                let log = saved.clone();
                let mut edit = editor(
                    "Alpha",
                    Rc::new(move |_, text, reason, _| {
                        log.replace(Some((text.to_owned(), reason)));
                        true
                    }),
                );
                let start = if key == "escape" { "x" } else { "enter" };
                assert!(edit.keydown("a", &key_event(start)));
                let (text, selection) = if key == "escape" {
                    ("x", 1..1)
                } else {
                    ("Alpha", 0..5)
                };
                assert_eq!(edit.draft().unwrap(), text);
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
                let result = edit.input_keydown(&key_event(key), EditorMode::default(), window, cx);
                let saved = saved.take();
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
