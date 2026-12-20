//! Editing models for OTP and token inputs. Text offsets count Unicode scalar values.

use crate::text::Token;
use std::{ops::Range, rc::Rc};
use unicode_normalization::UnicodeNormalization;

/// A horizontal navigation command for the OTP slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKey {
    /// Select the slot visually to the left.
    Left,
    /// Select the slot visually to the right.
    Right,
    /// Select the first slot.
    Home,
    /// Select the final filled slot or the next empty slot.
    End,
}

/// Characters an OTP accepts when typed or pasted.
#[derive(Clone)]
pub enum OtpPattern {
    /// ASCII digits.
    Digits,
    /// ASCII letters.
    Letters,
    /// ASCII letters and digits.
    Alphanumeric,
    /// A per-character predicate.
    Custom(Rc<dyn Fn(char) -> bool>),
}

impl std::fmt::Debug for OtpPattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Digits => "Digits",
            Self::Letters => "Letters",
            Self::Alphanumeric => "Alphanumeric",
            Self::Custom(_) => "Custom(..)",
        })
    }
}

impl OtpPattern {
    /// Tests whether every character is accepted.
    #[must_use]
    pub fn accepts(&self, text: &str) -> bool {
        text.chars().all(|ch| match self {
            Self::Digits => ch.is_ascii_digit(),
            Self::Letters => ch.is_ascii_alphabetic(),
            Self::Alphanumeric => ch.is_ascii_alphanumeric(),
            Self::Custom(test) => test(ch),
        })
    }

    /// Removes separators and normalizes full-width ASCII and script digits on paste.
    /// Returns None for empty paste or when any remaining character is invalid.
    pub fn pasted_code(&self, text: &str) -> Option<String> {
        let code: String = text
            .nfkc()
            .filter(|ch| {
                !ch.is_whitespace() && !matches!(ch, '-' | '\u{feff}' | '\u{2010}'..='\u{2015}')
            })
            .collect();
        if code.is_empty() {
            return None;
        }
        if self.accepts(&code) {
            return Some(code);
        }
        let digits: String = code.chars().map(plain_digit).collect();
        self.accepts(&digits).then_some(digits)
    }
}

fn plain_digit(ch: char) -> char {
    // Zero code points for Unicode decimal digit blocks.
    const ZEROES: &[u32] = &[
        0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66, 0xde6,
        0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10, 0x104a0, 0x10d30, 0x10d40, 0x11066, 0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450,
        0x114d0, 0x11650, 0x116c0, 0x116d0, 0x116da, 0x11730, 0x118e0, 0x11950, 0x11bf0, 0x11c50,
        0x11d50, 0x11da0, 0x11f50, 0x16130, 0x16a60, 0x16ac0, 0x16b50, 0x16d70, 0x1ccf0, 0x1d7ce,
        0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e5f1, 0x1e950, 0x1fbf0,
    ];
    let code = ch as u32;
    ZEROES
        .iter()
        .find(|&&zero| (zero..zero + 10).contains(&code))
        .map_or(ch, |zero| char::from(b'0' + (code - zero) as u8))
}

fn bounded(range: Range<usize>, len: usize) -> Range<usize> {
    range.start.min(range.end).min(len)..range.start.max(range.end).min(len)
}

/// One display slot of an OTP editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtpSlot {
    /// The character occupying the slot.
    pub character: Option<char>,
    /// Whether the focused selection occupies this slot.
    pub active: bool,
    /// Whether the slot needs a drawn caret.
    pub caret: bool,
}

/// A fixed-capacity one-time code and the slot selection used to edit it.
#[derive(Debug, Clone)]
pub struct OtpInput {
    value: Vec<char>,
    capacity: usize,
    pattern: OtpPattern,
    selection: Range<usize>,
    focused: bool,
}

impl OtpInput {
    /// Creates an empty, unfocused editor.
    #[must_use]
    pub fn new(capacity: usize, pattern: OtpPattern) -> Self {
        Self {
            value: Vec::new(),
            capacity,
            pattern,
            selection: 0..0,
            focused: false,
        }
    }

    pub(crate) fn set_pattern(&mut self, pattern: OtpPattern) {
        self.pattern = pattern;
    }

    /// Returns the current code.
    #[must_use]
    pub fn value(&self) -> String {
        self.value.iter().collect()
    }

