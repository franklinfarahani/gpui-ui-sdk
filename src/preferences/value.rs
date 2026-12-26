use crate::storage::ValueStorage;
use gpui::{
    AnyWindowHandle, App, AppContext, Context, Entity, EntityId, Global, SharedString,
    Subscription, WeakEntity, Window, WindowAppearance, WindowId,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

use super::follow;
use crate::kernel::{ChangeDetails, ChangeOptions, ChangeReason, InputEvent, dispatch};

/// Callback for a preference proposal. Cancel its details to keep the previous value.
pub type PreferenceCallback<T> = Box<dyn Fn(&T, &mut ChangeDetails<ChangeReason, InputEvent>)>;

/// Options for a stored or in-memory preference.
pub struct PreferenceOptions<T> {
    /// Name of the attribute used by an upstream renderer.
    pub attribute: SharedString,
    /// Whether upstream scopes the attribute to the document root.
    pub global: bool,
    /// Every allowed choice, in order.
    pub values: Vec<T>,
    /// Choice used when no allowed value has been saved.
    #[doc(alias = "defaultValue")]
    pub default_value: T,
    /// Storage shared by preferences with this key.
    pub storage: Option<ValueStorage>,
    /// Callback for a proposed change.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<PreferenceCallback<T>>,
}

type StorageWatch = RefCell<Option<Subscription>>;

impl<T> Drop for Preference<T> {
    fn drop(&mut self) {
        if let Some(watcher) = self.watcher.upgrade() {
            watcher.take();
        }
    }
}

impl<T> std::fmt::Debug for PreferenceOptions<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreferenceOptions")
            .field("attribute", &self.attribute)
            .field("global", &self.global)
            .field("storage", &self.storage)
            .finish_non_exhaustive()
    }
}

/// Typed projection onto a store field followed by a preference.
#[diagnostic::on_unimplemented(
    message = "implement PreferenceStore to read and write the preference field"
)]
pub trait PreferenceStore<T>: 'static {
    /// Reads the current field.
    fn get(&self) -> T;
    /// Replaces the field.
    fn set(&self, value: T);
}

/// Read-only metadata and state for a preference shown by a renderer.
#[diagnostic::on_unimplemented(
    message = "implement PreferenceLike to expose a preference to a renderer"
)]
pub trait PreferenceLike {
    /// Choice type of this preference.
    type Value: Clone + 'static;
    /// Name of the attribute used by an upstream renderer.
    fn attribute<'a>(&'a self, cx: &'a App) -> &'a str;
    /// Whether upstream scopes the attribute to the document root.
    fn global(&self, cx: &App) -> bool;
    /// Allowed choices in order.
    fn values<'a>(&'a self, cx: &'a App) -> &'a [Self::Value];
    /// Choice when no allowed value has been saved.
    #[doc(alias = "defaultValue")]
    fn default_value(&self, cx: &App) -> Self::Value;
    /// Optional storage.
    fn storage<'a>(&'a self, cx: &'a App) -> Option<&'a ValueStorage>;
    /// Choice available at construction.
    #[doc(alias = "initialState")]
    fn initial_state(&self) -> Self::Value;
    /// Current choice.
    fn get(&self, cx: &App) -> Self::Value;
    /// Hears future changes until the returned subscription drops.
    fn subscribe(
        source: &Entity<Self>,
        listener: impl FnMut(Self::Value, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription
    where
        Self: Sized + 'static;
}

/// Creates a preference and reads the first native storage snapshot.
///
/// # Panics
///
/// Panics if the default is outside the allowed list or the attribute is not
/// a `data-*` name using lowercase ASCII, digits and hyphens.
#[doc(alias = "createPreference")]
pub fn create_preference<T: Clone + PartialEq + Serialize + DeserializeOwned + 'static>(
    options: PreferenceOptions<T>,
    cx: &mut App,
) -> Entity<Preference<T>> {
    let valid = options.attribute.strip_prefix("data-").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    });
    assert!(
        valid,
        "preference attribute must be a lowercase data-* attribute"
    );
    assert!(
        options.values.contains(&options.default_value),
        "preference default must be one of its values"
    );
    Preference::create(options, cx)
}

/// A typed, observable choice, optionally synchronized with shared storage.
pub struct Preference<T> {
    value: T,
    initial: T,
    attribute: SharedString,
    global: bool,
    default: T,
    allowed: Vec<T>,
    storage: Option<ValueStorage>,
    saved: Option<SharedString>,
    pending_restore: bool,
    accept: Option<PreferenceCallback<T>>,
    watcher: Weak<StorageWatch>,
}

impl<T> std::fmt::Debug for Preference<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Preference")
            .field("storage", &self.storage)
            .field("saved", &self.saved)
            .finish_non_exhaustive()
    }
}

// A string saves as itself, like upstream's `"dark"`; other values as JSON.
fn encode(value: &impl Serialize) -> Option<SharedString> {
    match serde_json::to_value(value).ok()? {
        Value::String(text) => Some(text.into()),
        value => Some(value.to_string().into()),
    }
}

fn decode<T: DeserializeOwned>(saved: &str) -> Option<T> {
    serde_json::from_str(saved)
        .ok()
        .or_else(|| serde_json::from_value(Value::String(saved.to_owned())).ok())
}

