use gpui::{App, Entity, Global, KeyDownEvent, Keystroke, OperatingSystem, Window};
use std::{collections::HashSet, rc::Rc};

struct PlatformOverride(ShortcutPlatform);

impl Global for PlatformOverride {}

/// Overrides platform detection for shortcuts and their labels, like in tests.
#[doc(alias = "setPlatform")]
pub fn set_platform(cx: &mut App, platform: ShortcutPlatform) {
    cx.set_global(PlatformOverride(platform));
}

/// Whether shortcuts follow Apple's conventions: the override from
/// [`set_platform`], or else the operating system GPUI runs on.
#[must_use]
#[doc(alias = "isApple")]
pub fn is_apple(cx: &App) -> bool {
    match cx.try_global::<PlatformOverride>() {
        Some(PlatformOverride(platform)) => *platform == ShortcutPlatform::Apple,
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
    cx.try_global::<PlatformOverride>()
        .is_some_and(|PlatformOverride(platform)| *platform == ShortcutPlatform::Apple)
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

/// Shortcut text that can change after registration.
pub enum ShortcutKeys {
    /// A fixed shortcut string.
    Fixed(String),
    /// Resolves the current shortcuts. None disables the binding.
    Dynamic(Rc<dyn Fn() -> Option<String>>),
}

impl std::fmt::Debug for ShortcutKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fixed(keys) => f.debug_tuple("Fixed").field(keys).finish(),
            Self::Dynamic(_) => f.write_str("Dynamic(..)"),
        }
    }
}

impl From<&str> for ShortcutKeys {
    fn from(keys: &str) -> Self {
        Self::Fixed(keys.to_owned())
    }
}

impl From<String> for ShortcutKeys {
    fn from(keys: String) -> Self {
        Self::Fixed(keys)
    }
}

impl ShortcutKeys {
    fn current(&self) -> Option<String> {
        match self {
            Self::Fixed(keys) => Some(keys.clone()),
            Self::Dynamic(keys) => keys(),
        }
        .filter(|keys| !keys.trim().is_empty())
    }
}

/// Text-input policy for a shortcut.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AllowInInput {
    /// Run only with Command, Control or Alt while a field has focus.
    #[default]
    Modifier,
    /// Run even in a focused text field.
    Always,
    /// Leave all text field keystrokes to the field.
    Never,
}

/// Where a shortcut belongs relative to the window's popup stack.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ShortcutLayer {
    /// Paused while a blocking layer is open.
    #[default]
    Page,
    /// An order in the active stack. None represents a closed popup.
    Popup(Option<u32>),
    /// A layer such as notifications that remains interactive over modals.
    Persistent,
}

/// Current window state used for shortcut dispatch.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShortcutContext {
    /// Whether a text field owns focus.
    pub typing: bool,
    /// Whether the text field is composing an IME sequence.
    pub composing: bool,
    /// Order of the topmost modal layer.
    pub blocking_layer: Option<u32>,
    /// Order of the topmost layer that will handle Escape.
    pub escape_layer: Option<u32>,
}

/// Options controlling a registration's eligibility.
#[derive(Default)]
pub struct ShortcutOptions {
    /// Only runs in an active named scope.
    pub scope: Option<String>,
    /// Resolves the native view's current popup layer.
    pub layer: Option<Rc<dyn Fn() -> ShortcutLayer>>,
    /// Policy while a text field has focus.
    pub allow_in_input: AllowInInput,
    /// Whether auto-repeat triggers the binding.
    pub repeat: bool,
    /// Predicate evaluated before dispatch and when listing commands.
    pub when: Option<Rc<dyn Fn() -> bool>>,
    /// Human-readable help text.
    pub description: Option<String>,
}

impl std::fmt::Debug for ShortcutOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShortcutOptions")
            .field("scope", &self.scope)
            .field("allow_in_input", &self.allow_in_input)
            .field("repeat", &self.repeat)
            .field("description", &self.description)
            .finish_non_exhaustive()
    }
}

