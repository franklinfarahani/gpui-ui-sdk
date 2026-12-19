//! Upstream: `platform` in `@ui-sdk/core`, `packages/core/src/foundation/platform/index.ts`.
//!
//! Upstream `formatShortcut("mod+k", true)` is:
//!
//! ```
//! # use gpui_ui_sdk::platform::*;
//! let label = format_shortcut("mod+k", ShortcutPlatform::Apple);
//! ```
//!
//! Forced adaptations:
//!
//! - `position(anchor, el, options, onAnchorHidden)` returns a cleanup →
//!   [`position`] returns the element that draws `el` above everything, built
//!   from its [`PopupGeometry`]; leaving it out of the tree is the cleanup.
//!   GPUI rebuilds elements every frame, so options are values, not getters.
//! - `data-side`, `data-align` and the CSS variables `position` writes →
//!   [`PopupGeometry`] and [`ArrowPlacement`]: no CSS.
//! - An element `Anchor` → a part's handle, [`Anchor::Element`]. A CSS selector
//!   as `PositionProps::anchor` has no counterpart: GPUI has no selectors.
//! - The element's computed `direction` → [`PositionOptions::rtl`]: GPUI has
//!   no inherited direction.
//!
//! Native keyboard, locale, input and appearance services.

mod position;
mod preferences;
mod shortcuts;

pub use position::*;
pub use preferences::*;
pub use shortcuts::*;

use gpui::{
    App, AppContext, Bounds, ClickEvent, Context, Entity, Pixels, Point, Size,
    StatefulInteractiveElement, Subscription, Window, bounds, point, px, size,
};

macro_rules! choices {
    ($doc:literal, $name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name {
            $(#[doc = $label] $variant,)+
        }
    };
}

choices!("Label requested for the Return key.", EnterKeyHint {
    Enter => "Enter.", Done => "Done.", Go => "Go.", Next => "Next.",
    Previous => "Previous.", Search => "Search.", Send => "Send."
});
choices!("Semantic purpose of a text field.", InputHintKind {
    Search => "Search query.", Email => "Email address.", Tel => "Telephone number.",
    Url => "Web address.", OneTimeCode => "One-time code.", Numeric => "Integer.",
    Decimal => "Decimal number.", Name => "Personal name.", Username => "Account name.",
    CurrentPassword => "Existing password.", NewPassword => "New password.",
    PostalCode => "Postal code.", Message => "Message body."
});
choices!("Requested on-screen keyboard layout.", InputMode {
    Search => "Search.", Email => "Email.", Tel => "Telephone.", Url => "URL.",
    Numeric => "Digits.", Decimal => "Digits with decimal separator."
});
choices!("Requested automatic capitalization.", AutoCapitalize {
    None => "Disable capitalization.", Sentences => "Sentence starts.",
    Words => "Word starts.", Characters => "Every character."
});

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
    pub input_mode: Option<InputMode>,
    /// Return key label.
    pub enter_key_hint: Option<EnterKeyHint>,
    /// Autofill purpose, or `off`.
    pub auto_complete: Option<&'static str>,
    /// Capitalization mode.
    pub auto_capitalize: Option<AutoCapitalize>,
    /// Whether to correct spelling automatically.
    pub auto_correct: Option<bool>,
    /// Whether to mark misspellings.
    pub spell_check: Option<bool>,
}

/// Provides the keyboard and text service hints for a field's purpose.
#[must_use]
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

choices!("Precision of a pointing device.", PointerPrecision {
    Fine => "Mouse, pen, or similarly precise pointer.", Coarse => "Finger or similarly imprecise pointer.",
    None => "No pointer.", Unknown => "Capability unavailable."
});
choices!("Hover capability of a pointing device.", PointerHover {
    Hover => "Can hover.", None => "Cannot hover.", Unknown => "Capability unavailable."
});

/// Primary and aggregate pointer capabilities.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PointerKind {
    /// Primary pointer precision.
    pub pointer: PointerPrecision,
    /// Primary pointer hover.
    pub hover: PointerHover,
    /// Best available pointer precision.
    pub any_pointer: PointerPrecision,
    /// Whether any available pointer supports hover.
    pub any_hover: PointerHover,
}

impl Default for PointerKind {
    fn default() -> Self {
        Self {
            pointer: PointerPrecision::Unknown,
            hover: PointerHover::Unknown,
            any_pointer: PointerPrecision::Unknown,
            any_hover: PointerHover::Unknown,
        }
    }
}

impl PointerKind {
    /// Records that the window received a GPUI mouse event.
    pub fn observe_mouse(&mut self) {
        self.any_pointer = PointerPrecision::Fine;
        self.any_hover = PointerHover::Hover;
        if matches!(
            self.pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.pointer = PointerPrecision::Fine;
        }
        if self.hover == PointerHover::Unknown {
            self.hover = PointerHover::Hover;
        }
    }

