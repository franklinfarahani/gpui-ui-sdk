use gpui::{
    App, AppContext, Context, Entity, Global, Subscription, WeakEntity, Window, WindowAppearance,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Default)]
struct LocalStores(BTreeMap<PathBuf, WeakEntity<ValueStorage>>);

impl Global for LocalStores {}

/// An observable set of values shared by preferences in an app.
#[derive(Debug, Default)]
pub struct ValueStorage {
    path: Option<PathBuf>,
    values: BTreeMap<String, Value>,
}

impl ValueStorage {
    /// Creates an in-memory store whose lifetime follows its GPUI entity.
    pub fn session(cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self::default())
    }

    /// Opens a JSON preference file, starting empty if it does not exist.
    ///
    /// Opens of the same file in an app share one observable store.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the path can't be resolved, the file can't be
    /// read, or its contents aren't a JSON object.
    pub fn local(path: impl Into<PathBuf>, cx: &mut App) -> io::Result<Entity<Self>> {
        let path = std::path::absolute(path.into())?;
        let path = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => fs::canonicalize(parent)
                .map(|parent| parent.join(name))
                .unwrap_or(path),
            _ => path,
        };
        if let Some(store) = cx
            .try_global::<LocalStores>()
            .and_then(|stores| stores.0.get(&path))
            .and_then(WeakEntity::upgrade)
        {
            store.update(cx, Self::reload)?;
            return Ok(store);
        }

        let values = read_snapshot(&path)?;
        let store = cx.new(|cx| {
            let release_path = path.clone();
            let released = cx.entity_id();
            cx.on_release(move |_, cx| {
                if cx.try_global::<LocalStores>().is_some_and(|stores| {
                    stores
                        .0
                        .get(&release_path)
                        .is_some_and(|store| store.entity_id() == released)
                }) {
                    cx.global_mut::<LocalStores>().0.remove(&release_path);
                }
            })
            .detach();
            Self {
                path: Some(path.clone()),
                values,
            }
        });
        cx.default_global::<LocalStores>()
            .0
            .insert(path, store.downgrade());
        Ok(store)
    }

    /// Deserializes a stored value, returning none for absent or incompatible data.
    #[must_use]
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_value(self.values.get(key)?.clone()).ok()
    }

    /// Saves a value and notifies observers after a successful change.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the value can't be serialized or a file-backed
    /// store can't be written. The value isn't changed then.
    pub fn set(
        &mut self,
        key: &str,
        value: impl Serialize,
        cx: &mut Context<Self>,
    ) -> io::Result<bool> {
        self.change(key, Some(serde_json::to_value(value)?), cx)
    }

    /// Removes a value and notifies observers after a successful change.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when a file-backed store can't be written. The value
    /// isn't changed then.
    pub fn remove(&mut self, key: &str, cx: &mut Context<Self>) -> io::Result<bool> {
        self.change(key, None, cx)
    }

    /// Reloads a persistent store after the platform reports an external file change.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the file can't be read or isn't a JSON object.
    pub fn reload(&mut self, cx: &mut Context<Self>) -> io::Result<bool> {
        let Some(path) = &self.path else {
            return Ok(false);
        };
        let next = read_snapshot(path)?;
        if next == self.values {
            return Ok(false);
        }
        self.values = next;
        cx.notify();
        Ok(true)
    }

    fn change(
        &mut self,
        key: &str,
        value: Option<Value>,
        cx: &mut Context<Self>,
    ) -> io::Result<bool> {
        if self.values.get(key) == value.as_ref() {
            return Ok(false);
        }
        let mut next = self.values.clone();
        match value {
            Some(value) => {
                next.insert(key.to_owned(), value);
            }
            None => {
                next.remove(key);
            }
        }
        if let Some(path) = &self.path {
            write_snapshot(path, &serde_json::to_vec(&next)?)?;
        }
        self.values = next;
        cx.notify();
        Ok(true)
    }
}

fn read_snapshot(path: &Path) -> io::Result<BTreeMap<String, Value>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(error),
    }
}

