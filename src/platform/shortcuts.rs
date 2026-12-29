use gpui::{App, Global, Keystroke, OperatingSystem};
use std::{cell::Cell, rc::Rc};

impl ShortcutPlatform {
    pub(crate) fn current(cx: &App) -> Self {
        if is_apple(cx) {
            Self::Apple
        } else {
            Self::Other
        }
    }

    // Window registries can list their commands without borrowing the App.
    pub(crate) fn shared(cx: &mut App) -> Rc<Cell<Self>> {
        if let Some(setting) = cx.try_global::<PlatformSetting>() {
            return setting.current.clone();
        }
        let current = Rc::new(Cell::new(Self::current(cx)));
        cx.set_global(PlatformSetting {
            current: current.clone(),
            overridden: false,
        });
        current
    }
}

struct PlatformSetting {
    current: Rc<Cell<ShortcutPlatform>>,
    overridden: bool,
}

impl Global for PlatformSetting {}

/// Overrides platform detection for shortcuts and their labels, like in tests.
#[doc(alias = "setPlatform")]
pub fn set_platform(cx: &mut App, platform: ShortcutPlatform) {
    ShortcutPlatform::shared(cx).set(platform);
    cx.global_mut::<PlatformSetting>().overridden = true;
}

/// Whether shortcuts follow Apple's conventions: the override from
/// [`set_platform`], or else the operating system GPUI runs on.
#[must_use]
#[doc(alias = "isApple")]
pub fn is_apple(cx: &App) -> bool {
    match cx.try_global::<PlatformSetting>() {
        Some(setting) => setting.current.get() == ShortcutPlatform::Apple,
        None => matches!(
            cx.platform_info().os,
            OperatingSystem::Mac | OperatingSystem::Ios
        ),
    }
}

/// What to assume before the platform is known: Apple only when
/// [`set_platform`] said so.
#[must_use]
#[doc(alias = "initialApple")]
pub fn initial_apple(cx: &App) -> bool {
    cx.try_global::<PlatformSetting>().is_some_and(|setting| {
        setting.overridden && setting.current.get() == ShortcutPlatform::Apple
    })
}

/// Whether popups can draw above everything else without moving elsewhere in
/// the tree. Always true: GPUI draws deferred elements last.
#[must_use]
#[doc(alias = "supportsTopLayer")]
pub fn supports_top_layer() -> bool {
    true
}

/// The platform convention used for shortcut labels and the `mod` key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShortcutPlatform {
    /// Use Command and Apple glyphs.
    Apple,
    /// Use Control and text labels.
    Other,
}

impl Default for ShortcutPlatform {
    fn default() -> Self {
        if cfg!(target_vendor = "apple") {
            Self::Apple
        } else {
            Self::Other
        }
    }
}

fn aria_key(key: &str, platform: ShortcutPlatform) -> String {
    let name = match key.to_ascii_lowercase().as_str() {
        "mod" if platform == ShortcutPlatform::Apple => "Meta",
        "mod" | "ctrl" | "control" => "Control",
        "cmd" | "command" | "meta" => "Meta",
        "opt" | "option" | "alt" => "Alt",
        "shift" => "Shift",
        "esc" | "escape" => "Escape",
        "return" | "enter" => "Enter",
        "del" | "delete" => "Delete",
        "up" | "arrowup" => "ArrowUp",
        "down" | "arrowdown" => "ArrowDown",
        "left" | "arrowleft" => "ArrowLeft",
        "right" | "arrowright" => "ArrowRight",
        "space" => "Space",
        "tab" => "Tab",
        "home" => "Home",
        "end" => "End",
        "backspace" => "Backspace",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ => {
            let mut chars = key.chars();
            return chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
        }
    };
    name.into()
}