impl<T: Clone + PartialEq + Serialize + DeserializeOwned + 'static> Preference<T> {
    fn create(options: PreferenceOptions<T>, cx: &mut App) -> Entity<Self> {
        let PreferenceOptions {
            values: allowed,
            default_value: default,
            storage,
            attribute,
            global,
            on_value_change: accept,
        } = options;
        cx.new(|cx| {
            let saved = storage.as_ref().and_then(|storage| storage.get(cx));
            let restored = saved
                .as_deref()
                .and_then(decode)
                .filter(|saved| allowed.contains(saved));
            let pending_restore = restored.is_some()
                && restored.as_ref() != Some(&default)
                && storage
                    .as_ref()
                    .is_some_and(|storage| !storage.reads_on_server());
            let value = restored.unwrap_or_else(|| default.clone());
            Self {
                initial: if pending_restore {
                    default.clone()
                } else {
                    value.clone()
                },
                value,
                attribute,
                global,
                default,
                allowed,
                storage,
                saved,
                pending_restore,
                accept,
                watcher: Weak::new(),
            }
        })
    }

    /// Gets the current choice.
    pub fn get(&self) -> &T {
        &self.value
    }

    /// Provides the allowed choices in their configured order.
    pub fn values(&self) -> &[T] {
        &self.allowed
    }

    /// Name of the attribute used by an upstream renderer.
    #[must_use]
    pub fn attribute(&self) -> &str {
        &self.attribute
    }

    /// Whether upstream scopes the attribute to the document root.
    #[must_use]
    pub fn global(&self) -> bool {
        self.global
    }

    /// Choice when no allowed value has been saved.
    #[doc(alias = "defaultValue")]
    pub fn default_value(&self) -> &T {
        &self.default
    }

    /// Storage used for this choice, if configured.
    #[must_use]
    pub fn storage(&self) -> Option<&ValueStorage> {
        self.storage.as_ref()
    }

    /// The default choice, or the initial value from cookie storage.
    #[doc(alias = "initialState")]
    pub fn initial_state(&self) -> &T {
        &self.initial
    }

    /// Hears changes to the choice until the returned native subscription drops.
    pub fn subscribe(
        source: &Entity<Self>,
        mut listener: impl FnMut(T, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        let native = cx.observe(source, move |source, cx| {
            listener(source.read(cx).value.clone(), cx)
        });
        let watcher = Self::watch_storage(source, cx);
        Subscription::new(move || drop((native, watcher)))
    }

    // Keep one observation per preference, shared by direct subscribers and
    // any color schemes using it. A retained entity alone does not poll disk.
    fn watch_storage(source: &Entity<Self>, cx: &mut App) -> Option<Rc<StorageWatch>> {
        let preference = source.read(cx);
        let storage = preference.storage.clone()?;
        if let Some(watcher) = preference.watcher.upgrade() {
            return Some(watcher);
        }
        let watcher = Rc::<StorageWatch>::default();
        let weak = Rc::downgrade(&watcher);
        let target = source.downgrade();
        let guard = storage.subscribe(
            move |_, cx| {
                let weak = weak.clone();
                let target = target.clone();
                // A write from inside set can arrive while the entity is borrowed.
                cx.defer(move |cx| {
                    if weak.upgrade().is_some() {
                        let _ = target.update(cx, |preference, cx| {
                            preference.restore(ChangeReason::StorageSync, cx);
                        });
                    }
                });
            },
            cx,
        );
        watcher.replace(Some(guard));
        source.update(cx, |preference, cx| {
            preference.watcher = Rc::downgrade(&watcher);
            preference.restore(ChangeReason::Restore, cx);
        });
        Some(watcher)
    }

    /// Writes the current state on deferred attachment and follows later changes.
    /// Dropping the subscription before attachment leaves the field untouched.
    pub fn follow(
        source: &Entity<Self>,
        store: impl PreferenceStore<T>,
        cx: &mut App,
    ) -> crate::kernel::Subscription {
        follow(
            source,
            |preference, _| preference.value.clone(),
            Self::subscribe,
            move |value| {
                if store.get() != value {
                    store.set(value);
                }
            },
            cx,
        )
    }

    /// Publishes an allowed choice. A failed save leaves the choice active in memory.
    pub fn set(&mut self, next: T, change: ChangeOptions, cx: &mut Context<Self>) -> bool {
        let reason = change.reason.unwrap_or(ChangeReason::Imperative);
        if !self.accepts(&next, change) {
            return false;
        }
        self.pending_restore = false;
        if !matches!(reason, ChangeReason::Restore | ChangeReason::StorageSync)
            && let Some(storage) = &self.storage
            && let Some(encoded) = encode(&next)
            && storage.set(encoded.clone(), cx)
        {
            self.saved = Some(encoded);
        }
        self.value = next;
        cx.notify();
        true
    }

    fn accepts(&self, next: &T, change: ChangeOptions) -> bool {
        &self.value != next
            && self.allowed.contains(next)
            && self.accept.as_ref().is_none_or(|accept| {
                !dispatch(next, change.resolve(ChangeReason::Imperative), accept)
            })
    }

    fn restore(&mut self, reason: ChangeReason, cx: &mut Context<Self>) {
        let Some(storage) = &self.storage else {
            return;
        };
        let saved = storage.get(cx);
        if self.pending_restore {
            // Before the first subscription get() previews the saved choice.
            // Restore still proposes it against the original default.
            self.pending_restore = false;
            self.value = self.default.clone();
        } else if self.saved == saved {
            return;
        }
        let next = saved
            .as_deref()
            .and_then(decode)
            .filter(|saved| self.allowed.contains(saved))
            .unwrap_or_else(|| self.default.clone());
        self.saved = saved;
        if self.accepts(
            &next,
            ChangeOptions {
                reason: Some(reason),
                event: None,
            },
        ) {
            self.value = next;
            cx.notify();
        }
    }
}

impl<T: Clone + PartialEq + Serialize + DeserializeOwned + 'static> PreferenceLike
    for Preference<T>
{
    type Value = T;

    fn attribute<'a>(&'a self, _: &'a App) -> &'a str {
        Preference::attribute(self)
    }
    fn global(&self, _: &App) -> bool {
        Preference::global(self)
    }
    fn values<'a>(&'a self, _: &'a App) -> &'a [T] {
        Preference::values(self)
    }
    fn default_value(&self, _: &App) -> T {
        Preference::default_value(self).clone()
    }
    fn storage<'a>(&'a self, _: &'a App) -> Option<&'a ValueStorage> {
        Preference::storage(self)
    }
    fn initial_state(&self) -> T {
        Preference::initial_state(self).clone()
    }
    fn get(&self, _: &App) -> T {
        Preference::get(self).clone()
    }
    fn subscribe(
        source: &Entity<Self>,
        listener: impl FnMut(T, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        Preference::subscribe(source, listener, cx)
    }
}

/// User choice for an app's color scheme.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSchemeValue {
    /// Follow the window's system appearance.
    #[default]
    #[doc(alias = "system")]
    System,
    /// Use the light palette.
    #[doc(alias = "light")]
    Light,
    /// Use the dark palette.
    #[doc(alias = "dark")]
    Dark,
}

/// The scheme used for rendering.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SystemColorScheme {
    /// The light palette.
    #[doc(alias = "light")]
    Light,
    /// The dark palette.
    #[doc(alias = "dark")]
    Dark,
    /// Appearance unavailable until a window is attached.
    #[default]
    #[doc(alias = "unknown")]
    Unknown,
}

impl From<WindowAppearance> for SystemColorScheme {
    fn from(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
        }
    }
}