fn write_snapshot(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut lock = path.as_os_str().to_os_string();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    lock.push(format!(".{}.{stamp}.tmp", std::process::id()));
    let lock = PathBuf::from(lock);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&lock, path));
    if result.is_err() {
        let _ = fs::remove_file(&lock);
    }
    result
}

/// Origin of a preference change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreferenceChange {
    /// The app explicitly requested the change.
    Imperative,
    /// Another writer updated the shared storage.
    StorageSync,
}

type ValidateChange<T> = Box<dyn Fn(&T, PreferenceChange) -> bool>;

/// A typed, observable choice, optionally synchronized with shared storage.
pub struct Preference<T> {
    value: T,
    default: T,
    allowed: Vec<T>,
    storage: Option<(Entity<ValueStorage>, String)>,
    saved: Option<Value>,
    accept: Option<ValidateChange<T>>,
    _subscription: Option<Subscription>,
}

impl<T> std::fmt::Debug for Preference<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Preference")
            .field("storage", &self.storage)
            .field("saved", &self.saved)
            .field("_subscription", &self._subscription)
            .finish_non_exhaustive()
    }
}

impl<T: Clone + PartialEq + Serialize + DeserializeOwned + 'static> Preference<T> {
    /// Creates a preference and restores its saved value if it is allowed.
    ///
    /// Returns none if the supplied default is outside the allowed values.
    pub fn new(
        allowed: Vec<T>,
        default: T,
        storage: Option<(Entity<ValueStorage>, String)>,
        cx: &mut App,
    ) -> Option<Entity<Self>> {
        if !allowed.contains(&default) {
            return None;
        }
        Some(cx.new(|cx| {
            let subscription = storage.as_ref().map(|(storage, _)| {
                cx.observe(storage, |preference: &mut Self, _, cx| {
                    preference.restore(cx)
                })
            });
            let saved = storage
                .as_ref()
                .and_then(|(storage, key)| storage.read(cx).values.get(key).cloned());
            let value = saved
                .as_ref()
                .and_then(|saved| serde_json::from_value(saved.clone()).ok())
                .filter(|saved| allowed.contains(saved))
                .unwrap_or_else(|| default.clone());
            Self {
                value,
                default,
                allowed,
                storage,
                saved,
                accept: None,
                _subscription: subscription,
            }
        }))
    }

    /// Gets the current choice.
    pub fn get(&self) -> &T {
        &self.value
    }

    /// Provides the allowed choices in their configured order.
    pub fn values(&self) -> &[T] {
        &self.allowed
    }

    /// Installs a callback that can decline proposed changes.
    pub fn on_value_change(&mut self, accept: impl Fn(&T, PreferenceChange) -> bool + 'static) {
        self.accept = Some(Box::new(accept));
    }

    /// Publishes an allowed choice and attempts to persist it.
    /// A persistence error leaves the new choice active in memory.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the storage can't save the choice.
    pub fn set(&mut self, next: T, cx: &mut Context<Self>) -> io::Result<bool> {
        if !self.accepts(&next, PreferenceChange::Imperative) {
            return Ok(false);
        }
        let persisted = self.storage.as_ref().map_or(Ok(false), |(storage, key)| {
            storage.update(cx, |storage, cx| storage.set(key, &next, cx))
        });
        if persisted.is_ok()
            && let Some((storage, key)) = &self.storage
        {
            self.saved = storage.read(cx).values.get(key).cloned();
        }
        self.value = next;
        cx.notify();
        persisted.map(|_| true)
    }

    fn accepts(&self, next: &T, reason: PreferenceChange) -> bool {
        &self.value != next
            && self.allowed.contains(next)
            && self
                .accept
                .as_ref()
                .is_none_or(|accept| accept(next, reason))
    }

    fn restore(&mut self, cx: &mut Context<Self>) {
        let Some((storage, key)) = &self.storage else {
            return;
        };
        let saved = storage.read(cx).values.get(key);
        if self.saved.as_ref() == saved {
            return;
        }
        self.saved = saved.cloned();
        let next = saved
            .and_then(|saved| serde_json::from_value(saved.clone()).ok())
            .filter(|saved| self.allowed.contains(saved))
            .unwrap_or_else(|| self.default.clone());
        if self.accepts(&next, PreferenceChange::StorageSync) {
            self.value = next;
            cx.notify();
        }
    }
}