/// Returns all alternatives formatted as accessibility shortcut metadata.
#[doc(alias = "ariaKeyshortcuts")]
#[must_use]
pub fn aria_keyshortcuts(keys: &str, platform: ShortcutPlatform) -> String {
    keys.split_whitespace()
        .map(|one| {
            one.split('+')
                .map(|key| aria_key(key, platform))
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn apple_label(key: &str) -> (u8, &str) {
    match key {
        "Control" => (0, "⌃"),
        "Alt" => (1, "⌥"),
        "Shift" => (2, "⇧"),
        "Meta" => (3, "⌘"),
        "Backspace" => (4, "⌫"),
        "Delete" => (4, "⌦"),
        "Enter" => (4, "↩"),
        "Escape" => (4, "⎋"),
        "Tab" => (4, "⇥"),
        "Space" => (4, "␣"),
        "ArrowUp" => (4, "↑"),
        "ArrowDown" => (4, "↓"),
        "ArrowLeft" => (4, "←"),
        "ArrowRight" => (4, "→"),
        "PageUp" => (4, "⇞"),
        "PageDown" => (4, "⇟"),
        "Home" => (4, "↖"),
        "End" => (4, "↘"),
        _ => (4, key),
    }
}

/// Formats the first alternative for display, isolated from surrounding RTL text.
#[doc(alias = "formatShortcut")]
#[must_use]
pub fn format_shortcut(keys: &str, platform: ShortcutPlatform) -> String {
    let Some(first) = keys.split_whitespace().next() else {
        return String::new();
    };
    let mut keys = first
        .split('+')
        .map(|key| aria_key(key, platform))
        .collect::<Vec<_>>();
    let label = match platform {
        ShortcutPlatform::Apple => {
            keys.sort_by_key(|key| apple_label(key).0);
            keys.iter().map(|key| apple_label(key).1).collect()
        }
        ShortcutPlatform::Other => keys
            .iter()
            .map(|key| match key.as_str() {
                "Control" => "Ctrl",
                "Delete" => "Del",
                "Escape" => "Esc",
                "ArrowUp" => "Up",
                "ArrowDown" => "Down",
                "ArrowLeft" => "Left",
                "ArrowRight" => "Right",
                other => other,
            })
            .collect::<Vec<_>>()
            .join("+"),
    };
    format!("\u{2066}{label}\u{2069}")
}

fn canonical_key(key: &str, platform: ShortcutPlatform) -> String {
    if key == " " {
        return "space".into();
    }
    aria_key(key, platform).to_lowercase()
}

fn matches_chord(stroke: &Keystroke, chord: &str, platform: ShortcutPlatform) -> bool {
    if stroke.key.is_empty() {
        return false;
    }
    let mut keys = chord.rsplit('+');
    let Some(key) = keys.next().filter(|key| !key.is_empty()) else {
        return false;
    };
    let key = canonical_key(key, platform);
    let mut control = false;
    let mut meta = false;
    let mut alt = false;
    let mut shift = false;
    for modifier in keys {
        match aria_key(modifier, platform).as_str() {
            "Control" => control = true,
            "Meta" => meta = true,
            "Alt" => alt = true,
            "Shift" => shift = true,
            _ => return false,
        }
    }
    let modifiers = stroke.modifiers;
    if modifiers.control != control || modifiers.platform != meta || modifiers.alt != alt {
        return false;
    }
    let physical = canonical_key(&stroke.key, platform);
    let typed = stroke
        .key_char
        .as_ref()
        .map(|key| canonical_key(key, platform));
    let typed_matches = typed.as_deref().unwrap_or(&physical) == key;
    let symbol = key.chars().count() == 1
        && !key.as_bytes()[0].is_ascii_digit()
        && key.to_uppercase() == key;
    let allow_implicit_shift = symbol && typed_matches && !shift;
    if modifiers.shift != shift && !allow_implicit_shift {
        return false;
    }
    if typed_matches {
        return true;
    }
    if physical != key {
        return false;
    }
    // Match the underlying key for non-Latin text, Option output and shifted punctuation.
    let typed = typed.as_deref().unwrap_or_default();
    let letter_or_digit = key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric();
    if letter_or_digit {
        return !(typed.len() == 1 && typed.as_bytes()[0].is_ascii_alphanumeric());
    }
    let shifted = match key.as_str() {
        "," => "<",
        "." => ">",
        "/" => "?",
        ";" => ":",
        "'" => "\"",
        "[" => "{",
        "]" => "}",
        "-" => "_",
        "=" => "+",
        "`" => "~",
        "\\" => "|",
        _ => return false,
    };
    (shift || alt)
        && (typed == shifted || !(typed.len() == 1 && typed.as_bytes()[0].is_ascii_graphic()))
}

/// Matches a native keystroke against whitespace-separated shortcut alternatives.
#[doc(alias = "matchesShortcut")]
#[must_use]
pub fn matches_shortcut(stroke: &Keystroke, keys: &str, platform: ShortcutPlatform) -> bool {
    keys.split_whitespace()
        .any(|chord| matches_chord(stroke, chord, platform))
}
