/// Label requested for the Return key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnterKeyHint {
    /// Enter.
    #[doc(alias = "enter")]
    Enter,
    /// Done.
    #[doc(alias = "done")]
    Done,
    /// Go.
    #[doc(alias = "go")]
    Go,
    /// Next.
    #[doc(alias = "next")]
    Next,
    /// Previous.
    #[doc(alias = "previous")]
    Previous,
    /// Search.
    #[doc(alias = "search")]
    Search,
    /// Send.
    #[doc(alias = "send")]
    Send,
}
/// Semantic purpose of a text field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputHintKind {
    /// Search query.
    #[doc(alias = "search")]
    Search,
    /// Email address.
    #[doc(alias = "email")]
    Email,
    /// Telephone number.
    #[doc(alias = "tel")]
    Tel,
    /// Web address.
    #[doc(alias = "url")]
    Url,
    /// One-time code.
    #[doc(alias = "one-time-code")]
    OneTimeCode,
    /// Integer.
    #[doc(alias = "numeric")]
    Numeric,
    /// Decimal number.
    #[doc(alias = "decimal")]
    Decimal,
    /// Personal name.
    #[doc(alias = "name")]
    Name,
    /// Account name.
    #[doc(alias = "username")]
    Username,
    /// Existing password.
    #[doc(alias = "current-password")]
    CurrentPassword,
    /// New password.
    #[doc(alias = "new-password")]
    NewPassword,
    /// Postal code.
    #[doc(alias = "postal-code")]
    PostalCode,
    /// Message body.
    #[doc(alias = "message")]
    Message,
}
/// Requested on-screen keyboard layout.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputMode {
    /// Search.
    Search,
    /// Email.
    Email,
    /// Telephone.
    Tel,
    /// URL.
    Url,
    /// Digits.
    Numeric,
    /// Digits with decimal separator.
    Decimal,
}
/// Requested automatic capitalization.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AutoCapitalize {
    /// Disable capitalization.
    None,
    /// Sentence starts.
    Sentences,
    /// Word starts.
    Words,
    /// Every character.
    Characters,
}

/// Options for a field's input hints.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InputHintOptions {
    /// Overrides the default Return key label for this field.
    pub enter: Option<EnterKeyHint>,
}

/// Input purpose metadata for native text controls and platform adapters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InputHints {
    /// Keyboard layout.
    #[doc(alias = "inputMode")]
    pub input_mode: Option<InputMode>,
    /// Return key label.
    #[doc(alias = "enterKeyHint")]
    pub enter_key_hint: Option<EnterKeyHint>,
    /// Autofill purpose, or `off`.
    #[doc(alias = "autoComplete")]
    pub auto_complete: Option<&'static str>,
    /// Capitalization mode.
    #[doc(alias = "autoCapitalize")]
    pub auto_capitalize: Option<AutoCapitalize>,
    /// Whether to correct spelling automatically.
    #[doc(alias = "autoCorrect")]
    pub auto_correct: Option<bool>,
    /// Whether to mark misspellings.
    #[doc(alias = "spellCheck")]
    pub spell_check: Option<bool>,
}

/// Provides the keyboard and text service hints for a field's purpose.
#[must_use]
#[doc(alias = "inputHints")]
pub fn input_hints(kind: InputHintKind, options: InputHintOptions) -> InputHints {
    use InputHintKind::*;
    let (mode, enter, complete, caps, correct, spell) = match kind {
        Search => (
            Some(InputMode::Search),
            Some(EnterKeyHint::Search),
            "off",
            Some(AutoCapitalize::None),
            None,
            Some(false),
        ),
        Tel => (Some(InputMode::Tel), None, "tel", None, None, None),
        Numeric => (Some(InputMode::Numeric), None, "off", None, None, None),
        Decimal => (Some(InputMode::Decimal), None, "off", None, None, None),
        Message => (
            None,
            Some(EnterKeyHint::Send),
            "off",
            Some(AutoCapitalize::Sentences),
            Some(true),
            Some(true),
        ),
        exact => {
            let (mode, complete, caps) = match exact {
                Email => (Some(InputMode::Email), "email", AutoCapitalize::None),
                Url => (Some(InputMode::Url), "url", AutoCapitalize::None),
                OneTimeCode => (
                    Some(InputMode::Numeric),
                    "one-time-code",
                    AutoCapitalize::None,
                ),
                Name => (None, "name", AutoCapitalize::Words),
                Username => (None, "username", AutoCapitalize::None),
                CurrentPassword => (None, "current-password", AutoCapitalize::None),
                NewPassword => (None, "new-password", AutoCapitalize::None),
                PostalCode => (None, "postal-code", AutoCapitalize::Characters),
                Search | Tel | Numeric | Decimal | Message => unreachable!(),
            };
            (mode, None, complete, Some(caps), Some(false), Some(false))
        }
    };
    InputHints {
        input_mode: mode,
        enter_key_hint: options.enter.or(enter),
        auto_complete: Some(complete),
        auto_capitalize: caps,
        auto_correct: correct,
        spell_check: spell,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "forms")))]
mod tests {
    use super::*;
    use crate::text::to_locale;

    #[test]
    fn input_purposes_and_locale() {
        let hints = input_hints(
            InputHintKind::OneTimeCode,
            InputHintOptions {
                enter: Some(EnterKeyHint::Next),
            },
        );
        assert_eq!(hints.input_mode, Some(InputMode::Numeric));
        assert_eq!(hints.enter_key_hint, Some(EnterKeyHint::Next));
        assert_eq!(hints.spell_check, Some(false));
        assert_eq!(to_locale("ZH_hant_tw.UTF-8"), Some("zh-Hant-TW".into()));
        assert_eq!(to_locale("iw_IL"), Some("he-IL".into()));
        assert_eq!(to_locale("en-u"), None);
        assert_eq!(to_locale("en--US"), None);
    }

    #[test]
    fn input_hint_presets_and_return_override() {
        let hints = |kind| input_hints(kind, InputHintOptions::default());
        assert_eq!(
            hints(InputHintKind::Email),
            InputHints {
                input_mode: Some(InputMode::Email),
                auto_complete: Some("email"),
                auto_capitalize: Some(AutoCapitalize::None),
                auto_correct: Some(false),
                spell_check: Some(false),
                ..InputHints::default()
            }
        );
        let pin = hints(InputHintKind::OneTimeCode);
        assert_eq!(pin.input_mode, Some(InputMode::Numeric));
        assert_eq!(pin.auto_complete, Some("one-time-code"));
        let message = hints(InputHintKind::Message);
        assert_eq!(message.enter_key_hint, Some(EnterKeyHint::Send));
        assert_eq!(message.auto_correct, Some(true));
        assert_eq!(
            hints(InputHintKind::Search).enter_key_hint,
            Some(EnterKeyHint::Search)
        );
        assert_eq!(
            input_hints(
                InputHintKind::Email,
                InputHintOptions {
                    enter: Some(EnterKeyHint::Next),
                }
            ),
            InputHints {
                enter_key_hint: Some(EnterKeyHint::Next),
                ..hints(InputHintKind::Email)
            }
        );
        assert_eq!(hints(InputHintKind::Email).enter_key_hint, None);
    }
}