/// Current user, system and resolved appearance.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ColorSchemeState {
    /// The chosen setting.
    pub value: ColorSchemeValue,
    /// The window's platform appearance.
    pub system: SystemColorScheme,
    /// Palette to use for rendering.
    pub resolved: SystemColorScheme,
}

/// Options for following or overriding native appearance.
#[derive(Default)]
pub struct ColorSchemeOptions<'a> {
    /// Choice when nothing is saved.
    #[doc(alias = "defaultValue")]
    pub default_value: ColorSchemeValue,
    /// Whether upstream scopes the attribute to the document root.
    pub global: bool,
    /// Appearance before a native window is observed.
    pub initial: SystemColorScheme,
    /// Called when the native window changes appearance.
    #[doc(alias = "onSystemValueChange")]
    pub on_system_value_change: Option<Box<dyn Fn(SystemColorScheme)>>,
    /// Called with a cancelable proposal when the user choice changes.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<PreferenceCallback<ColorSchemeValue>>,
    /// Storage for the user choice.
    pub storage: Option<ValueStorage>,
    /// Native window to observe.
    pub view: Option<&'a mut Window>,
}

impl std::fmt::Debug for ColorSchemeOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorSchemeOptions")
            .field("default_value", &self.default_value)
            .field("initial", &self.initial)
            .finish_non_exhaustive()
    }
}

/// Typed projection onto a store field followed by a color scheme.
#[diagnostic::on_unimplemented(
    message = "implement ColorSchemeStore to read and write the color scheme field"
)]
pub trait ColorSchemeStore: 'static {
    /// Reads the current field.
    fn get(&self) -> ColorSchemeState;
    /// Replaces the field.
    fn set(&self, value: ColorSchemeState);
}

/// A preference followed in one GPUI window.
pub struct ColorScheme {
    preference: Entity<Preference<ColorSchemeValue>>,
    system: SystemColorScheme,
    initial_state: ColorSchemeState,
    on_system_value_change: Option<Box<dyn Fn(SystemColorScheme)>>,
    subscribers: Rc<Cell<usize>>,
    window: Option<AnyWindowHandle>,
    appearance: RefCell<Weak<AppearanceRegistration>>,
    _preference: Subscription,
}

type AppearanceRegistration = RefCell<Option<AppearanceLease>>;
type Schemes = RefCell<BTreeMap<EntityId, WeakEntity<ColorScheme>>>;

struct AppearanceWatch {
    schemes: Rc<Schemes>,
    _observer: Subscription,
}

fn deliver_appearance(schemes: &Schemes, appearance: WindowAppearance, cx: &mut App) {
    let snapshot = schemes.borrow().clone();
    for (id, source) in snapshot {
        if schemes.borrow().contains_key(&id) {
            let _ = source.update(cx, |scheme, cx| {
                scheme.update_appearance(appearance, cx);
            });
        }
    }
}

struct AppearanceLease {
    watch: Rc<AppearanceWatch>,
    id: EntityId,
}

impl Drop for AppearanceLease {
    fn drop(&mut self) {
        self.watch.schemes.borrow_mut().remove(&self.id);
    }
}

#[derive(Default)]
struct AppearanceWatches(BTreeMap<WindowId, Weak<AppearanceWatch>>);

impl Global for AppearanceWatches {}

fn watch_appearance(
    source: &Entity<ColorScheme>,
    window: &mut Window,
    cx: &mut App,
) -> AppearanceLease {
    let id = window.window_handle().window_id();
    let watches = &mut cx.default_global::<AppearanceWatches>().0;
    let watch = watches.get(&id).and_then(Weak::upgrade).unwrap_or_else(|| {
        watches.retain(|_, watch| watch.strong_count() != 0);
        let schemes = Rc::<Schemes>::default();
        let observers = schemes.clone();
        let watch = Rc::new(AppearanceWatch {
            schemes,
            _observer: window.observe_window_appearance(move |window, cx| {
                deliver_appearance(&observers, window.appearance(), cx);
            }),
        });
        watches.insert(id, Rc::downgrade(&watch));
        watch
    });
    let id = source.entity_id();
    watch.schemes.borrow_mut().insert(id, source.downgrade());
    AppearanceLease { watch, id }
}

/// Creates a color scheme that follows the supplied native window, if any.
#[doc(alias = "createColorScheme")]
pub fn create_color_scheme(options: ColorSchemeOptions<'_>, cx: &mut App) -> Entity<ColorScheme> {
    let choice = create_preference(
        PreferenceOptions {
            values: vec![
                ColorSchemeValue::System,
                ColorSchemeValue::Light,
                ColorSchemeValue::Dark,
            ],
            default_value: options.default_value,
            global: options.global,
            attribute: "data-color-scheme".into(),
            storage: options.storage,
            on_value_change: options.on_value_change,
        },
        cx,
    );
    ColorScheme::create(
        choice,
        options.view,
        options.initial,
        options.on_system_value_change,
        cx,
    )
}

impl std::fmt::Debug for ColorScheme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorScheme")
            .field("system", &self.system)
            .finish_non_exhaustive()
    }
}

impl Drop for ColorScheme {
    fn drop(&mut self) {
        if let Some(appearance) = self.appearance.get_mut().upgrade() {
            appearance.take();
        }
    }
}

impl ColorScheme {
    fn create(
        preference: Entity<Preference<ColorSchemeValue>>,
        window: Option<&mut Window>,
        initial: SystemColorScheme,
        on_system_value_change: Option<Box<dyn Fn(SystemColorScheme)>>,
        cx: &mut App,
    ) -> Entity<Self> {
        let initial_state = snapshot(*preference.read(cx).initial_state(), initial);
        cx.new(|cx| Self {
            system: window
                .as_ref()
                .map_or(initial, |window| window.appearance().into()),
            initial_state,
            on_system_value_change,
            subscribers: Rc::default(),
            window: window.map(|window| window.window_handle()),
            appearance: RefCell::default(),
            _preference: cx.observe(&preference, |_, _, cx| cx.notify()),
            preference,
        })
    }

    #[cfg(test)]
    fn preference(
        default: ColorSchemeValue,
        storage: Option<ValueStorage>,
        cx: &mut App,
    ) -> Entity<Preference<ColorSchemeValue>> {
        create_preference(
            PreferenceOptions {
                attribute: "data-color-scheme".into(),
                global: false,
                values: vec![
                    ColorSchemeValue::System,
                    ColorSchemeValue::Light,
                    ColorSchemeValue::Dark,
                ],
                default_value: default,
                storage,
                on_value_change: None,
            },
            cx,
        )
    }