/// A command as shown in shortcut help.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShortcutInfo {
    /// Configured alternatives.
    pub keys: String,
    /// Display label for the first alternative.
    pub hint: String,
    /// Accessibility names for the alternatives.
    pub aria_keyshortcuts: String,
    /// Human-readable help text.
    pub description: Option<String>,
    /// Name of the activation scope.
    pub scope: Option<String>,
}

/// Identifies a registration within its shortcut registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShortcutId(u64);

type Handler = dyn Fn(&KeyDownEvent, &mut Window, &mut App);

struct Entry {
    id: ShortcutId,
    keys: ShortcutKeys,
    options: ShortcutOptions,
    handler: Rc<Handler>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("keys", &self.keys)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// A window or page's keyboard shortcut registry.
#[derive(Debug, Default)]
pub struct Shortcuts {
    platform: ShortcutPlatform,
    entries: Vec<Entry>,
    scopes: HashSet<String>,
    next: u64,
}

impl Shortcuts {
    /// Creates a registry using explicit platform conventions.
    #[must_use]
    pub fn new(platform: ShortcutPlatform) -> Self {
        Self {
            platform,
            ..Self::default()
        }
    }

    /// Registers a command and returns its removal ID.
    pub fn register(
        &mut self,
        keys: impl Into<ShortcutKeys>,
        handler: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
        options: ShortcutOptions,
    ) -> ShortcutId {
        let keys = keys.into();
        if cfg!(debug_assertions)
            && self.has_duplicate(&keys, &options)
            && let ShortcutKeys::Fixed(keys) = &keys
        {
            eprintln!(
                "The shortcut \"{keys}\" is registered twice in the same scope. The newest one wins."
            );
        }
        let id = ShortcutId(self.next);
        self.next += 1;
        self.entries.push(Entry {
            id,
            keys,
            options,
            handler: Rc::new(handler),
        });
        id
    }

    fn has_duplicate(&self, keys: &ShortcutKeys, options: &ShortcutOptions) -> bool {
        let ShortcutKeys::Fixed(keys) = keys else {
            return false;
        };
        if options.when.is_some() {
            return false;
        }

        let normalize = |chord: &str| {
            let mut keys: Vec<_> = chord
                .split('+')
                .map(|key| canonical_key(key, self.platform))
                .collect();
            // The final key remains distinct from the modifier keys.
            let modifiers = keys.len().saturating_sub(1);
            keys[..modifiers].sort_unstable();
            keys
        };
        let chords: HashSet<_> = keys.split_whitespace().map(normalize).collect();
        self.entries.iter().any(|entry| {
            let same_layer = match (&entry.options.layer, &options.layer) {
                (None, None) => true,
                (Some(left), Some(right)) => Rc::ptr_eq(left, right),
                _ => false,
            };
            same_layer
                && entry.options.scope == options.scope
                && entry.options.when.is_none()
                && matches!(&entry.keys, ShortcutKeys::Fixed(existing)
                    if existing.split_whitespace().any(|chord| chords.contains(&normalize(chord))))
        })
    }

    /// Updates a part's assigned shortcut. Clearing it keeps the handler available for later keys.
    ///
    /// A changed assignment takes precedence over older registrations in the same layer.
    pub fn set_part_shortcut(&mut self, id: ShortcutId, keys: Option<&str>) {
        let Some(index) = self.entries.iter().position(|entry| entry.id == id) else {
            return;
        };
        let keys = keys.unwrap_or_default();
        if matches!(&self.entries[index].keys, ShortcutKeys::Fixed(current) if current == keys) {
            return;
        }
        let mut entry = self.entries.remove(index);
        entry.keys = ShortcutKeys::Fixed(keys.to_owned());
        self.entries.push(entry);
    }

    /// Removes a registered command if it is still present.
    pub fn unregister(&mut self, id: ShortcutId) {
        self.entries.retain(|entry| entry.id != id);
    }