    /// Returns whether every slot has a character.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.capacity != 0 && self.value.len() == self.capacity
    }

    /// Returns the current selection in slot offsets.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    fn end_selection(&self) -> Range<usize> {
        let end = self.value.len();
        if self.is_complete() {
            end - 1..end
        } else {
            end..end
        }
    }

    /// Focuses the next available slot or the last slot when complete.
    pub fn focus(&mut self) {
        self.focused = true;
        self.selection = self.end_selection();
    }

    /// Hides the active slot and caret.
    pub fn blur(&mut self) {
        self.focused = false;
    }

    /// Focuses and selects the pressed character or the next available slot.
    pub fn press_slot(&mut self, index: usize) {
        self.focused = true;
        self.selection = if index < self.value.len() {
            index..index + 1
        } else {
            self.end_selection()
        };
    }

    /// Selects a range. A collapsed range inside the code selects its slot.
    pub fn select(&mut self, range: Range<usize>) {
        let range = bounded(range, self.value.len());
        self.selection = if !range.is_empty() {
            range
        } else if range.start < self.value.len() {
            range.start..range.start + 1
        } else {
            self.end_selection()
        };
    }

    pub(crate) fn select_exact(&mut self, range: Range<usize>) {
        self.selection = bounded(range, self.value.len());
    }

    /// Moves by one slot or to an endpoint, with visual arrows reversed in RTL.
    pub fn navigate(&mut self, key: SlotKey, rtl: bool) {
        let start = self.selection.start;
        let index = match key {
            SlotKey::Home => 0,
            SlotKey::End => self.value.len(),
            SlotKey::Left | SlotKey::Right if (key == SlotKey::Left) != rtl => {
                start.saturating_sub(usize::from(self.selection.len() <= 1))
            }
            SlotKey::Left | SlotKey::Right => start + usize::from(!self.selection.is_empty()),
        };
        self.select(index..index);
    }

    /// Replaces the code if its length and characters fit.
    pub fn set_value(&mut self, text: &str) -> bool {
        if text.chars().count() > self.capacity || !self.pattern.accepts(text) {
            return false;
        }
        self.value = text.chars().collect();
        self.selection = self.end_selection();
        true
    }

    pub(crate) fn clean_code(&self, text: &str) -> String {
        text.chars()
            .filter(|ch| self.pattern.accepts(ch.encode_utf8(&mut [0; 4])))
            .take(self.capacity)
            .collect()
    }

    pub(crate) fn native_code<'a>(&self, text: &'a str) -> Option<std::borrow::Cow<'a, str>> {
        if self.pattern.accepts(text) {
            Some(text.into())
        } else {
            self.pattern.pasted_code(text).map(Into::into)
        }
    }

    /// Inserts valid text over the selection and advances to the next slot.
    /// An entire code replaces the old code wherever the selection is.
    pub fn insert(&mut self, text: &str) -> bool {
        if self.capacity == 0 || text.is_empty() || !self.pattern.accepts(text) {
            return false;
        }
        let count = text.chars().count();
        let start = if count >= self.capacity {
            self.value = text.chars().take(self.capacity).collect();
            0
        } else {
            let start = self.selection.start;
            self.value.splice(self.selection.clone(), text.chars());
            self.value.truncate(self.capacity);
            start
        };
        let next = start.saturating_add(count).min(self.value.len());
        self.select(next..next);
        true
    }

    /// Normalizes clipboard text before inserting it.
    pub fn paste(&mut self, text: &str) -> bool {
        self.pattern
            .pasted_code(text)
            .is_some_and(|code| self.insert(&code))
    }

    /// Deletes the selection or the adjacent character in the chosen direction.
    pub fn delete(&mut self, backward: bool) -> bool {
        let range = deletion_range(self.selection.clone(), self.value.len(), backward);
        if range.is_empty() {
            return false;
        }
        let start = range.start;
        self.value.drain(range);
        self.select(start..start);
        true
    }

    /// Returns the slot data used to render the code.
    pub fn slots(&self) -> impl Iterator<Item = OtpSlot> + '_ {
        (0..self.capacity).map(|index| {
            let character = self.value.get(index).copied();
            let active = self.focused
                && if self.selection.is_empty() {
                    index == self.selection.start
                } else {
                    self.selection.contains(&index)
                };
            OtpSlot {
                character,
                active,
                caret: active && character.is_none(),
            }
        })
    }
}

