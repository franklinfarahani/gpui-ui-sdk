use std::ops::Range;

use gpui::{App, FocusHandle, KeyDownEvent, SharedString, Window};

/// The input or command that started or finished an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineEditReason {
    /// Enter or F2 on the display value.
    EditKey,
    /// Typing a printable character on the display value.
    Type,
    /// Double-clicking the display value.
    DoubleClick,
    /// Enter in the editor.
    EnterKey,
    /// Escape in the editor.
    EscapeKey,
    /// Focus moved outside the editor.
    FocusOut,
    /// Tab or Shift+Tab in the editor.
    TabKey,
    /// An explicit application command.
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
    origin: Option<FocusHandle>,
    holder: Option<FocusHandle>,
    editor: Option<FocusHandle>,
}

impl InlineEdit {
    /// The active draft, if any.
    #[must_use]
    pub fn draft(&self) -> Option<&InlineDraft> {
        self.draft.as_ref()
    }

    /// Starts an edit with the displayed value or typed replacement.
    pub fn start(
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
        true
    }

    /// Starts editing from Enter, F2, or a printable non-space character.
    pub fn display_key(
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
            "enter" | "f2" => self.start(id, value, disabled, None, InlineEditReason::EditKey),
            _ => crate::printable_key(stroke)
                .filter(|character| *character != ' ')
                .is_some_and(|character| {
                    let mut buffer = [0; 4];
                    self.start(
                        id,
                        value,
                        disabled,
                        Some(character.encode_utf8(&mut buffer)),
                        InlineEditReason::Type,
                    )
                }),
        }
    }

    /// Attaches focus restoration and focuses the input after it mounts.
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
    pub fn end(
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
        self.editor = None;
        self.origin = None;
        self.holder = None;
    }

    /// Saves on blur while keeping a rejected edit available for correction.
    pub fn focus_out(
        &mut self,
        saved: &str,
        commit: impl FnOnce(&str, &str, InlineEditReason) -> bool,
    ) -> bool {
        self.end(saved, InlineEditReason::FocusOut, commit)
    }

    /// Handles input keys and restores focus when the originating control still owns it.
    /// The caller supplies the input's current IME composition and multiline status.
    pub fn input_key(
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
        } else if self.end(saved, reason, commit) {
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "scroll")))]
mod tests {
    use super::*;

    #[test]
    fn validation_keeps_draft_and_unchanged_save_skips_callback() {
        let mut edit = InlineEdit::default();
        assert!(edit.start("file", "report", false, None, InlineEditReason::EditKey));
        assert_eq!(edit.draft().unwrap().initial_selection(), 0..6);
        edit.set_text("");
        assert!(!edit.focus_out("report", |id, text, reason| {
            assert_eq!((id, text, reason), ("file", "", InlineEditReason::FocusOut));
            false
        }));
        assert!(edit.draft().is_some());
        edit.set_text("report");
        assert!(
            edit.end("report", InlineEditReason::TabKey, |_, _, _| panic!(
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
        assert!(edit.start("file", "report", false, Some("é"), InlineEditReason::Type));
        assert_eq!(edit.draft().unwrap().initial_selection(), 2..2);
        assert!(!edit.start("file", "report", false, None, InlineEditReason::DoubleClick));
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