    /// Activates or deactivates a named scope.
    pub fn set_scope(&mut self, name: impl Into<String>, active: bool) {
        let name = name.into();
        if active {
            self.scopes.insert(name);
        } else {
            self.scopes.remove(&name);
        }
    }

    /// Returns whether a named scope is active.
    #[must_use]
    pub fn is_scope_active(&self, name: &str) -> bool {
        self.scopes.contains(name)
    }

    /// Clears commands and active scopes.
    pub fn destroy(&mut self) {
        self.entries.clear();
        self.scopes.clear();
    }

    fn order(&self, entry: &Entry, blocking: Option<u32>) -> Option<u64> {
        let options = &entry.options;
        if options
            .scope
            .as_ref()
            .is_some_and(|scope| !self.scopes.contains(scope))
            || options.when.as_ref().is_some_and(|when| !when())
        {
            return None;
        }
        match options
            .layer
            .as_ref()
            .map_or(ShortcutLayer::Page, |layer| layer())
        {
            ShortcutLayer::Page if blocking.is_none() => Some(0),
            ShortcutLayer::Popup(Some(order))
                if blocking.is_none_or(|blocking| order >= blocking) =>
            {
                Some(u64::from(order) + 1)
            }
            ShortcutLayer::Persistent => Some(u64::MAX),
            _ => None,
        }
    }

    /// Lists enabled shortcuts in registration order.
    #[must_use]
    pub fn list(&self, context: ShortcutContext) -> Vec<ShortcutInfo> {
        self.entries
            .iter()
            .filter_map(|entry| {
                self.order(entry, context.blocking_layer)?;
                let keys = entry.keys.current()?;
                Some(ShortcutInfo {
                    hint: format_shortcut(&keys, self.platform),
                    aria_keyshortcuts: aria_keyshortcuts(&keys, self.platform),
                    description: entry.options.description.clone(),
                    scope: entry.options.scope.clone(),
                    keys,
                })
            })
            .collect()
    }

    fn handler(&self, event: &KeyDownEvent, context: ShortcutContext) -> Option<Rc<Handler>> {
        if context.composing || event.prefer_character_input {
            return None;
        }
        let modifiers = event.keystroke.modifiers;
        let modified = modifiers.platform || modifiers.control || modifiers.alt;
        let (order, entry) = self
            .entries
            .iter()
            .filter_map(|entry| {
                if !matches_shortcut(&event.keystroke, &entry.keys.current()?, self.platform) {
                    return None;
                }
                if context.typing
                    && !match entry.options.allow_in_input {
                        AllowInInput::Always => true,
                        AllowInInput::Never => false,
                        AllowInInput::Modifier => modified,
                    }
                {
                    return None;
                }
                Some((self.order(entry, context.blocking_layer)?, entry))
            })
            .max_by_key(|(order, _)| *order)?;
        if (event.is_held && !entry.options.repeat)
            || (event.keystroke.key.eq_ignore_ascii_case("escape")
                && context
                    .escape_layer
                    .is_some_and(|layer| u64::from(layer) + 1 > order))
        {
            return None;
        }
        Some(entry.handler.clone())
    }

    /// Dispatches a key if it wins scope, focus, layer and repeat arbitration.
    pub fn dispatch(
        registry: &Entity<Self>,
        event: &KeyDownEvent,
        context: ShortcutContext,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(handler) = registry.read(cx).handler(event, context) else {
            return false;
        };
        window.prevent_default();
        cx.stop_propagation();
        handler(event, window, cx);
        true
    }
}

/// Page-facing native keyboard shortcuts.
pub mod page {
    /// Shortcut setup and help for a page root.
    pub mod shortcuts {
        pub use super::super::{ShortcutContext, ShortcutInfo, ShortcutOptions, Shortcuts};

        use gpui::{App, AppContext, Div, Entity, InteractiveElement, Window};

        /// Creates the shared registry used by a page and its popup views.
        pub fn create_shortcuts(cx: &mut App) -> Entity<Shortcuts> {
            cx.new(|_| Shortcuts::default())
        }

