use crate::storage::ValueStorage;
use gpui::{
    App, AppContext, Context, Entity, SharedString, Subscription, Window, WindowAppearance,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::io;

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
    storage: Option<ValueStorage>,
    saved: Option<SharedString>,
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
    /// Creates a preference and restores its saved value if it is allowed.
    ///
    /// Returns none if the supplied default is outside the allowed values.
    pub fn new(
        allowed: Vec<T>,
        default: T,
        storage: Option<ValueStorage>,
        cx: &mut App,
    ) -> Option<Entity<Self>> {
        if !allowed.contains(&default) {
            return None;
        }
        Some(cx.new(|cx| {
            let subscription = storage.as_ref().map(|storage| {
                let preference: gpui::WeakEntity<Self> = cx.weak_entity();
                storage.subscribe(
                    move |_, cx| {
                        let preference = preference.clone();
                        // A write from inside `set` arrives while the preference is updating.
                        cx.defer(move |cx| {
                            let _ = preference.update(cx, |preference, cx| preference.restore(cx));
                        });
                    },
                    cx,
                )
            });
            let saved = storage.as_ref().and_then(|storage| storage.get(cx));
            let value = saved
                .as_deref()
                .and_then(decode)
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
        let mut persisted = Ok(());
        if let Some(storage) = &self.storage {
            let encoded = encode(&next);
            if encoded
                .clone()
                .is_some_and(|encoded| storage.set(encoded, cx))
            {
                self.saved = encoded;
            } else {
                persisted = Err(io::Error::other("the storage couldn't save the value"));
            }
        }
        self.value = next;
        cx.notify();
        persisted.map(|()| true)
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
        let Some(storage) = &self.storage else {
            return;
        };
        let saved = storage.get(cx);
        if self.saved == saved {
            return;
        }
        let next = saved
            .as_deref()
            .and_then(decode)
            .filter(|saved| self.allowed.contains(saved))
            .unwrap_or_else(|| self.default.clone());
        self.saved = saved;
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
        storage: Option<ValueStorage>,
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
                scheme.on_value_change(move |value, reason| {
                    changes.borrow_mut().push((*value, reason));
                    true
                })
            });
            scheme
        });
        scheme.update(cx, |scheme, cx| assert!(scheme.set(Light, cx).unwrap()));
        cx.update(|cx| assert_eq!(storage.get(cx).as_deref(), Some("light")));
        cx.update(|cx| storage.set("dark", cx));
        cx.update(|cx| assert_eq!(*scheme.read(cx).get(), Dark));
        cx.update(|cx| storage.set("sepia", cx));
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
            let storage = create_session_storage("skin-tone");
            let preference =
                Preference::new(allowed, "default".into(), Some(storage.clone()), cx).unwrap();
            assert_eq!(preference.read(cx).get(), "default");
            preference.update(cx, |preference, cx| {
                assert!(preference.set("dark".into(), cx).unwrap());
                assert!(!preference.set("purple".into(), cx).unwrap());
            });
            assert_eq!(preference.read(cx).get(), "dark");
            assert_eq!(storage.get(cx).as_deref(), Some("dark"));
        });
    }

    #[gpui::test]
    fn non_string_choices_save_as_json(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let storage = create_session_storage("columns");
            let preference = Preference::new(vec![1, 2, 3], 1, Some(storage.clone()), cx).unwrap();
            preference.update(cx, |preference, cx| assert!(preference.set(3, cx).unwrap()));
            assert_eq!(storage.get(cx).as_deref(), Some("3"));
            let reopened = Preference::new(vec![1, 2, 3], 1, Some(storage), cx).unwrap();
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
        // A folder where the file should be: the write can't replace it.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        cx.update(|cx| {
            assert!(
                preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::Dark, cx))
                    .is_err()
            );
            assert_eq!(*preference.read(cx).get(), ColorSchemeValue::Dark);
            assert_eq!(storage.get(cx).as_deref(), Some("light"));
        });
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
            assert!(
                preference
                    .update(cx, |p, cx| p.set(ColorSchemeValue::System, cx))
                    .unwrap()
            );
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
                preference.on_value_change(|scheme, _| *scheme != ColorSchemeValue::Light);
            });
            preference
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
            assert_eq!(store.get(cx).as_deref(), Some("dark"));
        });
        cx.update(|cx| {
            store.remove(cx);
        });
        cx.update(|cx| assert_eq!(*preference.read(cx).get(), ColorSchemeValue::System));
    }
}
