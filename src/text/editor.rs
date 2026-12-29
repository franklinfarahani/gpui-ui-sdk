use super::TextField;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Task, WeakEntity, Window,
};
use std::{collections::BTreeMap, ops::Range};

/// An atomic token in a text editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Token {
    /// Kind of token, such as a mention or file.
    pub r#type: String,
    /// Application value represented by the token.
    pub value: String,
    /// Display and fallback text.
    pub label: String,
    /// Stable identity. An empty string asks the editor to generate one.
    pub id: String,
    /// Whether the token is resolving or requires attention.
    pub status: Option<TokenStatus>,
    /// Rendering metadata. The text codec does not serialize it.
    pub data: Option<BTreeMap<String, serde_json::Value>>,
}

/// State of an unresolved token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenStatus {
    /// A pending insertion is awaiting its result.
    Pending,
    /// An insertion requires user action to resolve.
    Unresolved,
}

/// A token to insert. The editor supplies its identity when left empty.
pub type TokenInsert = Token;

/// A half-open text range in the adapter's offset units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    /// Inclusive start offset.
    pub start: usize,
    /// Exclusive end offset.
    pub end: usize,
}

impl From<Range<usize>> for TextRange {
    fn from(range: Range<usize>) -> Self {
        Self {
            start: range.start,
            end: range.end,
        }
    }
}

/// Text bounds in GPUI window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRect {
    /// Left edge.
    pub x: Pixels,
    /// Top edge.
    pub y: Pixels,
    /// Width.
    pub width: Pixels,
    /// Height.
    pub height: Pixels,
}

/// Something that happened in an editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorChange {
    /// An edit changed the text.
    Input {
        /// Text inserted in the previous document's range.
        inserted: String,
        /// Replaced range before the edit.
        range: TextRange,
        /// Whether the edit came from a native input interaction.
        user: bool,
    },
    /// The selection or caret changed.
    Selection,
    /// The input method began composing.
    CompositionStart,
    /// The input method finished composing.
    CompositionEnd,
}

/// Content passed to a text adapter's replace operation.
#[derive(Clone, Debug)]
pub enum EditorContent {
    /// Plain editable text.
    Text(String),
    /// An atomic token. Plain text editors insert its label.
    Token(TokenInsert),
}

impl From<String> for EditorContent {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for EditorContent {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<TokenInsert> for EditorContent {
    fn from(token: TokenInsert) -> Self {
        Self::Token(token)
    }
}

type ChangeListener = Box<dyn FnMut(EditorChange, &mut App)>;
type PendingToken = Task<Result<Option<TokenPatch>, String>>;

/// Supplied fields from a successful token resolution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenPatch {
    /// Replacement token kind.
    pub r#type: Option<String>,
    /// Replacement token value.
    pub value: Option<String>,
    /// Replacement display label.
    pub label: Option<String>,
    /// Replacement token status.
    pub status: Option<TokenStatus>,
    /// Replacement rendering metadata.
    pub data: Option<BTreeMap<String, serde_json::Value>>,
}

/// Options for replacing an editor range.
#[derive(Default)]
pub struct EditorReplaceOptions {
    /// Keeps a token pending until resolution. An error removes the token.
    pub pending: Option<PendingToken>,
}

impl std::fmt::Debug for EditorReplaceOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EditorReplaceOptions")
            .field("pending", &self.pending.is_some())
            .finish()
    }
}

/// Native editor operations used by a suggestion menu.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a UI SDK TextEditorAdapter",
    label = "implement TextEditorAdapter or use text_field_adapter for a native text field"
)]
pub trait TextEditorAdapter {
    /// The native focus handle that receives editor keys, when available.
    fn element(&self, cx: &App) -> Option<FocusHandle>;
    /// Text ending at the caret, alongside the starting offset.
    #[doc(alias = "textBefore")]
    fn text_before(&self, length: usize, window: &Window, cx: &App) -> Option<(String, usize)>;
    /// The current selection, only while focused.
    fn selection(&self, window: &Window, cx: &App) -> Option<TextRange>;
    /// Bounds at a text offset for positioning an anchored element.
    #[doc(alias = "rectAt")]
    fn rect_at(&self, offset: usize, cx: &App) -> Option<TextRect>;
    /// Replaces the range as one native undo step and places the caret after it.
    fn replace(
        &self,
        range: TextRange,
        content: EditorContent,
        options: EditorReplaceOptions,
        window: &mut Window,
        cx: &mut App,
    );
    /// Observes changes until the returned subscription is dropped.
    fn subscribe(&self, listener: ChangeListener, cx: &mut App) -> Option<Subscription>;
    /// Whether the input method is composing.
    fn composing(&self, cx: &App) -> bool;
    /// Whether this editor accepts atomic tokens.
    fn tokens(&self) -> bool;
    /// Requests submission through the editor's owner.
    fn submit(&self, window: &mut Window, cx: &mut App);
}