        /// Binds a page root to its shortcuts after descendant keys have had a chance to run.
        pub fn bind_shortcuts(
            root: Div,
            registry: Entity<Shortcuts>,
            context: impl Fn(&Window, &App) -> ShortcutContext + 'static,
        ) -> Div {
            root.on_key_down(move |event, window, cx| {
                if !window.default_prevented() {
                    Shortcuts::dispatch(&registry, event, context(window, cx), window, cx);
                }
            })
        }
    }
}

/// Display metadata for the shortcut assigned to a component part.
#[must_use]
pub fn shortcut_of(keys: Option<&str>, platform: ShortcutPlatform) -> Option<ShortcutInfo> {
    let keys = keys.filter(|keys| !keys.trim().is_empty())?;
    Some(ShortcutInfo {
        hint: format_shortcut(keys, platform),
        aria_keyshortcuts: aria_keyshortcuts(keys, platform),
        keys: keys.to_owned(),
        description: None,
        scope: None,
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests {
    use super::*;

    use gpui::{
        Context, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
        TestAppContext, VisualContext, div,
    };
    use std::cell::Cell;

    struct Page {
        focus: FocusHandle,
        shortcuts: Entity<Shortcuts>,
        blocking_layer: Rc<Cell<Option<u32>>>,
    }

    impl Focusable for Page {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let blocking_layer = self.blocking_layer.clone();
            page::shortcuts::bind_shortcuts(
                div().child(
                    div()
                        .track_focus(&self.focus)
                        .on_key_down(|event, window, _| {
                            if event.keystroke.key == "f3" {
                                window.prevent_default();
                            }
                        }),
                ),
                self.shortcuts.clone(),
                move |_, _| ShortcutContext {
                    blocking_layer: blocking_layer.get(),
                    ..Default::default()
                },
            )
        }
    }

    #[gpui::test]
    fn page_root_dispatches_native_key_and_unregisters(cx: &mut TestAppContext) {
        let invoked = Rc::new(Cell::new(0));
        let count = invoked.clone();
        let registry = cx.update(page::shortcuts::create_shortcuts);
        let registration = registry.update(cx, |shortcuts, _| {
            shortcuts.register(
                "f2",
                move |_, _, _| count.set(count.get() + 1),
                ShortcutOptions::default(),
            )
        });
        let (page, cx) = cx.add_window_view({
            let shortcuts = registry.clone();
            move |_, cx| Page {
                focus: cx.focus_handle(),
                shortcuts,
                blocking_layer: Rc::default(),
            }
        });
        cx.focus(&page);
        cx.simulate_keystrokes("f2 f3");
        assert_eq!(invoked.get(), 1);
        registry.update(cx, |shortcuts, _| shortcuts.unregister(registration));
        cx.simulate_keystrokes("f2");
        assert_eq!(invoked.get(), 1);
    }

    #[gpui::test]
    fn modal_shortcut_wins_until_its_layer_closes(cx: &mut TestAppContext) {
        let calls = Rc::new(Cell::new(""));
        let blocking_layer = Rc::new(Cell::new(None));
        let registry = cx.update(page::shortcuts::create_shortcuts);
        registry.update(cx, |shortcuts, _| {
            let page = calls.clone();
            shortcuts.register("f2 f3", move |_, _, _| page.set("page"), Default::default());
            let popup = calls.clone();
            let layer = blocking_layer.clone();
            shortcuts.register(
                "f2",
                move |_, _, _| popup.set("modal"),
                ShortcutOptions {
                    layer: Some(Rc::new(move || ShortcutLayer::Popup(layer.get()))),
                    ..Default::default()
                },
            );
        });
        let (page, cx) = cx.add_window_view({
            let blocking_layer = blocking_layer.clone();
            move |_, cx| Page {
                focus: cx.focus_handle(),
                shortcuts: registry,
                blocking_layer,
            }
        });
        cx.focus(&page);
        cx.simulate_keystrokes("f3");
        assert_eq!(calls.get(), "");
        cx.simulate_keystrokes("f2");
        assert_eq!(calls.replace(""), "page");
        blocking_layer.set(Some(4));
        cx.simulate_keystrokes("f2");
        assert_eq!(calls.replace(""), "modal");
        blocking_layer.set(None);
        cx.simulate_keystrokes("f2");
        assert_eq!(calls.get(), "page");
    }

    #[gpui::test]
    fn shortcuts_stay_with_the_window_that_received_the_key(cx: &mut TestAppContext) {
        let calls = Rc::new(Cell::new(Vec::new()));
        let mut open = |name| {
            let calls = calls.clone();
            cx.add_window(move |_, cx| {
                let shortcuts = page::shortcuts::create_shortcuts(cx);
                shortcuts.update(cx, |shortcuts, _| {
                    shortcuts.register(
                        "ctrl+shift+z ctrl+y",
                        move |_, _, _| {
                            let mut history = calls.take();
                            history.push(name);
                            calls.set(history);
                        },
                        Default::default(),
                    );
                });
                Page {
                    shortcuts,
                    focus: cx.focus_handle(),
                    blocking_layer: Rc::default(),
                }
            })
        };
        let left = open("left");
        let right = open("right");
        for window in [left, right] {
            window
                .update(cx, |page, window, cx| window.focus(&page.focus, cx))
                .unwrap();
        }
        cx.simulate_keystrokes(left.into(), "ctrl-shift-z ctrl-y ctrl-z");
        cx.simulate_keystrokes(right.into(), "ctrl-y");
        assert_eq!(calls.take(), ["left", "left", "right"]);
    }

    #[test]
    fn duplicate_alternatives_respect_scope_layer_and_predicates() {
        let mut shortcuts = Shortcuts::new(ShortcutPlatform::Other);
        let unconditional = ShortcutOptions::default();
        shortcuts.register("delete Backspace", |_, _, _| {}, Default::default());
        shortcuts.register("mod+d", |_, _, _| {}, Default::default());
        assert!(shortcuts.has_duplicate(&"backspace".into(), &unconditional));
        assert!(shortcuts.has_duplicate(&"ctrl+d".into(), &unconditional));
        assert!(!shortcuts.has_duplicate(
            &"backspace".into(),
            &ShortcutOptions {
                scope: Some("editor".into()),
                ..Default::default()
            }
        ));
        assert!(!shortcuts.has_duplicate(
            &"backspace".into(),
            &ShortcutOptions {
                layer: Some(Rc::new(|| ShortcutLayer::Popup(Some(1)))),
                ..Default::default()
            }
        ));
        assert!(!shortcuts.has_duplicate(
            &"backspace".into(),
            &ShortcutOptions {
                when: Some(Rc::new(|| true)),
                ..Default::default()
            }
        ));
    }

    #[test]
    fn modifier_policy_checks_the_alternative_that_matched() {
        let mut shortcuts = Shortcuts::new(ShortcutPlatform::Other);
        shortcuts.register("/ ctrl+f", |_, _, _| {}, Default::default());
        shortcuts.register(
            "ctrl+z",
            |_, _, _| {},
            ShortcutOptions {
                allow_in_input: AllowInInput::Never,
                ..Default::default()
            },
        );
        shortcuts.register("ctrl+s", |_, _, _| {}, Default::default());
        shortcuts.register("j", |_, _, _| {}, Default::default());
        let can_run = |keys, typing| {
            shortcuts
                .handler(
                    &KeyDownEvent {
                        keystroke: Keystroke::parse(keys).unwrap(),
                        is_held: false,
                        prefer_character_input: false,
                    },
                    ShortcutContext {
                        typing,
                        ..Default::default()
                    },
                )
                .is_some()
        };
        assert!(!can_run("/", true));
        assert!(can_run("ctrl-f", true));
        assert!(!can_run("ctrl-z", true));
        assert!(can_run("ctrl-z", false));
        assert!(can_run("ctrl-s", true));
        assert!(!can_run("j", true));
    }

    #[test]
    fn bindings_match_layout_output_and_exact_modifiers() {
        use ShortcutPlatform::{Apple, Other};
        for (stroke, keys, platform, expected) in [
            ("cmd-n", "mod+n", Apple, true),
            ("ctrl-shift-n->N", "mod+shift+n", Other, true),
            ("cmd-k", "mod+k", Apple, true),
            ("cmd-k", "mod+k", Other, false),
            ("ctrl-k", "mod+k", Other, true),
            ("ctrl-k", "mod+k", Apple, false),
            ("alt-n->˜", "alt+n", Apple, true),
            ("alt-n->Dead", "alt+n", Apple, true),
            ("alt-1->¡", "alt+1", Apple, true),
            ("ctrl-n->т", "mod+n", Other, true),
            ("ctrl-a->q", "mod+a", Other, false),
            ("ctrl-q->a", "mod+a", Other, true),
            ("shift-1->!", "shift+1", Other, true),
            ("cmd-backspace", "mod+backspace", Apple, true),
            ("escape", "esc", Apple, true),
            ("alt-up", "alt+up", Apple, true),
            ("ctrl-space", "ctrl+space", Apple, true),
            ("cmd-/", "mod+/", Apple, true),
            ("cmd-shift-n", "mod+n", Apple, false),
            ("n", "mod+n", Apple, false),
            ("cmd-m", "mod+n", Apple, false),
        ] {
            assert_eq!(
                matches_shortcut(&Keystroke::parse(stroke).unwrap(), keys, platform),
                expected,
                "{stroke} matching {keys} on {platform:?}"
            );
        }
        let mut missing = Keystroke::parse("ctrl-k").unwrap();
        missing.key.clear();
        assert!(!matches_shortcut(&missing, "mod+k", Other));
        assert!(!matches_shortcut(&missing, "f6", Apple));
    }

    #[test]
    fn shortcut_labels_use_platform_order_and_accessibility_names() {
        use ShortcutPlatform::{Apple, Other};
        for (keys, expected) in [
            ("mod+shift+o", "⇧⌘O"),
            ("shift+mod+o", "⇧⌘O"),
            ("mod+alt+i", "⌥⌘I"),
            ("mod+ctrl+f", "⌃⌘F"),
            ("shift+alt+ctrl+mod+k", "⌃⌥⇧⌘K"),
            ("mod+shift+n", "⇧⌘N"),
            ("mod+n", "⌘N"),
            ("alt+n", "⌥N"),
            ("mod+backspace", "⌘⌫"),
            ("delete", "⌦"),
            ("shift+enter", "⇧↩"),
            ("esc", "⎋"),
            ("ctrl+tab", "⌃⇥"),
            ("alt+up", "⌥↑"),
            ("mod+down", "⌘↓"),
            ("mod+left", "⌘←"),
            ("mod+right", "⌘→"),
            ("ctrl+space", "⌃␣"),
        ] {
            assert_eq!(
                format_shortcut(keys, Apple),
                format!("\u{2066}{expected}\u{2069}")
            );
        }
        for (keys, expected) in [
            ("mod+shift+o", "Ctrl+Shift+O"),
            ("mod+n", "Ctrl+N"),
            ("mod+backspace", "Ctrl+Backspace"),
            ("delete", "Del"),
            ("shift+enter", "Shift+Enter"),
            ("esc", "Esc"),
            ("ctrl+tab", "Ctrl+Tab"),
            ("alt+up", "Alt+Up"),
            ("ctrl+space", "Ctrl+Space"),
            ("mod+shift+z mod+y", "Ctrl+Shift+Z"),
            (" mod+y", "Ctrl+Y"),
        ] {
            assert_eq!(
                format_shortcut(keys, Other),
                format!("\u{2066}{expected}\u{2069}")
            );
        }
        for (keys, platform, expected) in [
            ("mod+backspace", Apple, "Meta+Backspace"),
            ("option+esc", Other, "Alt+Escape"),
            ("cmd+up", Other, "Meta+ArrowUp"),
            ("shift+space", Apple, "Shift+Space"),
            ("mod+shift+z mod+y", Other, "Control+Shift+Z Control+Y"),
            ("mod+z\n  mod+y ", Other, "Control+Z Control+Y"),
        ] {
            assert_eq!(aria_keyshortcuts(keys, platform), expected);
        }
        for platform in [Apple, Other] {
            assert!(format_shortcut("", platform).is_empty());
            assert!(aria_keyshortcuts("", platform).is_empty());
        }
        let mut shortcuts = Shortcuts::new(Other);
        shortcuts.register("delete backspace", |_, _, _| {}, Default::default());
        let info = &shortcuts.list(ShortcutContext::default())[0];
        assert_eq!(info.keys, "delete backspace");
        assert_eq!(info.aria_keyshortcuts, "Delete Backspace");
    }

    #[test]
    fn typed_symbols_accept_layout_shift() {
        fn matches(input: &'static str, chord: &str) -> bool {
            let stroke = Keystroke::parse(input).unwrap();
            matches_shortcut(&stroke, chord, ShortcutPlatform::Other)
        }
        assert!(matches("shift-/->?", "?"));
        assert!(matches("shift-1->!", "!"));
        assert!(matches("/->!", "!"));
        assert!(matches("shift-/->?", "shift+?"));
        assert!(!matches("/->!", "shift+!"));
        assert!(!matches("ctrl-shift-/->?", "?"));
        assert!(!matches("shift-a->A", "a"));
        assert!(!matches("shift-'->Ä", "ä"));
        assert!(matches("shift-'->Ä", "shift+ä"));
        assert!(matches("shift-4->€", "€"));
    }

    #[test]
    fn option_punctuation_accepts_dead_keys_but_rejects_other_ascii_keys() {
        let apple = ShortcutPlatform::Apple;
        for (stroke, shortcut, expected) in [
            ("alt-`->Dead", "alt+`", true),
            ("alt-,->≤", "alt+,", true),
            ("shift-,-><", "shift+,", true),
            ("shift-/->_", "shift+/", false),
            ("alt-,->w", "alt+,", false),
        ] {
            assert_eq!(
                matches_shortcut(&Keystroke::parse(stroke).unwrap(), shortcut, apple),
                expected
            );
        }
    }

    #[test]
    fn help_lists_only_eligible_registrations() {
        let mut shortcuts = Shortcuts::new(ShortcutPlatform::Other);
        let context = ShortcutContext::default();
        let search = shortcuts.register(
            "mod+k",
            |_, _, _| {},
            ShortcutOptions {
                description: Some("Search".into()),
                ..Default::default()
            },
        );
        shortcuts.register(
            "mod+s",
            |_, _, _| {},
            ShortcutOptions {
                scope: Some("editor".into()),
                ..Default::default()
            },
        );
        shortcuts.register(
            "g",
            |_, _, _| {},
            ShortcutOptions {
                when: Some(Rc::new(|| false)),
                ..Default::default()
            },
        );
        let visible = shortcuts.list(context);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].keys, "mod+k");
        assert_eq!(visible[0].description.as_deref(), Some("Search"));
        assert_eq!(visible[0].hint, "\u{2066}Ctrl+K\u{2069}");
        assert_eq!(visible[0].aria_keyshortcuts, "Control+K");
        shortcuts.set_scope("editor", true);
        assert_eq!(
            shortcuts
                .list(context)
                .into_iter()
                .map(|info| info.keys)
                .collect::<Vec<_>>(),
            ["mod+k", "mod+s"]
        );
        shortcuts.unregister(search);
        assert_eq!(shortcuts.list(context)[0].keys, "mod+s");
        shortcuts.destroy();
        assert!(shortcuts.list(context).is_empty());
    }

    #[test]
    fn displays_and_matches_alternatives() {
        let apple = ShortcutPlatform::Apple;
        assert_eq!(
            format_shortcut("mod+shift+option+z mod+y", apple),
            "\u{2066}⌥⇧⌘Z\u{2069}"
        );
        assert_eq!(
            aria_keyshortcuts("ctrl+esc option+left", apple),
            "Control+Escape Alt+ArrowLeft"
        );
        assert!(matches_shortcut(
            &Keystroke::parse("ctrl-y").unwrap(),
            "mod+shift+z mod+y",
            ShortcutPlatform::Other
        ));
        assert!(!matches_shortcut(
            &Keystroke::parse("ctrl-shift-y").unwrap(),
            "mod+shift+z mod+y",
            ShortcutPlatform::Other
        ));
    }

    #[test]
    fn shortcut_priority_follows_live_layers_before_registration_order() {
        let mut shortcuts = Shortcuts::new(ShortcutPlatform::Other);
        let top = Rc::new(Cell::new(Some(4)));
        let layer = top.clone();
        let upper = shortcuts.register(
            "esc",
            |_, _, _| {},
            ShortcutOptions {
                layer: Some(Rc::new(move || ShortcutLayer::Popup(layer.get()))),
                ..Default::default()
            },
        );
        let lower = shortcuts.register(
            "esc",
            |_, _, _| {},
            ShortcutOptions {
                layer: Some(Rc::new(|| ShortcutLayer::Popup(Some(2)))),
                repeat: true,
                ..Default::default()
            },
        );
        shortcuts.register("esc", |_, _, _| {}, Default::default());
        let winner = |context, is_held| {
            let event = KeyDownEvent {
                keystroke: Keystroke::parse("escape").unwrap(),
                is_held,
                prefer_character_input: false,
            };
            let handler = shortcuts.handler(&event, context)?;
            shortcuts
                .entries
                .iter()
                .find(|entry| Rc::ptr_eq(&entry.handler, &handler))
                .map(|entry| entry.id)
        };
        let open = ShortcutContext::default();
        assert_eq!(winner(open, false), Some(upper));
        assert_eq!(winner(open, true), None);
        assert_eq!(
            winner(
                ShortcutContext {
                    escape_layer: Some(5),
                    ..open
                },
                false
            ),
            None
        );
        assert_eq!(
            winner(
                ShortcutContext {
                    escape_layer: Some(4),
                    ..open
                },
                false
            ),
            Some(upper)
        );
        top.set(None);
        assert_eq!(winner(open, true), Some(lower));
        assert_eq!(
            winner(
                ShortcutContext {
                    blocking_layer: Some(3),
                    ..open
                },
                false
            ),
            None
        );
        assert_eq!(shortcuts.list(open).len(), 2);
    }

    #[test]
    fn repeat_uses_winning_scope_policy_and_escape_yields_to_higher_layer() {
        let mut shortcuts = Shortcuts::new(ShortcutPlatform::Other);
        let event = |keys, held| KeyDownEvent {
            keystroke: Keystroke::parse(keys).unwrap(),
            is_held: held,
            prefer_character_input: false,
        };
        shortcuts.register(
            "x",
            |_, _, _| {},
            ShortcutOptions {
                repeat: true,
                ..Default::default()
            },
        );
        shortcuts.register(
            "x",
            |_, _, _| {},
            ShortcutOptions {
                scope: Some("editor".into()),
                ..Default::default()
            },
        );
        let context = ShortcutContext::default();
        assert!(shortcuts.handler(&event("x", true), context).is_some());
        shortcuts.set_scope("editor", true);
        assert!(shortcuts.handler(&event("x", true), context).is_none());
        assert!(
            shortcuts
                .handler(
                    &event("x", false),
                    ShortcutContext {
                        typing: true,
                        ..context
                    }
                )
                .is_none()
        );
        shortcuts.register("esc", |_, _, _| {}, ShortcutOptions::default());
        assert!(
            shortcuts
                .handler(
                    &event("escape", false),
                    ShortcutContext {
                        escape_layer: Some(1),
                        ..context
                    }
                )
                .is_none()
        );
    }
}