    #[cfg(test)]
    fn bind(
        preference: Entity<Preference<ColorSchemeValue>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::create(
            preference,
            Some(window),
            SystemColorScheme::Unknown,
            None,
            cx,
        )
    }

    fn update_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        let next = appearance.into();
        if self.system != next {
            self.system = next;
            if self.subscribers.get() > 0
                && let Some(callback) = &self.on_system_value_change
            {
                callback(next);
            }
            cx.notify();
        }
    }

    /// Returns the value, window appearance and resolved palette.
    pub fn get(&self, cx: &App) -> ColorSchemeState {
        snapshot(*self.preference.read(cx).get(), self.system)
    }

    /// Changes the preference shared by bound windows.
    pub fn set(&self, value: ColorSchemeValue, change: ChangeOptions, cx: &mut App) -> bool {
        self.preference
            .update(cx, |preference, cx| preference.set(value, change, cx))
    }

    /// Name of the attribute used by an upstream renderer.
    #[must_use]
    pub fn attribute<'a>(&self, cx: &'a App) -> &'a str {
        self.preference.read(cx).attribute()
    }

    /// Whether upstream scopes the attribute to the document root.
    #[must_use]
    pub fn global(&self, cx: &App) -> bool {
        self.preference.read(cx).global()
    }

    /// Choice when no allowed value has been saved.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(&self, cx: &App) -> ColorSchemeValue {
        *self.preference.read(cx).default_value()
    }

    /// Allowed scheme choices, in order.
    #[must_use]
    pub fn values<'a>(&self, cx: &'a App) -> &'a [ColorSchemeValue] {
        self.preference.read(cx).values()
    }

    /// Storage used for this scheme, if configured.
    #[must_use]
    pub fn storage<'a>(&self, cx: &'a App) -> Option<&'a ValueStorage> {
        self.preference.read(cx).storage()
    }

    /// Choice and appearance before native observation.
    #[must_use]
    #[doc(alias = "initialState")]
    pub fn initial_state(&self) -> ColorSchemeState {
        self.initial_state
    }

    /// Hears changes to the choice and native appearance.
    pub fn subscribe(
        source: &Entity<Self>,
        mut listener: impl FnMut(ColorSchemeState, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        let preference = source.read(cx).preference.clone();
        let subscribers = source.read(cx).subscribers.clone();
        subscribers.set(subscribers.get() + 1);
        let appearance = Self::subscribe_appearance(source, cx);
        let native = cx.observe(source, move |source, cx| {
            listener(source.read(cx).get(cx), cx)
        });
        let watcher = Preference::watch_storage(&preference, cx);
        Subscription::new(move || {
            drop(watcher);
            subscribers.set(subscribers.get() - 1);
            drop(native);
            drop(appearance);
        })
    }

    fn subscribe_appearance(
        source: &Entity<Self>,
        cx: &mut App,
    ) -> Option<Rc<AppearanceRegistration>> {
        let scheme = source.read(cx);
        let handle = scheme.window?;
        if let Some(appearance) = scheme.appearance.borrow().upgrade() {
            return Some(appearance);
        }
        let appearance = Rc::<AppearanceRegistration>::default();
        let weak = Rc::downgrade(&appearance);
        scheme.appearance.replace(weak.clone());
        let source = source.downgrade();
        // Registration can be requested while the caller already holds the window.
        cx.defer(move |cx| {
            if let (Some(appearance), Some(source)) = (weak.upgrade(), source.upgrade()) {
                let _ = handle.update(cx, |_, window, cx| {
                    let lease = watch_appearance(&source, window, cx);
                    appearance.replace(Some(lease));
                    source.update(cx, |scheme, cx| {
                        let system = window.appearance().into();
                        if scheme.system != system {
                            scheme.system = system;
                            cx.notify();
                        }
                    });
                });
            }
        });
        Some(appearance)
    }

    /// Writes the current state on deferred attachment and follows later changes.
    /// Dropping the subscription before attachment leaves the field untouched.
    pub fn follow(
        source: &Entity<Self>,
        store: impl ColorSchemeStore,
        cx: &mut App,
    ) -> crate::kernel::Subscription {
        follow(
            source,
            Self::get,
            Self::subscribe,
            move |state| {
                if store.get() != state {
                    store.set(state);
                }
            },
            cx,
        )
    }
}

impl PreferenceLike for ColorScheme {
    type Value = ColorSchemeValue;