/// A native input or textarea that provides an editor adapter.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not provide a native text field adapter",
    label = "use a native TextField or Textarea"
)]
pub trait TextFieldAdapterTarget: Sized + 'static {
    /// Connects an adapter to the field without retaining the entity.
    fn text_adapter(field: WeakEntity<Self>) -> impl TextEditorAdapter;
}

/// Creates an adapter for a native input or textarea. The adapter uses
/// UTF-8 byte offsets and does not keep the editor alive.
#[must_use]
#[doc(alias = "textFieldAdapter")]
pub fn text_field_adapter<T: TextFieldAdapterTarget>(
    field: &Entity<T>,
) -> impl TextEditorAdapter + use<T> {
    T::text_adapter(field.downgrade())
}

pub(crate) trait NativeEditor: Sized + 'static {
    fn editor_focus(&self) -> &FocusHandle;
    fn editor_text(&self) -> &str;
    fn editor_selection(&self) -> Range<usize>;
    fn editor_bounds(&self, offset: usize) -> Option<Bounds<Pixels>>;
    fn editor_replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    fn editor_snapshot(&self) -> Snapshot;
    fn editor_composing(&self) -> bool;
    fn editor_submit(&self, window: &mut Window, cx: &mut Context<Self>);
}

impl<T: NativeEditor> TextFieldAdapterTarget for T {
    fn text_adapter(field: WeakEntity<Self>) -> impl TextEditorAdapter {
        FieldAdapter(field)
    }
}

struct FieldAdapter<T>(WeakEntity<T>);

impl<T: NativeEditor> TextEditorAdapter for FieldAdapter<T> {
    fn element(&self, cx: &App) -> Option<FocusHandle> {
        self.0
            .upgrade()
            .map(|field| field.read(cx).editor_focus().clone())
    }

    fn text_before(&self, length: usize, window: &Window, cx: &App) -> Option<(String, usize)> {
        let field = self.0.upgrade()?;
        let field = field.read(cx);
        if !field.editor_focus().is_focused(window) {
            return None;
        }
        let end = field.editor_selection().end;
        let start = field
            .editor_text()
            .ceil_char_boundary(end.saturating_sub(length));
        Some((field.editor_text().get(start..end)?.to_owned(), start))
    }

    fn selection(&self, window: &Window, cx: &App) -> Option<TextRange> {
        let field = self.0.upgrade()?;
        let field = field.read(cx);
        field
            .editor_focus()
            .is_focused(window)
            .then(|| field.editor_selection().into())
    }

    fn rect_at(&self, offset: usize, cx: &App) -> Option<TextRect> {
        let field = self.0.upgrade()?;
        let field = field.read(cx);
        if !field.editor_text().is_char_boundary(offset) {
            return None;
        }
        let bounds = field.editor_bounds(offset)?;
        Some(TextRect {
            x: bounds.origin.x,
            y: bounds.origin.y,
            width: bounds.size.width,
            height: bounds.size.height,
        })
    }

    fn replace(
        &self,
        range: TextRange,
        content: EditorContent,
        _: EditorReplaceOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(field) = self.0.upgrade() else {
            return;
        };
        field.update(cx, |field, cx| {
            let range = range.start..range.end;
            if field.editor_text().get(range.clone()).is_none() {
                return;
            }
            let text = match &content {
                EditorContent::Text(text) => text,
                EditorContent::Token(token) => &token.label,
            };
            field.editor_replace(range, text, window, cx);
        });
    }

