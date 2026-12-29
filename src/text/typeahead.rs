use super::folding::Folder;
use crate::{kernel::Attrs, navigation::Item};
use gpui::KeyDownEvent;
use std::time::Duration;

/// A typeahead buffer driven by timestamps supplied by the caller.
#[derive(Clone, Debug)]
pub struct Typeahead {
    timeout: Duration,
    last_input: Option<Duration>,
    query: String,
    last_key: String,
    cycling: bool,
}

impl Default for Typeahead {
    fn default() -> Self {
        create_typeahead(None)
    }
}

impl Typeahead {
    /// Creates an empty buffer with the given idle timeout.
    #[must_use]
    pub(crate) fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            last_input: None,
            query: String::new(),
            last_key: String::new(),
            cycling: false,
        }
    }

    /// Clears the current query.
    pub fn reset(&mut self) {
        self.last_input = None;
        self.query.clear();
        self.last_key.clear();
        self.cycling = false;
    }

    /// Reports whether the query is still active at a timestamp from the same clock.
    #[must_use]
    pub fn active(&self, now: Duration) -> bool {
        self.last_input
            .and_then(|last| now.checked_sub(last))
            .is_some_and(|elapsed| elapsed < self.timeout)
    }

    /// Adds a printable character and returns the next matching item, wrapping
    /// in list order. Call with keyboard shortcuts already filtered out. Space
    /// continues an active query. Matching ignores case and combining marks and trims
    /// surrounding label whitespace. Use [`label_of`] for displayed text.
    /// Keys longer than one UTF-16 unit are ignored. Disabled items can match.
    ///
    /// Repeated keys prefer a full prefix match (such as "ll" for "Llama"),
    /// then cycle through matches for the repeated character.
    pub fn search(
        &mut self,
        items: &[impl AsRef<str>],
        current: Option<usize>,
        key: char,
        now: Duration,
    ) -> Option<usize> {
        self.search_where(items, current, key, now, |_| true)
    }

    /// Searches only enabled items, as in a native select.
    pub(crate) fn search_enabled(
        &mut self,
        items: &[Item],
        current: Option<usize>,
        key: char,
        now: Duration,
    ) -> Option<usize> {
        self.search_where(items, current, key, now, |item| !item.disabled)
    }

    fn search_where<T: AsRef<str>>(
        &mut self,
        items: &[T],
        current: Option<usize>,
        key: char,
        now: Duration,
        accepts: impl Fn(&T) -> bool,
    ) -> Option<usize> {
        if !self.active(now) {
            self.reset();
        }
        if key.len_utf16() != 1 || (key == ' ' && self.query.is_empty()) {
            return None;
        }

        let folder = Folder::user();
        let mut folded = folder.fold(&key.to_string());
        if folded.is_empty() {
            folded.push(key);
        }
        self.cycling = folded == self.last_key && (self.cycling || self.query.chars().count() == 1);
        self.query.push_str(&folded);
        self.last_key = folded;
        self.last_input = Some(now);

        let current = current.filter(|&index| index < items.len());
        let at_current = current.unwrap_or(0);
        let after_current = current.map_or(0, |index| index + 1);
        let scan = |prefix: &str, start| {
            let (before, after) = items.split_at(start);
            after
                .iter()
                .chain(before)
                .position(|item| {
                    if !accepts(item) {
                        return false;
                    }
                    folder
                        .fold(item.as_ref())
                        .trim_matches(space)
                        .starts_with(prefix)
                })
                .map(|offset| {
                    if offset < after.len() {
                        start + offset
                    } else {
                        offset - after.len()
                    }
                })
        };
        if self.cycling {
            scan(&self.query, at_current).or_else(|| {
                let start = if self.last_key.chars().count() == 1 {
                    after_current
                } else {
                    at_current
                };
                scan(&self.last_key, start)
            })
        } else {
            let start = if self.query.chars().count() == 1 {
                after_current
            } else {
                at_current
            };
            scan(&self.query, start)
        }
    }
}

/// Starts an empty typeahead query. Omitting the timeout uses 500 milliseconds.
#[must_use]
#[doc(alias = "createTypeahead")]
pub fn create_typeahead(timeout: Option<Duration>) -> Typeahead {
    Typeahead::new(timeout.unwrap_or(Duration::from_millis(500)))
}