/// User choice for an app's color scheme.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorSchemeValue {
    /// Follow the window's system appearance.
    #[default]
    System,
    /// Use the light palette.
    Light,
    /// Use the dark palette.
    Dark,
}

/// The scheme used for rendering.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SystemColorScheme {
    /// The light palette.
    Light,
    /// The dark palette.
    Dark,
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

/// A preference followed in one GPUI window.
#[derive(Debug)]
pub struct ColorScheme {
    preference: Entity<Preference<ColorSchemeValue>>,
    system: SystemColorScheme,
    _appearance: Subscription,
    _preference: Subscription,
}

impl ColorScheme {
    /// Creates a shareable color scheme preference, possibly backed by storage.
    ///
    /// # Panics
    ///
    /// Never in practice: every scheme, including `default`, is allowed.
    pub fn preference(
        default: ColorSchemeValue,
        storage: Option<(Entity<ValueStorage>, String)>,
        cx: &mut App,
    ) -> Entity<Preference<ColorSchemeValue>> {
        use ColorSchemeValue::*;
        Preference::new(vec![System, Light, Dark], default, storage, cx)
            .expect("all schemes are allowed")
    }

    /// Watches native appearance changes and the preference in this window.
    pub fn bind(
        preference: Entity<Preference<ColorSchemeValue>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| Self {
            system: window.appearance().into(),
            _appearance: cx.observe_window_appearance(window, |scheme: &mut Self, window, cx| {
                scheme.update_appearance(window.appearance(), cx);
            }),
            _preference: cx.observe(&preference, |_, _, cx| cx.notify()),
            preference,
        })
    }

    fn update_appearance(&mut self, appearance: WindowAppearance, cx: &mut Context<Self>) {
        let next = appearance.into();
        if self.system != next {
            self.system = next;
            cx.notify();
        }
    }

    /// Returns the value, window appearance and resolved palette.
    pub fn get(&self, cx: &App) -> ColorSchemeState {
        let value = *self.preference.read(cx).get();
        let resolved = match value {
            ColorSchemeValue::System => self.system,
            ColorSchemeValue::Light => SystemColorScheme::Light,
            ColorSchemeValue::Dark => SystemColorScheme::Dark,
        };
        ColorSchemeState {
            value,
            system: self.system,
            resolved,
        }
    }

    /// Changes the color scheme preference shared by bound windows.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the storage can't save the scheme. The new
    /// scheme stays active in memory.
    pub fn set(&self, value: ColorSchemeValue, cx: &mut App) -> io::Result<bool> {
        self.preference
            .update(cx, |preference, cx| preference.set(value, cx))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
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
                scheme.update(cx, |scheme, cx| assert!(scheme.set(Light, cx).unwrap()));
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
                assert!(scheme.set(System, cx).unwrap());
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

    #[gpui::test]
    fn stored_choices_validate_and_report_their_change_origin(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let (storage, scheme) = cx.update(|cx| {
            let storage = ValueStorage::session(cx);
            storage
                .update(cx, |storage, cx| storage.set("scheme", "sepia", cx))
                .unwrap();
            let scheme =
                ColorScheme::preference(System, Some((storage.clone(), "scheme".into())), cx);
            assert_eq!(*scheme.read(cx).get(), System);
            let changes = changes.clone();
            scheme.update(cx, |scheme, _| {
                scheme.on_value_change(move |value, reason| {
                    changes.borrow_mut().push((*value, reason));
                    true
                })
            });
            (storage, scheme)
        });
        scheme.update(cx, |scheme, cx| assert!(scheme.set(Light, cx).unwrap()));
        cx.update(|cx| assert_eq!(storage.read(cx).get("scheme"), Some(Light)));
        storage
            .update(cx, |storage, cx| storage.set("scheme", Dark, cx))
            .unwrap();
        cx.update(|cx| assert_eq!(*scheme.read(cx).get(), Dark));
        storage
            .update(cx, |storage, cx| storage.set("scheme", "sepia", cx))
            .unwrap();
        cx.update(|cx| assert_eq!(*scheme.read(cx).get(), System));
        assert_eq!(
            *changes.borrow(),
            [
                (Light, PreferenceChange::Imperative),
                (Dark, PreferenceChange::StorageSync),
                (System, PreferenceChange::StorageSync),
            ]
        );
    }

    #[gpui::test]
    fn generic_preferences_reject_choices_outside_their_list(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let allowed = vec!["default".to_owned(), "dark".to_owned()];
            assert!(Preference::new(allowed.clone(), "sepia".into(), None, cx).is_none());
            let storage = ValueStorage::session(cx);
            let preference = Preference::new(
                allowed,
                "default".into(),
                Some((storage.clone(), "skin-tone".into())),
                cx,
            )
            .unwrap();
            assert_eq!(preference.read(cx).get(), "default");
            preference.update(cx, |preference, cx| {
                assert!(preference.set("dark".into(), cx).unwrap());
                assert!(!preference.set("purple".into(), cx).unwrap());
            });
            assert_eq!(preference.read(cx).get(), "dark");
            assert_eq!(
                storage.read(cx).get::<String>("skin-tone").as_deref(),
                Some("dark")
            );
        });
    }

    #[gpui::test]
    fn local_preferences_sync_between_windows_until_unmounted(cx: &mut TestAppContext) {
        use ColorSchemeValue::{Dark, Light, System};

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("gpui-scheme-{}-{stamp}.json", std::process::id()));
        let writer = cx.update(|cx| ValueStorage::local(&path, cx).unwrap());
        let left = cx.add_window(|window, cx| {
            let store = ValueStorage::local(&path, cx).unwrap();
            let preference = ColorScheme::preference(System, Some((store, "scheme".into())), cx);
            SchemeView(ColorScheme::bind(preference, window, cx))
        });
        let right = cx.add_window(|window, cx| {
            let store = ValueStorage::local(&path, cx).unwrap();
            let preference = ColorScheme::preference(System, Some((store, "scheme".into())), cx);
            SchemeView(ColorScheme::bind(preference, window, cx))
        });
        let (events, _observer, released) = right
            .update(cx, |view, _, cx| {
                let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
                let seen = events.clone();
                let observer = cx.observe(&view.0, move |_, scheme, cx| {
                    seen.borrow_mut().push(scheme.read(cx).get(cx).value);
                });
                (events, observer, view.0.downgrade())
            })
            .unwrap();

        left.update(cx, |view, _, cx| {
            assert_eq!(view.0.read(cx).get(cx).value, System);
            let scheme = view.0.clone();
            scheme.update(cx, |scheme, cx| assert!(scheme.set(Dark, cx).unwrap()));
            assert!(events.borrow().is_empty());
        })
        .unwrap();
        assert_eq!(*events.borrow(), [Dark]);
        right
            .update(cx, |view, _, cx| {
                assert_eq!(view.0.read(cx).get(cx).resolved, SystemColorScheme::Dark);
            })
            .unwrap();

        cx.update(|cx| {
            writer
                .update(cx, |s, cx| s.set("density", "compact", cx))
                .unwrap();
            ValueStorage::session(cx)
                .update(cx, |s, cx| s.set("scheme", Light, cx))
                .unwrap();
        });
        assert_eq!(*events.borrow(), [Dark]);
        writer.update(cx, |s, cx| s.remove("scheme", cx)).unwrap();
        assert_eq!(*events.borrow(), [Dark, System]);

        fs::write(&path, br#"{"scheme":"light"}"#).unwrap();
        writer.update(cx, ValueStorage::reload).unwrap();
        assert_eq!(*events.borrow(), [Dark, System, Light]);

        right
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert!(released.upgrade().is_none());
        writer
            .update(cx, |s, cx| s.set("scheme", Dark, cx))
            .unwrap();
        assert_eq!(*events.borrow(), [Dark, System, Light]);
        left.update(cx, |view, _, cx| {
            assert_eq!(view.0.read(cx).get(cx).value, Dark);
        })
        .unwrap();

        let weak_store = writer.downgrade();
        drop(writer);
        left.update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(weak_store.upgrade().is_none());
            assert!(cx.global::<LocalStores>().0.is_empty());
        });
        fs::remove_file(path).unwrap();
    }

    #[gpui::test]
    fn local_storage_reopens_and_can_reload_removals(cx: &mut TestAppContext) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("gpui-platform-{}-{time}.json", std::process::id()));
        cx.update(|cx| {
            let storage = ValueStorage::local(&path, cx).unwrap();
            storage
                .update(cx, |storage, cx| storage.set("scheme", "dark", cx))
                .unwrap();
            let reopened = ValueStorage::local(&path, cx).unwrap();
            assert_eq!(
                reopened.read(cx).get::<String>("scheme").as_deref(),
                Some("dark")
            );
            fs::write(&path, b"{}").unwrap();
            assert!(
                reopened
                    .update(cx, |storage, cx| storage.reload(cx))
                    .unwrap()
            );
            assert_eq!(reopened.read(cx).get::<String>("scheme"), None);
        });
        fs::remove_file(path).unwrap();
    }

    #[gpui::test]
    fn failed_save_keeps_the_new_preference_visible(cx: &mut TestAppContext) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("gpui-preference-{}-{stamp}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("preferences.json");
        fs::write(&path, br#"{"scheme":"light"}"#).unwrap();
        let (storage, preference) = cx.update(|cx| {
            let storage = ValueStorage::local(&path, cx).unwrap();
            let preference = ColorScheme::preference(
                ColorSchemeValue::System,
                Some((storage.clone(), "scheme".into())),
                cx,
            );
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Light);
            (storage, preference)
        });
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
        cx.update(|cx| {
            assert!(
                preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::Dark, cx))
                    .is_err()
            );
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark);
            assert_eq!(
                storage.read(cx).get::<ColorSchemeValue>("scheme"),
                Some(ColorSchemeValue::Light)
            );
        });
        fs::create_dir(&dir).unwrap();
        storage
            .update(cx, |s, cx| s.set("another-key", true, cx))
            .unwrap();
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark));
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[gpui::test]
    fn a_saved_choice_can_be_reset_before_observers_bind(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let store = ValueStorage::session(cx);
            store
                .update(cx, |s, cx| s.set("scheme", ColorSchemeValue::Dark, cx))
                .unwrap();
            let preference = ColorScheme::preference(
                ColorSchemeValue::System,
                Some((store.clone(), "scheme".into())),
                cx,
            );
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark);
            assert!(
                preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::System, cx))
                    .unwrap()
            );
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System);
            assert_eq!(
                store.read(cx).get::<ColorSchemeValue>("scheme"),
                Some(ColorSchemeValue::System)
            );
        });
    }

    #[gpui::test]
    fn removal_restores_default_and_declined_changes_do_not_persist(cx: &mut TestAppContext) {
        let (store, preference) = cx.update(|cx| {
            let store = ValueStorage::session(cx);
            let preference = ColorScheme::preference(
                ColorSchemeValue::System,
                Some((store.clone(), "scheme".into())),
                cx,
            );
            preference.update(cx, |preference, _| {
                preference.on_value_change(|scheme, _| *scheme != ColorSchemeValue::Light);
            });
            (store, preference)
        });
        cx.update(|cx| {
            assert!(
                !preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::Light, cx))
                    .unwrap()
            );
            assert!(
                preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::Dark, cx))
                    .unwrap()
            );
            assert_eq!(
                store.read(cx).get::<String>("scheme").as_deref(),
                Some("dark")
            );
        });
        cx.update(|cx| {
            store.update(cx, |s, cx| s.remove("scheme", cx)).unwrap();
        });
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System));
    }
}