    fn subscribe(&self, mut listener: ChangeListener, cx: &mut App) -> Option<Subscription> {
        let field = self.0.upgrade()?;
        let mut previous = field.read(cx).editor_snapshot();
        Some(cx.observe(&field, move |field, cx| {
            let next = field.read(cx).editor_snapshot();
            if previous.composing != next.composing {
                listener(
                    if next.composing {
                        EditorChange::CompositionStart
                    } else {
                        EditorChange::CompositionEnd
                    },
                    cx,
                );
            }
            if previous.text != next.text {
                let (range, inserted) = text_diff(&previous.text, &next.text);
                listener(
                    EditorChange::Input {
                        inserted: inserted.to_owned(),
                        range: range.into(),
                        user: previous.edit.0 != next.edit.0 && next.edit.1,
                    },
                    cx,
                );
            }
            // selection() becomes absent on blur, even at unchanged offsets.
            if previous.focused != next.focused || previous.selection != next.selection {
                listener(EditorChange::Selection, cx);
            }
            previous = next;
        }))
    }

    fn composing(&self, cx: &App) -> bool {
        self.0
            .upgrade()
            .is_some_and(|field| field.read(cx).editor_composing())
    }

    fn tokens(&self) -> bool {
        false
    }

    fn submit(&self, window: &mut Window, cx: &mut App) {
        if let Some(field) = self.0.upgrade() {
            field.update(cx, |field, cx| field.editor_submit(window, cx));
        }
    }
}

// GPUI runs focus listeners during drawing. In this phase notify() marks
// the view dirty but does not deliver the observer effect used by subscribe.
pub(crate) fn notify_editor_focus<T: 'static>(cx: &mut Context<T>) {
    let editor = cx.entity_id();
    cx.defer(move |cx| cx.notify(editor));
}

pub(crate) struct Snapshot {
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
    pub(crate) focused: bool,
    pub(crate) composing: bool,
    pub(crate) edit: (u64, bool),
}

impl<const PASSWORD: bool> NativeEditor for TextField<PASSWORD> {
    fn editor_focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn editor_text(&self) -> &str {
        self.value()
    }

    fn editor_selection(&self) -> Range<usize> {
        self.edit.selection()
    }

    fn editor_bounds(&self, offset: usize) -> Option<Bounds<Pixels>> {
        Some(self.geometry.as_ref()?.rectangle(offset..offset))
    }

    fn editor_replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, text, None, false, window, cx);
    }

    fn editor_snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.committed_value().to_owned(),
            selection: self.edit.selection(),
            focused: self.focused,
            composing: self.is_composing(),
            edit: self.editor_edit,
        }
    }

    fn editor_composing(&self) -> bool {
        self.is_composing()
    }

    fn editor_submit(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = &self.form {
            form.request(window, cx);
        }
    }
}