fn deletion_range(range: Range<usize>, len: usize, backward: bool) -> Range<usize> {
    if !range.is_empty() {
        range
    } else if backward {
        range.start.saturating_sub(1)..range.start
    } else {
        range.start..(range.start + 1).min(len)
    }
}

/// A run of text or one atomic token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSegment {
    /// Plain editable text.
    Text(String),
    /// One token occupying one offset.
    Token(Token),
}

/// The behavior of a deletion key next to a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenDeletion {
    /// Remove the token in one press.
    Whole,
    /// Select the token first. A second press removes it.
    Select,
    /// Replace the token with its trigger prefix and label.
    Revert,
}

/// The outcome of a token editor deletion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteResult {
    /// The caret was at the boundary and there was nothing to delete.
    Unchanged,
    /// The selection now covers the adjacent token.
    Selected,
    /// The value changed.
    Edited,
}

#[derive(Debug, Clone)]
enum Unit {
    Text(char),
    Token(Token),
}

/// A mixed text and token editor with atomic range edits.
#[derive(Debug, Clone, Default)]
pub struct TokenInput {
    units: Vec<Unit>,
    selection: Range<usize>,
    focused: bool,
}

impl TokenInput {
    /// Constructs an editor with the caret after its initial content.
    #[must_use]
    pub fn new(segments: Vec<TokenSegment>) -> Self {
        let mut editor = Self::default();
        editor.replace_selection(segments);
        editor
    }

    /// Returns the current value, merging adjacent text and omitting empty text.
    #[must_use]
    pub fn value(&self) -> Vec<TokenSegment> {
        let mut segments = Vec::new();
        for unit in &self.units {
            match unit {
                Unit::Token(token) => segments.push(TokenSegment::Token(token.clone())),
                Unit::Text(ch) => {
                    if let Some(TokenSegment::Text(text)) = segments.last_mut() {
                        text.push(*ch);
                    } else {
                        segments.push(TokenSegment::Text(ch.to_string()));
                    }
                }
            }
        }
        segments
    }

    /// Returns the selection in text and token offsets.
    #[must_use]
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    /// Moves the selection, ordering and clamping its endpoints.
    pub fn select(&mut self, range: Range<usize>) {
        self.selection = bounded(range, self.units.len());
    }

    /// Updates focus while retaining the current selection.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// Returns whether the editor has focus.
    #[must_use]
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Replaces the selection and moves the caret after the inserted content.
    pub fn replace_selection(&mut self, segments: Vec<TokenSegment>) {
        let mut units = Vec::new();
        for segment in segments {
            match segment {
                TokenSegment::Text(text) => units.extend(text.chars().map(Unit::Text)),
                TokenSegment::Token(token) => units.push(Unit::Token(token)),
            }
        }
        let end = self.selection.start + units.len();
        self.units.splice(self.selection.clone(), units);
        self.selection = end..end;
    }

    /// Pastes plain text. Empty clipboard content keeps the selection.
    pub fn paste(&mut self, text: &str) {
        if !text.is_empty() {
            self.replace_selection(vec![TokenSegment::Text(text.into())]);
        }
    }

    /// Parses nonempty clipboard text with an application-provided token codec.
    pub fn paste_with(&mut self, text: &str, parse: impl FnOnce(&str) -> Vec<TokenSegment>) {
        if !text.is_empty() {
            let content = parse(text);
            if content.iter().any(|segment| match segment {
                TokenSegment::Text(text) => !text.is_empty(),
                TokenSegment::Token(_) => true,
            }) {
                self.replace_selection(content);
            }
        }
    }

    /// Pastes delimiter-separated text. Each terminated field is offered to the
    /// token factory after trimming. Rejected fields and the trailing draft stay text.
    pub fn paste_delimited(
        &mut self,
        text: &str,
        delimiters: &[char],
        mut make_token: impl FnMut(&str) -> Option<Token>,
    ) {
        self.paste_with(text, |text| {
            let mut start = 0;
            let mut content = Vec::new();
            for (index, delimiter) in text
                .char_indices()
                .filter(|(_, ch)| delimiters.contains(ch))
            {
                let field = &text[start..index];
                let end = index + delimiter.len_utf8();
                let trimmed = field.trim();
                let token = if trimmed.is_empty() {
                    None
                } else {
                    make_token(trimmed)
                };
                content.push(match token {
                    Some(token) => TokenSegment::Token(token),
                    None => TokenSegment::Text(text[start..end].into()),
                });
                start = end;
            }
            content.push(TokenSegment::Text(text[start..].into()));
            content
        });
    }