/// Whether this key types one printable character without a shortcut modifier.
#[must_use]
#[doc(alias = "isTypeaheadKey")]
pub fn is_typeahead_key(event: &KeyDownEvent) -> bool {
    let stroke = &event.keystroke;
    let modifiers = stroke.modifiers;
    if modifiers.alt || modifiers.control || modifiers.platform {
        return false;
    }
    let key = stroke.key_char.as_deref().unwrap_or(&stroke.key);
    if key == "space" {
        return true;
    }
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|ch| ch.len_utf16() == 1 && !ch.is_control())
        && chars.next().is_none()
}

// ECMAScript trim and \s include the byte order mark and exclude NEXT LINE.
pub(crate) fn space(ch: char) -> bool {
    ch == '\u{feff}' || (ch != '\u{85}' && ch.is_whitespace())
}

pub(crate) fn visible_label(text: &str) -> String {
    text.split(space)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The visible text a user would type to find a part, or its accessible
/// name when it has no visible text.
///
/// Pass only text that the part displays, omitting shortcut hints and
/// hidden descendants. Arbitrary GPUI elements cannot be inspected for text.
#[must_use]
#[doc(alias = "labelOf")]
pub fn label_of(text: &str, attrs: &Attrs) -> String {
    let visible = visible_label(text);
    if visible.is_empty() {
        attrs.label.as_deref().unwrap_or_default().to_owned()
    } else {
        visible
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;

    fn items(labels: &[&str], disabled: &[usize]) -> Vec<Item> {
        labels
            .iter()
            .enumerate()
            .map(|(index, label)| Item {
                label: (*label).to_owned(),
                disabled: disabled.contains(&index),
            })
            .collect()
    }

    #[test]
    fn typeahead_matches_decomposed_and_precomposed_accents() {
        assert_eq!(Folder::user().fold("Éditer"), "editer");
        let list = items(&["Fichier", "Éditer", "E\u{301}toile"], &[]);
        let mut search = Typeahead::default();
        assert_eq!(search.search(&list, None, 'e', Duration::ZERO), Some(1));
        assert_eq!(search.search(&list, Some(1), 'é', Duration::ZERO), Some(2));
    }

    #[test]
    fn typeahead_cycles_case_insensitively_and_expires() {
        let list = items(&["  Apple ", "Banana", "Apricot"], &[]);
        let mut search = Typeahead::default();
        let at = Duration::from_millis;
        assert_eq!(search.search(&list, None, ' ', at(0)), None);
        assert_eq!(search.search(&list, None, 'A', at(0)), Some(0));
        assert_eq!(search.search(&list, Some(0), 'a', at(100)), Some(2));
        assert_eq!(search.search(&list, Some(2), 'a', at(200)), Some(0));
        assert!(search.active(at(699)));
        assert!(!search.active(at(700)));
        assert_eq!(search.search(&list, Some(0), 'b', at(700)), Some(1));
        search.reset();
        assert!(!search.active(at(700)));

        let labels = ["Lamp", "Lock", "Loop", "Note"];
        let mut current = None;
        for (time, expected) in [(800, 0), (900, 1), (1000, 2), (1100, 0)] {
            current = search.search(&labels, current, 'l', at(time));
            assert_eq!(current, Some(expected));
        }

        search.reset();
        assert_eq!(search.search(&["Open file"], None, ' ', at(1100)), None);
        assert!(!search.active(at(1100)));
    }

    #[test]
    fn typeahead_prefers_full_repeated_prefix_and_continues_at_current() {
        let list = items(&["Lime", "Llama", "Long Lake"], &[]);
        let mut search = Typeahead::default();
        let now = Duration::ZERO;
        assert_eq!(search.search(&list, None, 'l', now), Some(0));
        assert_eq!(search.search(&list, Some(0), 'l', now), Some(1));
        assert_eq!(search.search(&list, Some(1), 'a', now), Some(1));
        search.reset();
        assert_eq!(search.search(&list, Some(1), 'l', now), Some(2));
        for key in "ong ".chars() {
            assert_eq!(search.search(&list, Some(2), key, now), Some(2));
        }

        for (labels, expected) in [
            (["Lamp", "llama", "Lock"], 1),
            (["Lamp", "Lock", "llama"], 2),
        ] {
            search.reset();
            assert_eq!(search.search(&labels, None, 'l', now), Some(0));
            assert_eq!(search.search(&labels, Some(0), 'l', now), Some(expected));
        }

        search.reset();
        assert_eq!(
            search.search(&["Date", "Delete"], Some(0), 'd', now),
            Some(1)
        );

        search.reset();
        let labels = ["Share", "Show sidebar"];
        assert_eq!(search.search(&labels, Some(0), 's', now), Some(1));
        assert_eq!(search.search(&labels, Some(1), 'h', now), Some(1));
        assert_eq!(search.search(&labels, Some(1), 'a', now), Some(0));

        search.reset();
        let labels = ["Shade", "Share", "Show sidebar"];
        let mut current = Some(0);
        for key in "sha".chars() {
            // The first letter moves off Shade. Both names match the longer
            // prefixes, so restarting from the first item would lose Share.
            current = search.search(&labels, current, key, now);
            assert_eq!(current, Some(1));
        }
    }

    #[test]
    fn typeahead_searches_from_the_first_item_without_a_highlight() {
        let list = items(&["Bar", "Car", "Bat"], &[]);
        let mut search = Typeahead::default();
        assert_eq!(search.search(&list, None, 'b', Duration::ZERO), Some(0));
        assert_eq!(search.search(&list, None, 'a', Duration::ZERO), Some(0));
    }

    #[test]
    fn typeahead_enabled_search_skips_disabled_matches() {
        let list = items(&["Apple", "Banana", "Cherry", "Blueberry"], &[2]);
        let mut search = Typeahead::default();
        assert_eq!(
            search.search_enabled(&list, None, 'c', Duration::ZERO),
            None
        );
        search.reset();
        assert_eq!(
            search.search_enabled(&list, Some(1), 'b', Duration::ZERO),
            Some(3)
        );
    }

    #[test]
    fn typeahead_enabled_search_starts_after_disabled_current() {
        let list = items(&["Apple", "Avocado", "Banana", "Apricot"], &[1]);
        let mut search = Typeahead::default();
        assert_eq!(
            search.search_enabled(&list, Some(1), 'a', Duration::ZERO),
            Some(3)
        );
    }

    #[test]
    fn typeahead_matches_non_latin_and_collapses_visible_whitespace() {
        let list = items(&["Файл", "Журнал"], &[]);
        let mut search = Typeahead::default();
        assert_eq!(search.search(&list, None, 'ж', Duration::ZERO), Some(1));

        fn trace(labels: &[impl AsRef<str>]) -> Vec<usize> {
            let mut search = create_typeahead(None);
            let mut current = None;
            "open f"
                .chars()
                .map(|key| {
                    current = search.search(labels, current, key, Duration::ZERO);
                    current.unwrap()
                })
                .collect()
        }
        let raw = [" Open    file ", "Open folder"];
        assert_eq!(trace(&raw), [0, 0, 0, 0, 0, 1]);
        let visible = raw.map(|label| label_of(label, &Attrs::default()));
        assert_eq!(trace(&visible), [0; 6]);
        assert_eq!(
            label_of(" \u{feff}Open\u{feff}\tfile ", &Attrs::default()),
            "Open file"
        );
        assert_eq!(trace(&["\u{feff}Open file"]), [0; 6]);
    }

    #[test]
    fn typeahead_ignores_keys_longer_than_one_utf16_unit_without_resetting() {
        let mut event = KeyDownEvent {
            keystroke: gpui::Keystroke::parse("a").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        assert!(is_typeahead_key(&event));
        event.keystroke.key_char = Some("🦀".into());
        assert!(!is_typeahead_key(&event));
        let mut search = create_typeahead(None);
        let labels = ["🦀", "Ab", "Banana"];
        assert_eq!(search.search(&labels, None, 'a', Duration::ZERO), Some(1));
        assert_eq!(
            search.search(&labels, Some(1), '🦀', Duration::from_millis(200)),
            None
        );
        assert_eq!(
            search.search(&labels, Some(1), 'b', Duration::from_millis(201)),
            Some(1)
        );
    }
}
