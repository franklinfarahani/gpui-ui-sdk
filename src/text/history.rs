use super::{TextChangeHandler, TextChangeReason, allows_text_change};
use crate::kernel::InputEvent;
use gpui::KeyDownEvent;
use std::collections::BTreeMap;

type WriteValue<T> = Box<dyn FnMut(&T, &KeyDownEvent) -> bool>;
type AtEdge = Box<dyn Fn(HistoryDirection, &KeyDownEvent) -> bool>;
type EntryKey<T> = Box<dyn Fn(&T) -> String>;

/// The callbacks used to read and replace a field's value during recall.
pub struct InputHistoryOptions<T> {
    /// Earlier values, oldest first.
    pub entries: Box<dyn Fn() -> Option<Vec<T>>>,
    /// The current field value.
    pub read: Box<dyn Fn() -> T>,
    /// Writes a recalled value. Returning false cancels the change.
    pub write: WriteValue<T>,
    /// Whether the field yields this arrow to history. Custom editors use
    /// this to check caret position, composition, read-only state and menus.
    #[doc(alias = "atEdge")]
    pub at_edge: Option<AtEdge>,
    /// Stable key used to follow an entry as the history list changes.
    #[doc(alias = "getEntryKey")]
    pub get_entry_key: Option<EntryKey<T>>,
}

impl<T> std::fmt::Debug for InputHistoryOptions<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InputHistoryOptions")
            .finish_non_exhaustive()
    }
}

/// Creates a history cursor using the field's read and write callbacks.
#[must_use]
#[doc(alias = "createInputHistory")]
pub fn create_input_history<T>(options: InputHistoryOptions<T>) -> InputHistory<T> {
    InputHistory {
        options: Some(options),
        ..InputHistory::default()
    }
}

/// Direction of a history recall.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HistoryDirection {
    /// Recall an older entry.
    Up,
    /// Recall a newer entry or restore the typing draft.
    Down,
}

/// A history cursor that preserves temporary edits and the current typing draft.
#[derive(Debug)]
pub struct InputHistory<T> {
    entries: Vec<T>,
    at: usize,
    edits: BTreeMap<usize, T>,
    options: Option<InputHistoryOptions<T>>,
}

impl<T> Default for InputHistory<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            at: 0,
            edits: BTreeMap::new(),
            options: None,
        }
    }
}

impl<T: Clone + PartialEq> InputHistory<T> {
    /// Forgets temporary edits and starts at the typing draft.
    pub fn reset(&mut self) {
        if let Some(options) = &self.options {
            self.entries = (options.entries)().unwrap_or_default();
        }
        self.at = self.entries.len();
        self.edits.clear();
    }

    fn replace_entries(&mut self, entries: &[T]) {
        self.entries = entries.to_vec();
        self.at = entries.len();
        self.edits.clear();
    }

    /// Updates the entries while following existing entries and their edits by key.
    fn follow<K: Ord>(&mut self, entries: &[T], key: impl Fn(&T) -> K) {
        if self.entries == entries {
            return;
        }
        let shown = self.entries.get(self.at).map(&key);
        let typing = self.edits.remove(&self.entries.len());
        let edits: BTreeMap<_, _> = std::mem::take(&mut self.edits)
            .into_iter()
            .map(|(index, value)| (key(&self.entries[index]), value))
            .collect();
        self.entries = entries.to_vec();
        self.at = entries.len();
        for (index, entry) in entries.iter().enumerate() {
            let id = key(entry);
            if self.at == entries.len() && shown.as_ref() == Some(&id) {
                self.at = index;
            }
            if let Some(edit) = edits.get(&id) {
                self.edits.insert(index, edit.clone());
            }
        }
        if let Some(typing) = typing {
            self.edits.insert(entries.len(), typing);
        }
    }

    /// Updates unkeyed entries. Changes restart recall at the typing draft.
    fn sync(&mut self, entries: &[T]) {
        if self.entries != entries {
            self.replace_entries(entries);
        }
    }