    /// Commits the text before the caret since the nearest token or delimiter.
    /// Inserts the delimiter literally when the field is empty or rejected.
    pub fn type_delimiter(
        &mut self,
        delimiter: char,
        delimiters: &[char],
        make_token: impl FnOnce(&str) -> Option<Token>,
    ) -> bool {
        let end = self.selection.start;
        let start = self.units[..end]
            .iter()
            .rposition(|unit| match unit {
                Unit::Token(_) => true,
                Unit::Text(ch) => *ch == delimiter || delimiters.contains(ch),
            })
            .map_or(0, |index| index + 1);
        let text: String = self.units[start..end]
            .iter()
            .filter_map(|unit| match unit {
                Unit::Text(ch) => Some(*ch),
                Unit::Token(_) => None,
            })
            .collect();
        let trimmed = text.trim();
        if !trimmed.is_empty()
            && let Some(token) = make_token(trimmed)
        {
            self.selection.start = start;
            self.replace_selection(vec![TokenSegment::Token(token)]);
            return true;
        }
        self.paste(&delimiter.to_string());
        false
    }

    /// Removes the first token with this ID and collapses the selection at its old position.
    pub fn remove_token(&mut self, id: &str) -> Option<Token> {
        let at = self
            .units
            .iter()
            .position(|unit| matches!(unit, Unit::Token(token) if token.id == id))?;
        let Unit::Token(token) = self.units.remove(at) else {
            unreachable!()
        };
        self.selection = at..at;
        Some(token)
    }

    /// Deletes the selection or adjacent unit. A collapsed caret next to a
    /// token uses the configured deletion policy.
    pub fn delete(&mut self, backward: bool, policy: TokenDeletion, trigger: &str) -> DeleteResult {
        let range = deletion_range(self.selection.clone(), self.units.len(), backward);
        if range.is_empty() {
            return DeleteResult::Unchanged;
        }
        if self.selection.is_empty()
            && let Unit::Token(token) = &self.units[range.start]
        {
            match policy {
                TokenDeletion::Whole => {}
                TokenDeletion::Select => {
                    self.selection = range;
                    return DeleteResult::Selected;
                }
                TokenDeletion::Revert => {
                    let text = format!("{trigger}{}", token.label);
                    self.selection = range;
                    self.paste(&text);
                    return DeleteResult::Edited;
                }
            }
        }
        self.selection = range;
        self.replace_selection(Vec::new());
        DeleteResult::Edited
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "inputs")))]
mod tests {
    use super::*;

    fn token(value: &str) -> Token {
        Token {
            id: value.into(),
            r#type: "tag".into(),
            value: value.into(),
            label: value.into(),
            ..Token::default()
        }
    }

    #[test]
    fn otp_patterns_check_each_character() {
        assert!(OtpPattern::Digits.accepts("123"));
        assert!(!OtpPattern::Digits.accepts("12a"));
        assert!(OtpPattern::Letters.accepts("abC"));
        assert!(OtpPattern::Alphanumeric.accepts("a1B2"));
        assert!(!OtpPattern::Alphanumeric.accepts("a-1"));

        let hex = OtpPattern::Custom(Rc::new(|ch| ch.is_ascii_hexdigit()));
        assert!(hex.accepts("BEEF"));
        assert!(hex.accepts("BEEF"));
        assert!(!hex.accepts("BEEG"));
    }