pub(crate) fn text_diff<'a>(before: &str, after: &'a str) -> (Range<usize>, &'a str) {
    let start = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    let end = before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    (start..before.len() - end, &after[start..after.len() - end])
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;
    use crate::text::TextInput;
    use gpui::{EntityInputHandler, TestAppContext, VisualContext};
    use std::{cell::RefCell, rc::Rc};

    #[gpui::test]
    fn word_arrows_follow_the_active_paragraph_and_selection_endpoint(cx: &mut TestAppContext) {
        use crate::input::editor::{Textarea, TextareaOptions};
        use crate::platform::{ShortcutPlatform, set_platform};

        fn exercise<T: TextFieldAdapterTarget + EntityInputHandler>(
            field: Entity<T>,
            cx: &mut gpui::VisualTestContext,
        ) {
            let adapter = text_field_adapter(&field);
            cx.update(|window, cx| {
                set_platform(cx, ShortcutPlatform::Other);
                adapter.element(cx).unwrap().focus(window, cx);
            });
            // Input ranges use the platform's UTF-16 units. The public
            // adapter reports the corresponding UTF-8 byte offsets.
            for (range, key, expected) in [
                (0..0, "ctrl-left", 4..4),
                (0..0, "ctrl-right", 0..0),
                (5..5, "ctrl-right", 5..5),
                (1..4, "ctrl-left", 9..9),
                (1..4, "ctrl-right", 5..5),
                (1..4, "ctrl-shift-left", 2..9),
                (1..4, "ctrl-shift-right", 2..5),
            ] {
                field.update_in(cx, |field, window, cx| {
                    field.set_selected_text_range(range.clone(), window, cx);
                });
                cx.simulate_keystrokes(key);
                cx.update(|window, cx| {
                    assert_eq!(
                        adapter.selection(window, cx),
                        Some(expected.into()),
                        "{key} {range:?}"
                    );
                });
            }
            field.update_in(cx, |field, window, cx| {
                field.set_selected_text_range(5..5, window, cx);
            });
            cx.simulate_keystrokes("ctrl-backspace");
            cx.update(|window, cx| {
                assert_eq!(adapter.text_before(20, window, cx), Some(("אב ".into(), 0)));
            });
        }
        let (input, view) = cx.add_window_view(|window, cx| {
            TextInput::new("Name", window, cx).with_default_value("אב גד")
        });
        exercise(input, view);
        let (area, view) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: "אב גד".into(),
                    ..Default::default()
                },
                cx,
            )
        });
        exercise(area.clone(), view);
        for (text, caret, key, expected) in [
            ("ab\nגד", 2, "ctrl-right", 3),
            ("ab\nגד", 3, "ctrl-left", 7),
            ("ab\nגד", 3, "ctrl-right", 3),
            ("אב\ncd", 2, "ctrl-left", 5),
            ("אב\ncd", 3, "ctrl-right", 7),
            ("ab\n cd", 2, "ctrl-right", 6),
            ("ab\n\ncd", 3, "ctrl-left", 2),
            ("one אבג two", 5, "ctrl-left", 4),
            ("one אבג two", 5, "ctrl-right", 10),
            ("אב gd דה", 4, "ctrl-left", 7),
            ("אב gd דה", 4, "ctrl-right", 5),
        ] {
            area.update_in(view, |area, window, cx| {
                area.set_value(text, window, cx);
                area.set_selected_text_range(caret..caret, window, cx);
            });
            view.simulate_keystrokes(key);
            view.update(|window, cx| {
                assert_eq!(
                    text_field_adapter(&area).selection(window, cx),
                    Some((expected..expected).into()),
                    "{text:?} {key} {caret}"
                );
            });
        }
    }

    #[gpui::test]
    fn adapter_reports_one_input_for_a_committed_composition(cx: &mut TestAppContext) {
        use crate::input::editor::{Textarea, TextareaOptions};

        fn check<T: TextFieldAdapterTarget + EntityInputHandler>(
            field: Entity<T>,
            cx: &mut gpui::VisualTestContext,
            unmark: bool,
        ) {
            let adapter = text_field_adapter(&field);
            let seen = Rc::new(RefCell::new(Vec::new()));
            let log = seen.clone();
            let subscription = cx.update(|window, cx| {
                adapter.element(cx).unwrap().focus(window, cx);
                field.update(cx, |field, cx| {
                    field.set_selected_text_range(4..4, window, cx);
                });
                adapter
                    .subscribe(
                        Box::new(move |change, _| {
                            if change != EditorChange::Selection {
                                log.borrow_mut().push(change);
                            }
                        }),
                        cx,
                    )
                    .unwrap()
            });
            for draft in ["やまだ", "山田"] {
                cx.update(|window, cx| {
                    field.update(cx, |field, cx| {
                        field.replace_and_mark_text_in_range(None, draft, None, window, cx);
                    });
                    assert!(adapter.composing(cx));
                });
                assert_eq!(*seen.borrow(), [EditorChange::CompositionStart]);
            }
            cx.update(|window, cx| {
                field.update(cx, |field, cx| {
                    if unmark {
                        field.unmark_text(window, cx);
                    } else {
                        field.replace_text_in_range(None, "山田", window, cx);
                    }
                });
                assert!(!adapter.composing(cx));
                assert_eq!(
                    adapter.text_before(10, window, cx),
                    Some(("hi @山田".into(), 0))
                );
            });
            let expected = [
                EditorChange::CompositionStart,
                EditorChange::CompositionEnd,
                EditorChange::Input {
                    range: TextRange { start: 4, end: 4 },
                    inserted: "山田".into(),
                    user: true,
                },
            ];
            assert_eq!(*seen.borrow(), expected);
            drop(subscription);
            cx.update(|window, cx| {
                field.update(cx, |field, cx| {
                    field.replace_text_in_range(None, "!", window, cx)
                });
                assert_eq!(
                    adapter.text_before(11, window, cx),
                    Some(("hi @山田!".into(), 0))
                );
            });
            assert_eq!(*seen.borrow(), expected);
        }

        for unmark in [true, false] {
            let (input, view) = cx.add_window_view(|window, cx| {
                TextInput::new("Name", window, cx).with_default_value("hi @")
            });
            check(input, view, unmark);
            let (area, view) = cx.add_window_view(|_, cx| {
                Textarea::new(
                    TextareaOptions {
                        default_value: "hi @".into(),
                        ..Default::default()
                    },
                    cx,
                )
            });
            check(area, view, unmark);
        }
    }

    #[gpui::test]
    fn adapter_reports_selection_when_focus_moves_without_editing(cx: &mut TestAppContext) {
        use crate::input::editor::{Textarea, TextareaOptions};
        use gpui::{AppContext as _, IntoElement, ParentElement as _, Render, div};

        struct Pair(Entity<TextInput>, Entity<Textarea>);
        impl Render for Pair {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.clone()).child(self.1.clone())
            }
        }

        let mut page = crate::testing::mount(cx, |window, cx| {
            Pair(
                cx.new(|cx| TextInput::new("Title", window, cx).with_default_value("abc")),
                cx.new(|cx| {
                    Textarea::new(
                        TextareaOptions {
                            default_value: "abc".into(),
                            ..Default::default()
                        },
                        cx,
                    )
                }),
            )
        });
        let (input, area) =
            page.read(|view, _, _| (text_field_adapter(&view.0), text_field_adapter(&view.1)));
        page.context().update(|window, _| window.activate_window());
        let fields: [&dyn TextEditorAdapter; 2] = [&input, &area];
        for (current, other) in [(0, 1), (1, 0)] {
            let editor = fields[current];
            page.context()
                .update(|window, cx| editor.element(cx).unwrap().focus(window, cx));
            page.settle();
            let caret = page.read(|_, window, cx| editor.selection(window, cx).unwrap());
            let seen = Rc::new(RefCell::new(Vec::new()));
            let log = seen.clone();
            let subscription = page.context().update(|_, cx| {
                editor
                    .subscribe(Box::new(move |change, _| log.borrow_mut().push(change)), cx)
                    .unwrap()
            });
            for target in [other, current] {
                page.context()
                    .update(|window, cx| fields[target].element(cx).unwrap().focus(window, cx));
                page.settle();
                assert_eq!(
                    page.read(|_, window, cx| editor.selection(window, cx)),
                    (target == current).then_some(caret)
                );
                assert_eq!(seen.take(), [EditorChange::Selection]);
            }
            drop(subscription);
            page.context()
                .update(|window, cx| fields[other].element(cx).unwrap().focus(window, cx));
            page.settle();
            assert!(seen.borrow().is_empty());
        }
    }

    #[gpui::test]
    fn adapter_cleanup_releases_one_listener_and_allows_the_editor_to_expire(
        cx: &mut TestAppContext,
    ) {
        use gpui::AppContext as _;

        let (_root, cx) = cx.add_window_view(|window, cx| TextInput::new("Root", window, cx));
        let field = cx.update(|window, cx| cx.new(|cx| TextInput::new("Draft", window, cx)));
        let adapter = text_field_adapter(&field);
        let first = Rc::new(RefCell::new(Vec::new()));
        let second = Rc::new(RefCell::new(Vec::new()));
        let [first_guard, second_guard] = cx.update(|_, cx| {
            [&first, &second].map(|seen| {
                let seen = Rc::clone(seen);
                adapter
                    .subscribe(
                        Box::new(move |change, _| {
                            if matches!(change, EditorChange::Input { .. }) {
                                seen.borrow_mut().push(change);
                            }
                        }),
                        cx,
                    )
                    .unwrap()
            })
        });

        field.update(cx, |field, cx| field.set_value("one", cx));
        let inserted = EditorChange::Input {
            range: TextRange { start: 0, end: 0 },
            inserted: "one".into(),
            user: false,
        };
        assert_eq!(first.take(), std::slice::from_ref(&inserted));
        assert_eq!(second.take(), [inserted]);

        drop(first_guard);
        field.update(cx, |field, cx| field.set_value("one two", cx));
        assert!(first.borrow().is_empty());
        assert_eq!(
            second.take(),
            [EditorChange::Input {
                range: TextRange { start: 3, end: 3 },
                inserted: " two".into(),
                user: false,
            }]
        );

        drop(field);
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(adapter.element(cx).is_none());
            assert!(adapter.selection(window, cx).is_none());
            assert!(adapter.text_before(5, window, cx).is_none());
            assert!(adapter.rect_at(0, cx).is_none());
            assert!(!adapter.composing(cx));
            assert!(adapter.subscribe(Box::new(|_, _| {}), cx).is_none());
            adapter.replace(
                TextRange { start: 0, end: 0 },
                "expired".into(),
                EditorReplaceOptions::default(),
                window,
                cx,
            );
            adapter.submit(window, cx);
        });
        assert!(second.borrow().is_empty());
        drop(second_guard);
    }

    #[gpui::test]
    fn adapter_reports_user_and_programmatic_edits_distinctly(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|window, cx| TextInput::new("Name", window, cx));
        let adapter = text_field_adapter(&field);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let _subscription = cx.update(|window, cx| {
            let focus = field.read(cx).focus.clone();
            focus.focus(window, cx);
            adapter.subscribe(
                Box::new(move |change, _| {
                    if let EditorChange::Input { user, .. } = change {
                        log.borrow_mut().push(user);
                    }
                }),
                cx,
            )
        });
        cx.simulate_input("@");
        cx.update(|window, cx| {
            adapter.replace(
                TextRange { start: 1, end: 1 },
                EditorContent::from("ada "),
                EditorReplaceOptions::default(),
                window,
                cx,
            );
            assert_eq!(
                adapter.selection(window, cx),
                Some(TextRange { start: 5, end: 5 })
            );
            assert_eq!(adapter.text_before(4, window, cx), Some(("ada ".into(), 1)));
        });
        assert_eq!(*seen.borrow(), [true, false]);
    }

    #[gpui::test]
    fn adapter_exposes_byte_offsets_from_native_utf16_selection(cx: &mut TestAppContext) {
        let (field, cx) = cx.add_window_view(|window, cx| {
            TextInput::new("Name", window, cx).with_default_value("a😀é")
        });
        let adapter = text_field_adapter(&field);
        cx.focus(&field);
        cx.update(|window, cx| {
            field.update(cx, |field, cx| {
                field.set_selected_text_range(3..3, window, cx);
            });
            assert_eq!(
                adapter.selection(window, cx),
                Some(TextRange { start: 5, end: 5 })
            );
            assert_eq!(adapter.text_before(4, window, cx), Some(("😀".into(), 1)));
            assert_eq!(adapter.text_before(3, window, cx), Some(("".into(), 5)));
            assert!(adapter.rect_at(2, cx).is_none());
            assert!(adapter.rect_at(5, cx).is_some());
            adapter.replace(
                TextRange { start: 1, end: 5 },
                EditorContent::from("猫"),
                EditorReplaceOptions::default(),
                window,
                cx,
            );
            assert_eq!(field.read(cx).value(), "a猫é");
            assert_eq!(
                adapter.selection(window, cx),
                Some(TextRange { start: 4, end: 4 })
            );
        });
    }

    #[gpui::test]
    fn adapter_reads_the_focused_textarea_caret(cx: &mut TestAppContext) {
        use crate::input::editor::{Textarea, TextareaOptions};
        let (field, cx) = cx.add_window_view(|_, cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: "hi @".into(),
                    ..Default::default()
                },
                cx,
            )
        });
        let adapter = text_field_adapter(&field);
        cx.update(|window, cx| {
            assert!(adapter.selection(window, cx).is_none());
            let focus = adapter.element(cx).unwrap();
            focus.focus(window, cx);
            field.update(cx, |field, cx| {
                field.set_selected_text_range(4..4, window, cx);
            });
            assert_eq!(
                adapter.selection(window, cx),
                Some(TextRange { start: 4, end: 4 })
            );
            assert_eq!(adapter.text_before(2, window, cx), Some((" @".into(), 2)));
            adapter.replace(
                TextRange { start: 4, end: 4 },
                EditorContent::from("Ada"),
                EditorReplaceOptions::default(),
                window,
                cx,
            );
            assert_eq!(field.read(cx).value(), "hi @Ada");
        });
    }
}