    /// Handles an unmodified GPUI history arrow if the editor yields it.
    /// A successful write should place the caret at the end. The caller
    /// consumes the GPUI event when this returns true.
    pub fn keydown(&mut self, event: &KeyDownEvent) -> bool {
        let Some(direction) = FieldRecall::direction(&event.keystroke) else {
            return false;
        };
        let Some(mut options) = self.options.take() else {
            return false;
        };
        let handled = options
            .at_edge
            .as_ref()
            .is_none_or(|edge| edge(direction, event))
            && {
                let entries = (options.entries)().unwrap_or_default();
                if let Some(key) = options.get_entry_key.as_ref() {
                    self.follow(&entries, key);
                } else {
                    self.sync(&entries);
                }
                self.next(direction).is_some()
                    && self.step(direction, (options.read)(), |value| {
                        (options.write)(value, event)
                    })
            };
        self.options = Some(options);
        handled
    }

    fn next(&self, direction: HistoryDirection) -> Option<usize> {
        match direction {
            HistoryDirection::Up => self.at.checked_sub(1),
            HistoryDirection::Down => (self.at < self.entries.len()).then_some(self.at + 1),
        }
    }

    /// Steps after the renderer has checked caret position, modifiers, IME,
    /// read-only state, and any menu that owns the arrows. A veto keeps the cursor.
    fn step(
        &mut self,
        direction: HistoryDirection,
        current: T,
        write: impl FnOnce(&T) -> bool,
    ) -> bool {
        let Some(next) = self.next(direction) else {
            return false;
        };
        self.edits.insert(self.at, current);
        let Some(value) = self.edits.get(&next).or_else(|| self.entries.get(next)) else {
            return false;
        };
        if !write(value) {
            return false;
        }
        self.at = next;
        true
    }
}

type RecallFilter = Box<dyn Fn(&str, &gpui::Keystroke) -> bool>;

#[derive(Default)]
pub(crate) struct FieldRecall {
    history: InputHistory<String>,
    suspended: bool,
    filter: Option<RecallFilter>,
}

impl std::fmt::Debug for FieldRecall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldRecall")
            .field("history", &self.history)
            .field("suspended", &self.suspended)
            .finish_non_exhaustive()
    }
}

impl FieldRecall {
    pub(crate) fn set_entries(&mut self, entries: Vec<String>) {
        self.history.sync(&entries);
    }

    pub(crate) fn reset(&mut self) {
        self.history.at = self.history.entries.len();
        self.history.edits.clear();
    }