    /// Records a GPUI touch tap while preserving a known fine pointer.
    pub fn observe_touch(&mut self) {
        if matches!(
            self.any_pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.any_pointer = PointerPrecision::Coarse;
        }
        if self.any_hover == PointerHover::Unknown {
            self.any_hover = PointerHover::None;
        }
        if matches!(
            self.pointer,
            PointerPrecision::None | PointerPrecision::Unknown
        ) {
            self.pointer = PointerPrecision::Coarse;
            self.hover = PointerHover::None;
        }
    }

    /// Holds observable capabilities for a page or window.
    pub fn create(initial: Self, cx: &mut App) -> Entity<Self> {
        cx.new(|_| initial)
    }

    /// Observes native mouse movement and pointer clicks over a GPUI surface.
    pub fn bind<E: StatefulInteractiveElement>(surface: E, kind: Entity<Self>) -> E {
        let mouse = kind.clone();
        surface
            .on_mouse_move(move |_, _, cx| {
                mouse.update(cx, |state, cx| {
                    let before = *state;
                    state.observe_mouse();
                    if before != *state {
                        cx.notify();
                    }
                });
            })
            .on_click(move |event, _, cx| {
                kind.update(cx, |state, cx| {
                    let before = *state;
                    match event {
                        ClickEvent::Touch(_) => state.observe_touch(),
                        ClickEvent::Mouse(_) => state.observe_mouse(),
                        ClickEvent::Keyboard(_) => {}
                    }
                    if before != *state {
                        cx.notify();
                    }
                });
            })
    }
}

/// Canonicalizes casing and separators in a language tag or POSIX locale.
#[must_use]
pub fn to_locale(tag: &str) -> Option<String> {
    let tag = tag.split(['.', '@']).next()?.replace('_', "-");
    let mut parts = tag.split('-');
    let language = parts.next()?;
    if !matches!(language.len(), 2..=3 | 5..=8)
        || !language.bytes().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let language = language.to_ascii_lowercase();
    let mut result = match language.as_str() {
        "iw" => "he",
        "in" => "id",
        "ji" => "yi",
        "mo" => "ro",
        _ => &language,
    }
    .to_owned();
    let mut parts = parts.peekable();
    let alpha = |s: &str| s.bytes().all(|c| c.is_ascii_alphabetic());
    if let Some(script) = parts.next_if(|s| s.len() == 4 && alpha(s)) {
        let mut script = script.to_ascii_lowercase();
        script[..1].make_ascii_uppercase();
        result.push('-');
        result.push_str(&script);
    }
    if let Some(region) = parts.next_if(|s| {
        (s.len() == 2 && alpha(s)) || (s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit()))
    }) {
        result.push('-');
        result.push_str(&region.to_ascii_uppercase());
    }
    let mut variants = std::collections::HashSet::new();
    let mut extensions = std::collections::HashSet::new();
    let mut extension = false;
    let mut payload = false;
    let mut private = false;
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let part = part.to_ascii_lowercase();
        if private {
            payload = true;
        } else if part.len() == 1 {
            if (extension && !payload) || !extensions.insert(part.clone()) {
                return None;
            }
            extension = true;
            private = part == "x";
            payload = false;
        } else if extension {
            payload = true;
        } else if !(part.len() >= 5 || (part.len() == 4 && part.as_bytes()[0].is_ascii_digit()))
            || !variants.insert(part.clone())
        {
            return None;
        }
        result.push('-');
        result.push_str(&part);
    }
    (!extension || payload).then_some(result)
}

/// Reads locale environment variables in native precedence order.
#[must_use]
pub fn user_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .and_then(|value| to_locale(&value))
}

/// Resolves an inherited page or window locale against the user's locale.
pub fn page_locale(inherited: Option<&str>) -> Option<String> {
    resolve_page_locale(inherited, user_locale)
}

fn resolve_page_locale(
    inherited: Option<&str>,
    user: impl FnOnce() -> Option<String>,
) -> Option<String> {
    inherited.and_then(to_locale).or_else(user)
}

/// Resolves a component's locale, falling back to US English.
#[must_use]
pub fn locale_of<'a>(locale: Option<&'a str>, page_locale: Option<&'a str>) -> &'a str {
    locale.or(page_locale).unwrap_or("en-US")
}

/// Available window geometry after applying any platform-reported bottom keyboard occlusion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportState {
    /// Usable bounds in window coordinates.
    pub visible: Bounds<Pixels>,
    /// Portion of the window covered at its bottom edge.
    #[doc(alias = "keyboardInset")]
    pub keyboard_inset: Pixels,
}