    #[test]
    fn otp_arrows_and_endpoints_select_slots_and_preserve_explicit_ranges() {
        let mut otp = OtpInput::new(6, OtpPattern::Digits);
        otp.set_value("1234");
        otp.focus();
        assert_eq!(otp.selection(), 4..4);
        for (key, selection, expected) in [
            (SlotKey::Left, 2..3, 1..2),
            (SlotKey::Left, 4..4, 3..4),
            (SlotKey::Left, 0..1, 0..1),
            (SlotKey::Right, 1..2, 2..3),
            (SlotKey::Right, 3..4, 4..4),
            (SlotKey::Home, 4..4, 0..1),
            (SlotKey::End, 0..1, 4..4),
        ] {
            otp.select(selection);
            otp.navigate(key, false);
            assert_eq!(otp.selection(), expected);
        }
        otp.select(0..0);
        assert_eq!(otp.selection(), 0..1);
        otp.select(2..2);
        assert_eq!(otp.selection(), 2..3);
        otp.set_value("123456");
        otp.select(0..6);
        assert_eq!(otp.selection(), 0..6);
        otp.navigate(SlotKey::End, false);
        assert_eq!(otp.selection(), 5..6);
        otp.set_value("");
        otp.navigate(SlotKey::Home, false);
        assert_eq!(otp.selection(), 0..0);
    }

    #[test]
    fn otp_paste_accepts_separated_and_localized_codes() {
        let mut otp = OtpInput::new(6, OtpPattern::Digits);
        otp.focus();
        assert!(otp.paste("１２３–٤۵६"));
        assert_eq!(otp.value(), "123456");
        assert_eq!(otp.selection(), 5..6);
        assert!(!otp.paste("Your code is 654321"));
        otp.press_slot(2);
        assert!(otp.paste("987654321"));
        assert_eq!(otp.value(), "987654");
    }

    #[test]
    fn otp_selection_follows_typing_focus_arrows_and_rtl() {
        let mut otp = OtpInput::new(4, OtpPattern::Letters);
        assert!(otp.set_value("ab"));
        otp.focus();
        assert!(otp.slots().nth(2).unwrap().caret);
        otp.navigate(SlotKey::Left, false);
        assert_eq!(otp.selection(), 1..2);
        otp.navigate(SlotKey::Right, true);
        assert_eq!(otp.selection(), 0..1);
        assert!(otp.insert("c"));
        assert_eq!(otp.value(), "cb");
        assert!(otp.delete(false));
        assert_eq!(otp.value(), "c");
        otp.blur();
        assert!(otp.slots().all(|slot| !slot.active));
    }

    #[test]
    fn token_paste_and_range_edits_are_atomic() {
        let mut editor = TokenInput::new(vec![
            TokenSegment::Text("é".into()),
            TokenSegment::Token(token("one")),
            TokenSegment::Text("b".into()),
        ]);
        editor.select(1..2);
        editor.paste("");
        assert_eq!(editor.selection(), 1..2);
        editor.paste_with("two", |text| vec![TokenSegment::Token(token(text))]);
        assert_eq!(editor.selection(), 2..2);
        assert_eq!(editor.remove_token("two"), Some(token("two")));
        assert_eq!(editor.value(), vec![TokenSegment::Text("éb".into())]);
        assert_eq!(editor.selection(), 1..1);
    }

    #[test]
    fn token_keyboard_deletion_can_select_or_revert() {
        let mut editor = TokenInput::new(vec![TokenSegment::Token(token("one"))]);
        assert_eq!(
            editor.delete(true, TokenDeletion::Select, "@"),
            DeleteResult::Selected
        );
        assert_eq!(editor.selection(), 0..1);
        assert_eq!(
            editor.delete(true, TokenDeletion::Select, "@"),
            DeleteResult::Edited
        );
        assert!(editor.value().is_empty());
        editor.replace_selection(vec![TokenSegment::Token(token("two"))]);
        assert_eq!(
            editor.delete(true, TokenDeletion::Revert, "@"),
            DeleteResult::Edited
        );
        assert_eq!(editor.value(), vec![TokenSegment::Text("@two".into())]);
    }

    #[test]
    fn delimiter_editing_preserves_uncommitted_and_rejected_text() {
        let mut editor = TokenInput::default();
        editor.paste_delimited(" one ;bad, two", &[',', ';'], |text| {
            (text != "bad").then(|| token(text))
        });
        assert_eq!(
            editor.value(),
            vec![
                TokenSegment::Token(token("one")),
                TokenSegment::Text("bad, two".into())
            ]
        );
        assert!(editor.type_delimiter(',', &[',', ';'], |text| Some(token(text))));
        assert_eq!(
            editor.value(),
            vec![
                TokenSegment::Token(token("one")),
                TokenSegment::Text("bad,".into()),
                TokenSegment::Token(token("two"))
            ]
        );
    }
}