    fn attribute<'a>(&'a self, cx: &'a App) -> &'a str {
        ColorScheme::attribute(self, cx)
    }
    fn global(&self, cx: &App) -> bool {
        ColorScheme::global(self, cx)
    }
    fn values<'a>(&'a self, cx: &'a App) -> &'a [ColorSchemeValue] {
        ColorScheme::values(self, cx)
    }
    fn default_value(&self, cx: &App) -> ColorSchemeValue {
        ColorScheme::default_value(self, cx)
    }
    fn storage<'a>(&'a self, cx: &'a App) -> Option<&'a ValueStorage> {
        ColorScheme::storage(self, cx)
    }
    fn initial_state(&self) -> ColorSchemeValue {
        ColorScheme::initial_state(self).value
    }
    fn get(&self, cx: &App) -> ColorSchemeValue {
        ColorScheme::get(self, cx).value
    }
    fn subscribe(
        source: &Entity<Self>,
        mut listener: impl FnMut(ColorSchemeValue, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        let mut previous = source.read(cx).get(cx).value;
        ColorScheme::subscribe(
            source,
            move |state, cx| {
                if state.value != previous {
                    previous = state.value;
                    listener(state.value, cx);
                }
            },
            cx,
        )
    }
}

fn snapshot(value: ColorSchemeValue, system: SystemColorScheme) -> ColorSchemeState {
    let resolved = match value {
        ColorSchemeValue::System => system,
        ColorSchemeValue::Light => SystemColorScheme::Light,
        ColorSchemeValue::Dark => SystemColorScheme::Dark,
    };
    ColorSchemeState {
        value,
        system,
        resolved,
    }
}

/// Applies a `Sec-CH-Prefers-Color-Scheme` hint to an initial appearance.
#[must_use]
#[doc(alias = "colorSchemeOf")]
pub fn color_scheme_of(hint: Option<&str>) -> SystemColorScheme {
    let Some(value) = hint.map(str::trim) else {
        return SystemColorScheme::Unknown;
    };
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    match value {
        "dark" => SystemColorScheme::Dark,
        "light" => SystemColorScheme::Light,
        _ => SystemColorScheme::Unknown,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "preferences")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    struct SchemeView(Entity<ColorScheme>);

    impl gpui::Render for SchemeView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            gpui::div()
        }
    }

    #[gpui::test]
    fn schemes_share_the_window_observer_until_the_last_subscriber_drops(cx: &mut TestAppContext) {
        let window = cx.add_window(|window, cx| {
            SchemeView(create_color_scheme(
                ColorSchemeOptions {
                    view: Some(window),
                    ..Default::default()
                },
                cx,
            ))
        });
        let make_log = || Rc::new(RefCell::new(Vec::new()));
        let left_log = make_log();
        let right_log = make_log();
        let (first, second, repeat, right) = window
            .update(cx, |view, window, cx| {
                let right = create_color_scheme(
                    ColorSchemeOptions {
                        view: Some(window),
                        ..Default::default()
                    },
                    cx,
                );
                let observe = |source: &Entity<ColorScheme>,
                               log: Rc<RefCell<Vec<SystemColorScheme>>>,
                               cx: &mut App| {
                    ColorScheme::subscribe(
                        source,
                        move |state, _| log.borrow_mut().push(state.system),
                        cx,
                    )
                };
                (
                    observe(&view.0, left_log.clone(), cx),
                    observe(&right, right_log.clone(), cx),
                    ColorScheme::subscribe(&view.0, |_, _| {}, cx),
                    right,
                )
            })
            .unwrap();
        cx.run_until_parked();
        let handle: AnyWindowHandle = window.into();
        let watch = cx.update(|cx| {
            let watch = cx.global::<AppearanceWatches>().0[&handle.window_id()].clone();
            assert_eq!(watch.upgrade().unwrap().schemes.borrow().len(), 2);
            watch
        });
        assert_eq!(watch.strong_count(), 2);
        let deliver = |appearance, cx: &mut App| {
            let current = watch.upgrade().unwrap();
            deliver_appearance(&current.schemes, appearance, cx);
        };
        cx.update(|cx| deliver(WindowAppearance::Dark, cx));
        assert_eq!(*left_log.borrow(), [SystemColorScheme::Dark]);
        assert_eq!(*right_log.borrow(), [SystemColorScheme::Dark]);
        drop(first);
        assert_eq!(watch.strong_count(), 2);
        drop(repeat);
        assert_eq!(watch.strong_count(), 1);
        cx.update(|cx| deliver(WindowAppearance::Light, cx));
        assert_eq!(*left_log.borrow(), [SystemColorScheme::Dark]);
        assert_eq!(
            *right_log.borrow(),
            [SystemColorScheme::Dark, SystemColorScheme::Light]
        );
        cx.update(|cx| deliver(WindowAppearance::Dark, cx));
        drop(second);
        assert!(watch.upgrade().is_none());
        let resubscribed = cx.update(|cx| ColorScheme::subscribe(&right, |_, _| {}, cx));
        cx.run_until_parked();
        window
            .update(cx, |_, window, cx| {
                assert_eq!(right.read(cx).get(cx).system, window.appearance().into());
            })
            .unwrap();
        drop(resubscribed);
    }

    #[gpui::test]
    fn chosen_scheme_overrides_each_windows_system_palette(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Light, System};
        let preference = cx.update(|cx| ColorScheme::preference(System, None, cx));
        let mut open = || {
            let preference = preference.clone();
            cx.add_window(move |window, cx| SchemeView(ColorScheme::bind(preference, window, cx)))
        };
        let left = open();
        let right = open();
        left.update(cx, |view, _, cx| {
            view.0.update(cx, |scheme, cx| {
                scheme.update_appearance(WindowAppearance::Dark, cx)
            });
            assert_eq!(
                view.0.read(cx).get(cx),
                ColorSchemeState {
                    value: System,
                    system: SystemColorScheme::Dark,
                    resolved: SystemColorScheme::Dark,
                }
            );
        })
        .unwrap();
        right
            .update(cx, |view, _, cx| {
                let scheme = view.0.clone();
                assert_eq!(
                    scheme.read(cx).get(cx),
                    ColorSchemeState {
                        value: System,
                        system: SystemColorScheme::Light,
                        resolved: SystemColorScheme::Light,
                    }
                );
                scheme.update(cx, |scheme, cx| {
                    assert!(scheme.set(Light, ChangeOptions::default(), cx))
                });
            })
            .unwrap();
        left.update(cx, |view, _, cx| {
            assert_eq!(
                view.0.read(cx).get(cx),
                ColorSchemeState {
                    value: Light,
                    system: SystemColorScheme::Dark,
                    resolved: SystemColorScheme::Light,
                }
            );
            view.0.update(cx, |scheme, cx| {
                assert!(scheme.set(System, ChangeOptions::default(), cx));
                scheme.update_appearance(WindowAppearance::Light, cx);
            });
            assert_eq!(
                view.0.read(cx).get(cx),
                ColorSchemeState {
                    value: System,
                    system: SystemColorScheme::Light,
                    resolved: SystemColorScheme::Light,
                }
            );
        })
        .unwrap();
    }

    use crate::storage::{create_local_storage, create_session_storage, set_storage_file};
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temporary_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("{name}-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[gpui::test]
    fn cookie_choice_is_initial_without_a_restore_request(cx: &mut TestAppContext) {
        use crate::storage::create_cookie_storage;
        let dir = temporary_dir("gpui-preference-cookie");
        cx.update(|cx| {
            set_storage_file(dir.join("storage.json"), cx).unwrap();
            let storage = create_cookie_storage("scheme", Default::default());
            assert!(storage.set("light", cx));
            let scheme = create_color_scheme(
                ColorSchemeOptions {
                    storage: Some(storage),
                    on_value_change: Some(Box::new(|_, _| {
                        panic!("cookie is already the initial choice")
                    })),
                    ..Default::default()
                },
                cx,
            );
            assert_eq!(
                scheme.read(cx).initial_state().value,
                ColorSchemeValue::Light
            );
            let _guard = ColorScheme::subscribe(&scheme, |_, _| {}, cx);
            assert_eq!(scheme.read(cx).get(cx).value, ColorSchemeValue::Light);
        });
        fs::remove_dir_all(dir).unwrap();
    }

    #[gpui::test]
    fn first_subscriber_reads_storage_again_after_the_initial_preview(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};
        let store = create_session_storage("preview");
        let preference = cx.update(|cx| {
            assert!(store.set("dark", cx));
            ColorScheme::preference(System, Some(store.clone()), cx)
        });
        cx.update(|cx| assert!(store.set("light", cx)));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let guard = cx.update(|cx| {
            assert_eq!(*preference.read(cx).get(), Dark);
            let seen = seen.clone();
            Preference::subscribe(
                &preference,
                move |value, _| seen.borrow_mut().push(value),
                cx,
            )
        });
        assert_eq!(*seen.borrow(), [Light]);
        cx.update(|cx| {
            assert!(store.set("dark", cx));
            drop(guard);
        });
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), Light));
        assert_eq!(*seen.borrow(), [Light]);
    }

    #[gpui::test]
    fn saved_choice_reports_restore_on_first_subscribe(cx: &mut TestAppContext) {
        for cancel in [false, true] {
            cx.update(|cx| {
                use ColorSchemeValue::{Dark, System};
                let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
                let storage = create_session_storage("initial-scheme");
                assert!(storage.set("dark", cx));
                let scheme = create_color_scheme(
                    ColorSchemeOptions {
                        storage: Some(storage.clone()),
                        on_value_change: Some(Box::new({
                            let seen = seen.clone();
                            move |value, details| {
                                seen.borrow_mut().push((*value, details.reason));
                                if cancel {
                                    details.cancel();
                                }
                            }
                        })),
                        ..Default::default()
                    },
                    cx,
                );
                assert_eq!(scheme.read(cx).initial_state().value, System);
                assert_eq!(scheme.read(cx).get(cx).value, Dark);
                assert!(seen.borrow().is_empty());
                drop(ColorScheme::subscribe(&scheme, |_, _| {}, cx));
                let _second = ColorScheme::subscribe(&scheme, |_, _| {}, cx);
                assert_eq!(*seen.borrow(), [(Dark, ChangeReason::Restore)]);
                assert_eq!(
                    scheme.read(cx).get(cx).value,
                    if cancel { System } else { Dark }
                );
                assert_eq!(storage.get(cx).as_deref(), Some("dark"));
            });
        }
    }

    #[gpui::test]
    fn storage_changes_while_detached_are_restored_only_on_resubscribe(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};
        let store = create_session_storage("detached");
        let changes = Rc::new(RefCell::new(Vec::new()));
        let scheme = cx.update(|cx| {
            create_color_scheme(
                ColorSchemeOptions {
                    storage: Some(store.clone()),
                    on_value_change: Some(Box::new({
                        let changes = changes.clone();
                        move |value, details| changes.borrow_mut().push((*value, details.reason))
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        let subscribe = |cx: &mut TestAppContext| {
            cx.update(|cx| ColorScheme::subscribe(&scheme, |_, _| {}, cx))
        };
        let first = subscribe(cx);
        let second = subscribe(cx);
        drop(first);
        scheme.update(cx, |scheme, cx| {
            assert!(scheme.set(
                Dark,
                ChangeOptions {
                    reason: Some(ChangeReason::ItemPress),
                    event: None
                },
                cx
            ));
        });
        drop(second);
        cx.update(|cx| assert!(store.remove(cx)));
        cx.update(|cx| assert_eq!(scheme.read(cx).get(cx).value, Dark));
        assert_eq!(*changes.borrow(), [(Dark, ChangeReason::ItemPress)]);
        let third = subscribe(cx);
        cx.update(|cx| assert_eq!(scheme.read(cx).get(cx).value, System));
        assert_eq!(changes.borrow()[1], (System, ChangeReason::Restore));
        drop(third);
        cx.update(|cx| assert!(store.set("light", cx)));
        cx.update(|cx| assert_eq!(scheme.read(cx).get(cx).value, System));
        let _fourth = subscribe(cx);
        cx.update(|cx| assert_eq!(scheme.read(cx).get(cx).value, Light));
        assert_eq!(changes.borrow()[2], (Light, ChangeReason::Restore));
        cx.update(|cx| assert!(store.set("dark", cx)));
        assert_eq!(changes.borrow()[3], (Dark, ChangeReason::StorageSync));
        assert_eq!(changes.borrow().len(), 4);
    }

    #[gpui::test]
    fn stored_choices_validate_and_report_their_change_origin(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let storage = create_session_storage("scheme");
        let scheme = cx.update(|cx| {
            storage.set("sepia", cx);
            let scheme = ColorScheme::preference(System, Some(storage.clone()), cx);
            assert_eq!(*scheme.read(cx).get(), System);
            let changes = changes.clone();
            scheme.update(cx, |scheme, _| {
                scheme.accept = Some(Box::new(move |value, details| {
                    changes.borrow_mut().push((*value, details.reason));
                }))
            });
            scheme
        });
        let _watch = cx.update(|cx| Preference::subscribe(&scheme, |_, _| {}, cx));
        scheme.update(cx, |scheme, cx| {
            assert!(scheme.set(Light, ChangeOptions::default(), cx))
        });
        cx.update(|cx| assert_eq!(storage.get(cx).as_deref(), Some("light")));
        cx.update(|cx| storage.set("dark", cx));
        cx.update(|cx| assert_eq!(*scheme.read(cx).get(), Dark));
        cx.update(|cx| storage.set("sepia", cx));
        cx.update(|cx| assert_eq!(*scheme.read(cx).get(), System));
        assert_eq!(
            *changes.borrow(),
            [
                (Light, ChangeReason::Imperative),
                (Dark, ChangeReason::StorageSync),
                (System, ChangeReason::StorageSync),
            ]
        );
    }

    fn test_preference<T: Clone + PartialEq + Serialize + DeserializeOwned + 'static>(
        values: Vec<T>,
        default_value: T,
        storage: Option<ValueStorage>,
        cx: &mut App,
    ) -> Entity<Preference<T>> {
        create_preference(
            PreferenceOptions {
                attribute: "data-choice".into(),
                global: false,
                values,
                default_value,
                storage,
                on_value_change: None,
            },
            cx,
        )
    }

    #[gpui::test]
    fn generic_preferences_reject_choices_outside_their_list(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let allowed = vec!["default".to_owned(), "dark".to_owned()];
            let storage = create_session_storage("skin-tone");
            let preference = test_preference(allowed, "default".into(), Some(storage.clone()), cx);
            assert_eq!(preference.read(cx).get(), "default");
            preference.update(cx, |preference, cx| {
                assert!(preference.set("dark".into(), ChangeOptions::default(), cx));
                assert!(!preference.set("purple".into(), ChangeOptions::default(), cx));
            });
            assert_eq!(preference.read(cx).get(), "dark");
            assert_eq!(storage.get(cx).as_deref(), Some("dark"));
        });
    }

    #[gpui::test]
    fn non_string_choices_save_as_json(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let storage = create_session_storage("columns");
            let preference = test_preference(vec![1, 2, 3], 1, Some(storage.clone()), cx);
            preference.update(cx, |preference, cx| {
                assert!(preference.set(3, ChangeOptions::default(), cx))
            });
            assert_eq!(storage.get(cx).as_deref(), Some("3"));
            let reopened = test_preference(vec![1, 2, 3], 1, Some(storage), cx);
            assert_eq!(*reopened.read(cx).get(), 3);
        });
    }

    #[gpui::test]
    fn local_preferences_sync_between_windows_until_unmounted(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};

        let dir = temporary_dir("gpui-scheme");
        let path = dir.join("storage.json");
        cx.update(|cx| set_storage_file(&path, cx).unwrap());
        let writer = create_local_storage("scheme");
        let left = cx.add_window(|window, cx| {
            let preference =
                ColorScheme::preference(System, Some(create_local_storage("scheme")), cx);
            SchemeView(ColorScheme::bind(preference, window, cx))
        });
        let right = cx.add_window(|window, cx| {
            let preference =
                ColorScheme::preference(System, Some(create_local_storage("scheme")), cx);
            SchemeView(ColorScheme::bind(preference, window, cx))
        });
        let (events, _observer, released) = right
            .update(cx, |view, _, cx| {
                let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                let seen = events.clone();
                let observer = ColorScheme::subscribe(
                    &view.0,
                    move |state, _| {
                        seen.borrow_mut().push(state.value);
                    },
                    cx,
                );
                (events, observer, view.0.downgrade())
            })
            .unwrap();

        left.update(cx, |view, _, cx| {
            assert_eq!(view.0.read(cx).get(cx).value, System);
            let scheme = view.0.clone();
            scheme.update(cx, |scheme, cx| {
                assert!(scheme.set(Dark, ChangeOptions::default(), cx))
            });
        })
        .unwrap();
        assert_eq!(*events.borrow(), [Dark]);
        right
            .update(cx, |view, _, cx| {
                assert_eq!(view.0.read(cx).get(cx).resolved, SystemColorScheme::Dark);
            })
            .unwrap();

        cx.update(|cx| {
            create_local_storage("density").set("compact", cx);
            create_session_storage("scheme").set("light", cx);
        });
        assert_eq!(*events.borrow(), [Dark]);
        cx.update(|cx| writer.remove(cx));
        assert_eq!(*events.borrow(), [Dark, System]);
        cx.update(|cx| writer.set("light", cx));
        assert_eq!(*events.borrow(), [Dark, System, Light]);

        right
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert!(released.upgrade().is_none());
        cx.update(|cx| writer.set("dark", cx));
        assert_eq!(*events.borrow(), [Dark, System, Light]);
        left.update(cx, |view, _, cx| {
            assert_eq!(view.0.read(cx).get(cx).value, Dark);
        })
        .unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[gpui::test]
    fn failed_save_keeps_the_new_preference_visible(cx: &mut TestAppContext) {
        let dir = temporary_dir("gpui-preference");
        let path = dir.join("storage.json");
        fs::write(&path, br#"{"local":{"scheme":"light"}}"#).unwrap();
        let storage = create_local_storage("scheme");
        let preference = cx.update(|cx| {
            set_storage_file(&path, cx).unwrap();
            let preference =
                ColorScheme::preference(ColorSchemeValue::System, Some(storage.clone()), cx);
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Light);
            preference
        });
        let _watch = cx.update(|cx| Preference::subscribe(&preference, |_, _| {}, cx));
        // A folder where the file should be: the write can't replace it.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        cx.update(|cx| {
            assert!(preference.update(cx, |p, cx| p.set(
                ColorSchemeValue::Dark,
                ChangeOptions::default(),
                cx
            )));
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark);
            assert_eq!(storage.get(cx).as_deref(), Some("light"));
        });
        drop(_watch);
        let _resubscribed = cx.update(|cx| Preference::subscribe(&preference, |_, _| {}, cx));
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark));
        fs::remove_dir(&path).unwrap();
        // The file is gone, so the next write finds no saved scheme, and the
        // preference follows it back to its default.
        cx.update(|cx| create_local_storage("another-key").set("true", cx));
        cx.update(|cx| {
            assert_eq!(storage.get(cx), None);
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System);
        });
        fs::remove_dir_all(&dir).unwrap();
    }

    #[gpui::test]
    fn a_saved_choice_can_be_reset_before_observers_bind(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = create_session_storage("scheme");
            store.set("dark", cx);
            let preference =
                ColorScheme::preference(ColorSchemeValue::System, Some(store.clone()), cx);
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark);
            assert!(preference.update(cx, |p, cx| p.set(
                ColorSchemeValue::System,
                ChangeOptions::default(),
                cx
            )));
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System);
            assert_eq!(store.get(cx).as_deref(), Some("system"));
        });
    }

    #[gpui::test]
    fn removal_restores_default_and_declined_changes_do_not_persist(cx: &mut TestAppContext) {
        let store = create_session_storage("scheme");
        let preference = cx.update(|cx| {
            let preference =
                ColorScheme::preference(ColorSchemeValue::System, Some(store.clone()), cx);
            preference.update(cx, |preference, _| {
                preference.accept = Some(Box::new(|scheme, details| {
                    if *scheme == ColorSchemeValue::Light {
                        details.cancel();
                    }
                }));
            });
            preference
        });
        let _watch = cx.update(|cx| Preference::subscribe(&preference, |_, _| {}, cx));
        cx.update(|cx| {
            assert!(!preference.update(cx, |p, cx| p.set(
                ColorSchemeValue::Light,
                ChangeOptions::default(),
                cx
            )));
            assert!(preference.update(cx, |p, cx| p.set(
                ColorSchemeValue::Dark,
                ChangeOptions::default(),
                cx
            )));
            assert_eq!(store.get(cx).as_deref(), Some("dark"));
        });
        cx.update(|cx| {
            store.remove(cx);
        });
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System));
    }

    #[test]
    fn scheme_hint_reads_quoted_plain_and_unknown_values() {
        assert_eq!(color_scheme_of(Some(" \"dark\" ")), SystemColorScheme::Dark);
        assert_eq!(color_scheme_of(Some("light")), SystemColorScheme::Light);
        assert_eq!(color_scheme_of(Some("sepia")), SystemColorScheme::Unknown);
        assert_eq!(color_scheme_of(None), SystemColorScheme::Unknown);
    }

    #[gpui::test]
    fn color_scheme_follows_the_initial_native_value_and_cancelable_changes(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            let scheme = create_color_scheme(
                ColorSchemeOptions {
                    initial: SystemColorScheme::Dark,
                    on_value_change: Some(Box::new(|value, details| {
                        assert_eq!(details.reason, ChangeReason::Imperative);
                        if *value == ColorSchemeValue::Light {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                cx,
            );
            let initial = scheme.read(cx).initial_state();
            assert_eq!(initial, scheme.read(cx).get(cx));
            assert_eq!(initial.resolved, SystemColorScheme::Dark);
            let choice = scheme.read(cx).preference.clone();
            assert!(!choice.update(cx, |choice, cx| choice.set(
                ColorSchemeValue::Light,
                ChangeOptions::default(),
                cx
            )));
            assert_eq!(scheme.read(cx).get(cx), initial);
        });
    }

    #[gpui::test]
    fn preference_follow_defers_writing_until_attached(cx: &mut TestAppContext) {
        struct Projection(Rc<Cell<u8>>);
        impl PreferenceStore<u8> for Projection {
            fn get(&self) -> u8 {
                self.0.get()
            }

            fn set(&self, value: u8) {
                self.0.set(value);
            }
        }

        let canceled = Rc::new(Cell::new(0));
        let active = Rc::new(Cell::new(0));
        let (_choice, _guard) = cx.update(|cx| {
            let choice = create_preference(
                PreferenceOptions {
                    values: vec![1, 2],
                    default_value: 1,
                    attribute: "data-choice".into(),
                    global: false,
                    storage: None,
                    on_value_change: None,
                },
                cx,
            );
            choice.update(cx, |choice, cx| {
                assert!(choice.set(2, ChangeOptions::default(), cx));
            });
            drop(Preference::follow(
                &choice,
                Projection(canceled.clone()),
                cx,
            ));
            let guard = Preference::follow(&choice, Projection(active.clone()), cx);
            assert_eq!(canceled.get(), 0);
            assert_eq!(active.get(), 0);
            (choice, guard)
        });
        assert_eq!(canceled.get(), 0);
        assert_eq!(active.get(), 2);
    }

    #[gpui::test]
    fn dropping_follow_before_deferred_attachment_keeps_seeded_state(cx: &mut TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        struct Projection(Rc<Cell<ColorSchemeState>>);
        impl ColorSchemeStore for Projection {
            fn get(&self) -> ColorSchemeState {
                self.0.get()
            }
            fn set(&self, value: ColorSchemeState) {
                self.0.set(value);
            }
        }
        let seeded = snapshot(ColorSchemeValue::Light, SystemColorScheme::Light);
        let canceled = Rc::new(Cell::new(seeded));
        let active = Rc::new(Cell::new(seeded));
        let (_window, _follow) = cx.update(|cx| {
            let color = create_color_scheme(ColorSchemeOptions::default(), cx);
            color.update(cx, |color, cx| {
                color.update_appearance(WindowAppearance::Dark, cx)
            });
            drop(ColorScheme::follow(
                &color,
                Projection(canceled.clone()),
                cx,
            ));
            let guard = ColorScheme::follow(&color, Projection(active.clone()), cx);
            assert_eq!(canceled.get(), seeded);
            assert_eq!(active.get(), seeded);
            (color, guard)
        });
        assert_eq!(canceled.get(), seeded);
        assert_eq!(active.get().resolved, SystemColorScheme::Dark);
    }

    #[gpui::test]
    fn appearance_callback_runs_only_while_a_color_scheme_is_subscribed(cx: &mut TestAppContext) {
        let systems = Rc::new(std::cell::RefCell::new(Vec::new()));
        let listeners = Rc::new(Cell::new(0));
        let scheme = cx.update(|cx| {
            let systems = systems.clone();
            create_color_scheme(
                ColorSchemeOptions {
                    on_system_value_change: Some(Box::new(move |system| {
                        systems.borrow_mut().push(system)
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        scheme.update(cx, |scheme, cx| {
            scheme.update_appearance(WindowAppearance::Light, cx)
        });
        let subscribe = |cx: &mut App| {
            let listeners = listeners.clone();
            ColorScheme::subscribe(&scheme, move |_, _| listeners.set(listeners.get() + 1), cx)
        };
        let first = cx.update(subscribe);
        let second = cx.update(subscribe);
        scheme.update(cx, |scheme, cx| {
            scheme.update_appearance(WindowAppearance::Dark, cx)
        });
        assert_eq!(*systems.borrow(), [SystemColorScheme::Dark]);
        assert_eq!(listeners.get(), 2);
        drop(first);
        scheme.update(cx, |scheme, cx| {
            scheme.update_appearance(WindowAppearance::Light, cx)
        });
        assert_eq!(
            *systems.borrow(),
            [SystemColorScheme::Dark, SystemColorScheme::Light]
        );
        assert_eq!(listeners.get(), 3);
        drop(second);
        scheme.update(cx, |scheme, cx| {
            scheme.update_appearance(WindowAppearance::Dark, cx)
        });
        assert_eq!(systems.borrow().len(), 2);
        assert_eq!(listeners.get(), 3);
    }

    #[gpui::test]
    fn invalid_preference_metadata_fails_at_construction(cx: &mut TestAppContext) {
        // Catch inside the app update so the test context can finish the frame.
        cx.update(|cx| {
            use std::panic::{AssertUnwindSafe, catch_unwind};
            for (attribute, choice) in [("theme", "dark"), ("data-scheme", "unknown")] {
                let setup = || PreferenceOptions {
                    attribute: attribute.into(),
                    global: false,
                    values: vec!["dark".to_owned(), "light".to_owned()],
                    default_value: choice.to_owned(),
                    storage: None,
                    on_value_change: None,
                };
                assert!(catch_unwind(AssertUnwindSafe(|| create_preference(setup(), cx))).is_err());
            }
        });
    }
}