    pub(crate) fn suspend(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    pub(crate) fn is_suspended(&self) -> bool {
        self.suspended
    }

    pub(crate) fn set_filter(&mut self, filter: impl Fn(&str, &gpui::Keystroke) -> bool + 'static) {
        self.filter = Some(Box::new(filter));
    }

    pub(crate) fn direction(key: &gpui::Keystroke) -> Option<HistoryDirection> {
        let modifiers = key.modifiers;
        if modifiers.alt || modifiers.control || modifiers.platform || modifiers.shift {
            return None;
        }
        match key.key.as_str() {
            "up" => Some(HistoryDirection::Up),
            "down" => Some(HistoryDirection::Down),
            _ => None,
        }
    }

    pub(crate) fn step(
        &mut self,
        direction: HistoryDirection,
        current: &str,
        event: &KeyDownEvent,
        change: Option<&TextChangeHandler>,
    ) -> Result<Option<String>, ()> {
        if self.suspended {
            return Ok(None);
        }
        let mut result = Ok(None);
        self.history.step(direction, current.to_owned(), |value| {
            if self
                .filter
                .as_ref()
                .is_some_and(|filter| !filter(value, &event.keystroke))
                || !allows_text_change(
                    change,
                    value,
                    TextChangeReason::HistoryKey,
                    Some(InputEvent::Key(event.clone())),
                )
            {
                result = Err(());
                false
            } else {
                result = Ok(Some(value.clone()));
                true
            }
        });
        result
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;
    use gpui::Keystroke;
    use std::{cell::Cell, rc::Rc};
    #[test]
    fn history_keeps_keyed_edits_and_the_typing_draft() {
        let mut history = InputHistory::default();
        let entries = [(1, "first"), (2, "second")];
        history.follow(&entries, |entry| entry.0);
        assert!(!history.step(HistoryDirection::Up, (0, "draft"), |_| false));
        assert!(
            history.step(HistoryDirection::Up, (0, "draft"), |entry| *entry
                == (2, "second"))
        );
        assert!(
            history.step(HistoryDirection::Up, (2, "edited"), |entry| *entry
                == (1, "first"))
        );
        history.follow(&[(1, "first"), (2, "different"), (3, "new")], |entry| {
            entry.0
        });
        assert!(
            history.step(HistoryDirection::Down, (1, "first"), |entry| *entry
                == (2, "edited"))
        );
        assert!(
            history.step(HistoryDirection::Down, (2, "edited"), |entry| *entry
                == (3, "new"))
        );
        assert!(
            history.step(HistoryDirection::Down, (3, "new"), |entry| *entry
                == (0, "draft"))
        );
    }

    #[test]
    fn history_consumes_only_accepted_arrows_and_restores_the_typing_draft() {
        let displayed = Rc::new(Cell::new("draft"));
        let read = displayed.clone();
        let write = displayed.clone();
        let mut veto = true;
        let mut history = create_input_history(InputHistoryOptions {
            entries: Box::new(|| Some(vec!["first", "second"])),
            read: Box::new(move || read.get()),
            write: Box::new(move |value, event| {
                if std::mem::take(&mut veto) {
                    assert_eq!(*value, "second");
                    assert_eq!(event.keystroke.key, "up");
                    return false;
                }
                write.set(*value);
                true
            }),
            at_edge: None,
            get_entry_key: None,
        });
        let keydown = |key| KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        let up = keydown("up");
        let down = keydown("down");
        assert!(!history.keydown(&up));
        assert_eq!(displayed.get(), "draft");
        for (event, expected) in [
            (&up, "second"),
            (&up, "first"),
            (&down, "second"),
            (&down, "draft"),
        ] {
            assert!(history.keydown(event));
            assert_eq!(displayed.get(), expected);
        }
        assert!(!history.keydown(&down));
    }

    #[test]
    fn token_history_respects_editor_edges_modifiers_and_reset() {
        let tokens = Rc::new(std::cell::RefCell::new(Vec::new()));
        let read = tokens.clone();
        let write = tokens.clone();
        let edge = Rc::new(Cell::new(false));
        let at_edge = edge.clone();
        let mut history = create_input_history(InputHistoryOptions {
            entries: Box::new(|| Some(vec![vec!["a", "b"]])),
            read: Box::new(move || read.borrow().clone()),
            write: Box::new(move |value, _| {
                write.replace(value.clone());
                true
            }),
            at_edge: Some(Box::new(move |_, _| at_edge.get())),
            get_entry_key: None,
        });
        let mut press = |key| {
            history.keydown(&KeyDownEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            })
        };
        assert!(!press("up"));
        edge.set(true);
        for key in ["shift-up", "alt-up", "ctrl-up", "cmd-up"] {
            assert!(!press(key));
        }
        assert!(tokens.borrow().is_empty());
        assert!(press("up"));
        assert_eq!(*tokens.borrow(), ["a", "b"]);
        history.reset();
        assert!(!history.keydown(&KeyDownEvent {
            keystroke: Keystroke::parse("down").unwrap(),
            is_held: false,
            prefer_character_input: false,
        }));
    }

    #[test]
    fn input_history_sync_sees_entries_appended_to_the_same_list() {
        let mut entries = vec!["one"];
        let mut history = InputHistory::default();
        history.sync(&entries);
        assert!(history.step(HistoryDirection::Up, "", |value| *value == "one"));
        entries.push("two");
        history.sync(&entries);
        assert!(history.step(HistoryDirection::Up, "", |value| *value == "two"));
    }
}