impl ViewportState {
    /// Measures the GPUI viewport with a platform-provided keyboard inset in window pixels.
    #[must_use]
    pub fn for_window(window: &Window, keyboard_inset: Pixels) -> Self {
        Self::new(window.viewport_size(), keyboard_inset)
    }

    /// Clamps a bottom keyboard inset to the window dimensions.
    #[must_use]
    pub fn new(viewport: Size<Pixels>, keyboard_inset: Pixels) -> Self {
        let keyboard_inset = keyboard_inset.max(px(0.)).min(viewport.height);
        Self {
            visible: bounds(
                point(px(0.), px(0.)),
                size(viewport.width, viewport.height - keyboard_inset),
            ),
            keyboard_inset,
        }
    }

    /// Gives the translation necessary to keep a focused rectangle above the keyboard.
    #[must_use]
    pub fn avoid_keyboard(self, focused: Bounds<Pixels>) -> Point<Pixels> {
        let bottom = self.visible.bottom();
        let window_bottom = bottom + self.keyboard_inset;
        if self.keyboard_inset <= px(0.) || focused.origin.y >= window_bottom {
            return point(px(0.), px(0.));
        }
        let overlap = (focused.bottom().min(window_bottom) - bottom).max(px(0.));
        point(px(0.), -overlap)
    }
}

/// Observable viewport geometry for a native window.
#[derive(Debug)]
pub struct KeyboardViewport {
    state: ViewportState,
    keyboard_inset: Pixels,
    _bounds: Subscription,
}

impl KeyboardViewport {
    /// Observes GPUI viewport size changes and starts with an unobstructed window.
    pub fn bind(window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            state: ViewportState::for_window(window, px(0.)),
            keyboard_inset: px(0.),
            _bounds: cx.observe_window_bounds(window, |viewport: &mut Self, window, cx| {
                viewport.measure(window, cx)
            }),
        })
    }

    /// Returns the current usable viewport.
    #[must_use]
    pub fn get(&self) -> ViewportState {
        self.state
    }

    /// Updates the keyboard occlusion from the platform adapter, in window pixels.
    pub fn set_keyboard_inset(&mut self, inset: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.keyboard_inset = inset;
        self.measure(window, cx);
    }

    fn measure(&mut self, window: &Window, cx: &mut Context<Self>) {
        let next = ViewportState::for_window(window, self.keyboard_inset);
        if self.state != next {
            self.state = next;
            cx.notify();
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests {
    use super::*;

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

    #[test]
    fn locale_canonicalization_and_page_precedence() {
        for (input, expected) in [
            ("en-US", "en-US"),
            ("de", "de"),
            ("EN-us", "en-US"),
            ("en_US", "en-US"),
            ("en-US@posix", "en-US"),
            ("de_DE.UTF-8@euro", "de-DE"),
        ] {
            assert_eq!(to_locale(input).as_deref(), Some(expected));
        }
        assert_eq!(to_locale("not a locale!"), None);
        assert_eq!(to_locale(""), None);
        let user = || to_locale("fr_FR");
        assert_eq!(
            resolve_page_locale(Some("??"), user).as_deref(),
            Some("fr-FR")
        );
        assert_eq!(
            resolve_page_locale(Some("en_US"), user).as_deref(),
            Some("en-US")
        );
        assert_eq!(locale_of(Some("de"), Some("fr-FR")), "de");
        assert_eq!(locale_of(None, Some("fr-FR")), "fr-FR");
        assert_eq!(locale_of(None, None), "en-US");
    }

    #[test]
    fn keyboard_lifts_only_the_portion_covered_inside_the_window() {
        let viewport = size(px(400.), px(800.));
        let rect = |top, height| bounds(point(px(0.), px(top)), size(px(400.), px(height)));
        let covered = ViewportState::new(viewport, px(300.));
        assert_eq!(covered.avoid_keyboard(rect(740., 60.)).y, px(-300.));
        assert_eq!(covered.avoid_keyboard(rect(540., 60.)).y, px(-100.));
        assert_eq!(covered.avoid_keyboard(rect(780., 60.)).y, px(-300.));
        assert_eq!(covered.avoid_keyboard(rect(900., 60.)).y, px(0.));
        let uncovered = ViewportState::new(viewport, px(0.));
        assert_eq!(uncovered.avoid_keyboard(rect(740., 60.)).y, px(0.));
    }

    #[test]
    fn keyboard_overlap_moves_only_as_far_as_window_allows() {
        let viewport = size(px(800.), px(600.));
        let field = bounds(point(px(30.), px(450.)), size(px(100.), px(30.)));
        assert_eq!(
            ViewportState::new(viewport, px(200.))
                .avoid_keyboard(field)
                .y,
            px(-80.)
        );
        assert_eq!(
            ViewportState::new(viewport, px(0.)).avoid_keyboard(field).y,
            px(0.)
        );
    }
}
