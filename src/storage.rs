//! Upstream: `storage` in `@ui-sdk/core`, `packages/core/src/foundation/storage/index.ts`.
//!
//! Upstream `createLocalStorage("color-scheme").set("dark")` is:
//!
//! ```
//! # use gpui_ui_sdk::storage::*;
//! # gpui::TestAppContext::single().update(|cx| {
//! # let folder = std::env::temp_dir().join(format!("ui-sdk-doc-{}", std::process::id()));
//! # set_storage_file(folder.join("storage.json"), cx).unwrap();
//! let saved = create_local_storage("color-scheme").set("dark", cx);
//! # assert!(saved);
//! # std::fs::remove_dir_all(folder).unwrap();
//! # });
//! ```
//!
//! Where a value is kept between visits: local storage, session storage or a
//! cookie, under an ID. Any of them can be unavailable, and then reads return
//! `None` and writes do nothing. Every storage with the same kind and ID shares
//! its listeners, so a write through one reaches the others in the app.
//!
//! Forced adaptations:
//!
//! - A GPUI app is the browser here: it renders on the user's machine, and
//!   nothing renders it on a server first. So `readsOnServer` and
//!   [`CookieStorageOptions::cookie`] keep upstream's meaning but never apply.
//! - A browser origin's `localStorage` and cookie jar → one JSON file per app,
//!   in the platform's data folder; [`set_storage_file`] (a forced addition)
//!   moves it. Rust has no per-origin store to stand in for them.
//! - `sessionStorage` → memory that lasts while the app runs: a GPUI app has
//!   no tabs.
//! - Native local subscriptions check the storage file for other processes'
//!   writes. The background check runs only while the app has local subscribers.
//!   A write also merges with the file as it is on disk.
//! - Methods take `cx`: Rust has no mutable module state without a global, and
//!   GPUI keeps it in the app.
//! - `script` and `StorageScriptOptions` → waived: GPUI renders no HTML and
//!   runs no scripts, and the first frame already reads the saved value.

use gpui::{App, Global, SharedString, Subscription, Task};
use serde::{Deserialize, Serialize};
use std::{
    cell::{OnceCell, RefCell},
    collections::{BTreeMap, HashMap},
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::OnceLock,
};
use web_time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "storage")))]
mod tests;

/// Options for [`create_cookie_storage`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CookieStorageOptions {
    /// The request's `Cookie` header, so the server reads the same value the
    /// browser will. A GPUI app never renders on a server, so it's unused.
    pub cookie: Option<SharedString>,
    /// How long the cookie lasts, in seconds. `None` is upstream's default,
    /// 31536000.
    #[doc(alias = "maxAge")]
    pub max_age: Option<u64>,
    /// The paths that send the cookie. `None` is upstream's default, `"/"`.
    pub path: Option<SharedString>,
    /// The domain that sends the cookie. Defaults to the page's host.
    pub domain: Option<SharedString>,
    /// Whether other sites' requests send the cookie. `None` is upstream's
    /// default, [`SameSite::Lax`].
    #[doc(alias = "sameSite")]
    pub same_site: Option<SameSite>,
    /// Whether only HTTPS requests send the cookie.
    pub secure: Option<bool>,
}

/// [`CookieStorageOptions::same_site`]: upstream's `"strict" | "lax" | "none"`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SameSite {
    /// Only this site's requests send the cookie.
    #[doc(alias = "strict")]
    Strict,
    /// Other sites' top-level navigations send it too.
    #[doc(alias = "lax")]
    #[default]
    Lax,
    /// Every request sends it.
    #[doc(alias = "none")]
    None,
}

/// Where a [`ValueStorage`] keeps its value: upstream's
/// `"local" | "session" | "cookie"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StorageKind {
    /// Local storage, which lasts until the value is removed.
    #[doc(alias = "local")]
    Local,
    /// Session storage, which lasts while the app runs.
    #[doc(alias = "session")]
    Session,
    /// A cookie, which lasts its `max_age`.
    #[doc(alias = "cookie")]
    Cookie,
}

/// A value kept under an ID, from [`create_local_storage`],
/// [`create_session_storage`] or [`create_cookie_storage`]. Pass one to
/// anything that saves a value, like a color scheme's `storage`.
///
/// It's a handle: clones, and other storages with the same kind and ID, read
/// and write the same value.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueStorage {
    id: SharedString,
    kind: StorageKind,
    cookie: Option<CookieStorageOptions>,
}

impl ValueStorage {
    /// The ID the value is kept under: the local or session storage key, or
    /// the cookie's name.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// Where the value is kept.
    #[must_use]
    pub fn kind(&self) -> StorageKind {
        self.kind
    }

    /// Whether the server reads the value too, so it renders right from the
    /// first render. True for cookies.
    #[must_use]
    #[doc(alias = "readsOnServer")]
    pub fn reads_on_server(&self) -> bool {
        self.kind == StorageKind::Cookie
    }

    /// Whether storage appears available. A later write can still fail.
    #[must_use]
    pub fn available(&self, cx: &App) -> bool {
        match self.kind {
            StorageKind::Session => true,
            StorageKind::Local | StorageKind::Cookie => match cx.try_global::<StorageFile>() {
                Some(file) => writable(&file.path),
                None => default_storage_file().is_some_and(|path| writable(path)),
            },
        }
    }

    /// The value kept under the ID, or `None` when nothing is, or the storage
    /// is unavailable.
    #[must_use]
    pub fn get(&self, cx: &App) -> Option<SharedString> {
        if self.kind == StorageKind::Session {
            return cx
                .try_global::<SessionArea>()
                .and_then(|area| area.0.get(&self.id).cloned());
        }
        match cx.try_global::<StorageFile>() {
            Some(file) => file.values.lookup(self.kind, &self.id),
            // Before the first write or subscription opens it, the default
            // file is read once.
            None => UNOPENED.with(|unopened| {
                unopened
                    .get_or_init(|| read_values(default_storage_file()?).ok())
                    .as_ref()?
                    .lookup(self.kind, &self.id)
            }),
        }
    }

    /// Saves a value under the ID. Returns false when writing is unavailable
    /// or fails.
    pub fn set(&self, value: impl Into<SharedString>, cx: &mut App) -> bool {
        self.save(Some(value.into()), cx)
    }

    /// Removes the value. Returns false when writing is unavailable or fails.
    pub fn remove(&self, cx: &mut App) -> bool {
        self.save(None, cx)
    }

    /// Hears the value change through another storage with the same kind and
    /// ID in the app. Local storage also hears changes to the app's file
    /// from another process. Dropping the subscription stops it.
    pub fn subscribe(
        &self,
        listener: impl FnMut(Option<SharedString>, &mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        if self.kind != StorageKind::Session {
            open_storage_file(cx);
        }
        let registry = cx.default_global::<Listeners>().0.clone();
        let key = (self.kind, self.id.clone());
        let entry: Rc<RefCell<Listener>> = Rc::new(RefCell::new(Box::new(listener)));
        registry
            .borrow_mut()
            .entries
            .entry(key.clone())
            .or_default()
            .push(entry.clone());
        if self.kind == StorageKind::Local {
            start_watching(cx);
        }
        let registry = Rc::downgrade(&registry);
        let entry = Rc::downgrade(&entry);
        Subscription::new(move || remove_listener(&registry, &key, &entry))
    }

    fn save(&self, value: Option<SharedString>, cx: &mut App) -> bool {
        let written = match self.kind {
            StorageKind::Session => {
                let area = &mut cx.default_global::<SessionArea>().0;
                match &value {
                    Some(value) => area.insert(self.id.clone(), value.clone()),
                    None => area.remove(&self.id),
                };
                true
            }
            StorageKind::Local | StorageKind::Cookie => {
                let Some(file) = open_storage_file(cx) else {
                    return false;
                };
                let before = file.values.clone();
                let id = self.id.to_string();
                let kind = self.kind;
                let max_age = self
                    .cookie
                    .as_ref()
                    .and_then(|options| options.max_age)
                    .unwrap_or(31_536_000);
                let written = file.write(|values| match (kind, &value) {
                    (StorageKind::Local, Some(value)) => {
                        values.local.insert(id, value.to_string());
                    }
                    (StorageKind::Local, None) => {
                        values.local.remove(&id);
                    }
                    (_, Some(value)) if max_age > 0 => {
                        let expires = now().saturating_add(max_age);
                        let value = value.to_string();
                        values.cookie.insert(id, SavedCookie { value, expires });
                    }
                    _ => {
                        values.cookie.remove(&id);
                    }
                });
                let Some(after) = written else {
                    return false;
                };
                // The write took in what another process saved: tell its listeners too.
                let others = before.changed(&after);
                let path = file.path.clone();
                cx.global_mut::<StorageFile>().replace_values(after);
                notify(self.kind, &self.id, value, cx);
                for (kind, id, value) in others {
                    if kind != self.kind || id != self.id {
                        notify_file_value(&path, kind, &id, value, cx);
                    }
                }
                return true;
            }
        };
        if written {
            notify(self.kind, &self.id, value, cx);
        }
        written
    }
}

fn notify(kind: StorageKind, id: &SharedString, value: Option<SharedString>, cx: &mut App) {
    notify_while(kind, id, value, |_| true, cx);
}

fn notify_file_value(
    path: &Path,
    kind: StorageKind,
    id: &SharedString,
    value: Option<SharedString>,
    cx: &mut App,
) {
    notify_while(
        kind,
        id,
        value.clone(),
        |cx| {
            cx.try_global::<StorageFile>().is_some_and(|file| {
                file.path.as_path() == path && file.values.lookup(kind, id) == value
            })
        },
        cx,
    );
}

fn notify_while(
    kind: StorageKind,
    id: &SharedString,
    value: Option<SharedString>,
    current: impl Fn(&App) -> bool,
    cx: &mut App,
) {
    let Some(registry) = cx.try_global::<Listeners>().map(|it| it.0.clone()) else {
        return;
    };
    let key = (kind, id.clone());
    let listeners = registry
        .borrow()
        .entries
        .get(&key)
        .cloned()
        .unwrap_or_default();
    for listener in listeners {
        if !current(cx) {
            break;
        }
        let subscribed = registry
            .borrow()
            .entries
            .get(&key)
            .is_some_and(|entries| entries.iter().any(|entry| Rc::ptr_eq(entry, &listener)));
        if subscribed && let Ok(mut listener) = listener.try_borrow_mut() {
            listener(value.clone(), cx);
        }
    }
}

/// A value kept in local storage under `id`, which lasts until it's removed
/// and reaches every window of the app. The server can't read it.
///
/// It's kept in the app's storage file: see [`set_storage_file`].
///
/// # Panics
///
/// When `id` is empty, where upstream throws.
#[doc(alias = "createLocalStorage")]
#[must_use]
pub fn create_local_storage(id: impl Into<SharedString>) -> ValueStorage {
    storage(StorageKind::Local, id.into(), None)
}

/// A value kept in session storage under `id`, which lasts while the app
/// runs. The server can't read it.
///
/// # Panics
///
/// When `id` is empty, where upstream throws.
#[doc(alias = "createSessionStorage")]
#[must_use]
pub fn create_session_storage(id: impl Into<SharedString>) -> ValueStorage {
    storage(StorageKind::Session, id.into(), None)
}

/// A value kept in a cookie named `id`, which the server reads from the
/// request's `Cookie` header, so the value renders right from the first
/// render.
///
/// It's kept in the app's storage file: see [`set_storage_file`].
///
/// # Panics
///
/// When `id` is empty, where upstream throws.
#[doc(alias = "createCookieStorage")]
#[must_use]
pub fn create_cookie_storage(
    id: impl Into<SharedString>,
    options: CookieStorageOptions,
) -> ValueStorage {
    storage(StorageKind::Cookie, id.into(), Some(options))
}

/// Keeps local storage and cookies in the JSON file at `path`, as a browser
/// keeps them in its profile, and reads what the file holds. A file that
/// doesn't exist yet starts empty, and its folders are made on the first
/// write. Storages that were already made use it from then on.
///
/// Without it, the file is `storage.json` in a folder named after the
/// executable, in the platform's data folder: `$XDG_DATA_HOME` or
/// `~/.local/share` on Linux, `~/Library/Application Support` on macOS,
/// `%APPDATA%` on Windows. Where there's none, as on the web, local storage
/// and cookies are unavailable.
///
/// # Errors
///
/// Returns an I/O error when the path can't be resolved, the file can't be
/// read, or it isn't a storage file. Storage stays as it was then.
pub fn set_storage_file(path: impl Into<PathBuf>, cx: &mut App) -> io::Result<()> {
    let path = std::path::absolute(path.into())?;
    let values = read_values(&path)?;
    cx.set_global(StorageFile::new(path, values));
    start_watching(cx);
    Ok(())
}

pub(crate) fn storage(
    kind: StorageKind,
    id: SharedString,
    cookie: Option<CookieStorageOptions>,
) -> ValueStorage {
    assert!(
        !id.is_empty(),
        "A storage needs an ID, like create_local_storage(\"color-scheme\")."
    );
    ValueStorage { id, kind, cookie }
}

type Listener = Box<dyn FnMut(Option<SharedString>, &mut App)>;
type Entries = HashMap<(StorageKind, SharedString), Vec<Rc<RefCell<Listener>>>>;

#[derive(Default)]
struct Registry {
    entries: Entries,
    watcher: Option<Task<()>>,
}

#[derive(Default)]
struct Listeners(Rc<RefCell<Registry>>);

impl Global for Listeners {}

fn remove_listener(
    registry: &Weak<RefCell<Registry>>,
    key: &(StorageKind, SharedString),
    entry: &Weak<RefCell<Listener>>,
) {
    let Some(registry) = registry.upgrade() else {
        return;
    };
    let mut registry = registry.borrow_mut();
    if let Some(listeners) = registry.entries.get_mut(key) {
        listeners.retain(|listener| !std::ptr::eq(Rc::as_ptr(listener), entry.as_ptr()));
        if listeners.is_empty() {
            registry.entries.remove(key);
        }
    }
    if key.0 == StorageKind::Local && !registry.has_local_listeners() {
        registry.watcher = None;
    }
}

impl Registry {
    fn has_local_listeners(&self) -> bool {
        self.entries
            .keys()
            .any(|(kind, _)| *kind == StorageKind::Local)
    }
}

const STORAGE_POLL_INTERVAL: Duration = Duration::from_millis(250);

fn start_watching(cx: &mut App) {
    let Some(registry) = cx
        .try_global::<Listeners>()
        .map(|listeners| listeners.0.clone())
    else {
        return;
    };
    if cx.try_global::<StorageFile>().is_none() {
        return;
    }
    let mut registry = registry.borrow_mut();
    if registry.watcher.is_some() || !registry.has_local_listeners() {
        return;
    }
    registry.watcher = Some(cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        loop {
            executor.timer(STORAGE_POLL_INTERVAL).await;
            let Some((path, revision)) = cx.update(|cx| {
                cx.try_global::<StorageFile>()
                    .map(|file| (file.path.clone(), file.revision.clone()))
            }) else {
                break;
            };
            let values = executor.spawn(async move { read_values(&path) }).await;
            if let Ok(values) = values {
                cx.update(|cx| apply_external_values(&revision, values, cx));
            }
        }
    }));
}

fn apply_external_values(revision: &Rc<()>, values: SavedValues, cx: &mut App) {
    let Some(file) = cx.try_global::<StorageFile>() else {
        return;
    };
    // Discard reads that raced a local write or a change of storage file.
    if !Rc::ptr_eq(revision, &file.revision) || file.values.local == values.local {
        return;
    }
    let Some(registry) = cx.try_global::<Listeners>() else {
        return;
    };
    let changes: Vec<_> = registry
        .0
        .borrow()
        .entries
        .keys()
        .filter(|(kind, _)| *kind == StorageKind::Local)
        .filter_map(|(_, id)| {
            let value = values.lookup(StorageKind::Local, id);
            (file.values.lookup(StorageKind::Local, id) != value).then(|| (id.clone(), value))
        })
        .collect();
    let path = file.path.clone();
    let file = cx.global_mut::<StorageFile>();
    file.values.local = values.local;
    file.revision = Rc::new(());
    for (id, value) in changes {
        notify_file_value(&path, StorageKind::Local, &id, value, cx);
    }
}

#[derive(Default)]
struct SessionArea(HashMap<SharedString, SharedString>);

impl Global for SessionArea {}

struct StorageFile {
    path: PathBuf,
    values: SavedValues,
    revision: Rc<()>,
}

impl Global for StorageFile {}

// Unknown fields fail, so a file that isn't a storage file is never overwritten.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedValues {
    #[serde(default)]
    local: BTreeMap<String, String>,
    #[serde(default)]
    cookie: BTreeMap<String, SavedCookie>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCookie {
    value: String,
    expires: u64,
}

// The app's storage file, opened at its default place on first use.
fn open_storage_file(cx: &mut App) -> Option<&StorageFile> {
    if cx.try_global::<StorageFile>().is_none() {
        let path = default_storage_file()?.clone();
        let values = read_values(&path).ok()?;
        cx.set_global(StorageFile::new(path, values));
        start_watching(cx);
    }
    cx.try_global::<StorageFile>()
}

thread_local! {
    // What the default file held when first read, for `get` before it's opened.
    static UNOPENED: OnceCell<Option<SavedValues>> = const { OnceCell::new() };
}

// The per-app stand-in for a browser origin's storage.
fn default_storage_file() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(find_default_storage_file).as_ref()
}

fn find_default_storage_file() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?.file_stem()?.to_owned();
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let data = if cfg!(target_os = "windows") {
        absolute("APPDATA")?
    } else if cfg!(target_os = "macos") {
        absolute("HOME")?.join("Library/Application Support")
    } else {
        absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))?
    };
    Some(data.join(app).join("storage.json"))
}

// Whether the file, or the nearest folder it would be made in, takes writes.
fn writable(path: &Path) -> bool {
    if let Ok(metadata) = fs::metadata(path) {
        return metadata.is_file() && !metadata.permissions().readonly();
    }
    path.ancestors()
        .skip(1)
        .find_map(|folder| fs::metadata(folder).ok())
        .is_some_and(|folder| folder.is_dir() && !folder.permissions().readonly())
}

impl SavedValues {
    fn lookup(&self, kind: StorageKind, id: &str) -> Option<SharedString> {
        match kind {
            StorageKind::Local => self.local.get(id).map(|value| value.as_str().into()),
            _ => self
                .cookie
                .get(id)
                .filter(|cookie| cookie.expires > now())
                .map(|cookie| cookie.value.as_str().into()),
        }
    }

    // Every key whose value differs in `after`, with its value there.
    fn changed(&self, after: &Self) -> Vec<(StorageKind, SharedString, Option<SharedString>)> {
        let mut changed = Vec::new();
        for kind in [StorageKind::Local, StorageKind::Cookie] {
            let ids: std::collections::BTreeSet<&String> = match kind {
                StorageKind::Local => self.local.keys().chain(after.local.keys()).collect(),
                _ => self.cookie.keys().chain(after.cookie.keys()).collect(),
            };
            for id in ids {
                let value = after.lookup(kind, id);
                if self.lookup(kind, id) != value {
                    changed.push((kind, SharedString::new(id.as_str()), value));
                }
            }
        }
        changed
    }
}

impl StorageFile {
    fn new(path: PathBuf, values: SavedValues) -> Self {
        Self {
            path,
            values,
            revision: Rc::new(()),
        }
    }

    fn replace_values(&mut self, values: SavedValues) {
        self.values = values;
        self.revision = Rc::new(());
    }

    // Applies `change` to the file as it is on disk, so another process's
    // values stay, and returns what it wrote.
    fn write(&self, change: impl FnOnce(&mut SavedValues)) -> Option<SavedValues> {
        let mut values = read_values(&self.path).ok()?;
        change(&mut values);
        let now = now();
        values.cookie.retain(|_, cookie| cookie.expires > now);
        let bytes = serde_json::to_vec(&values).ok()?;
        if let Some(folder) = self.path.parent() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            // Private to the user, as a browser profile is.
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(folder).ok()?;
        }
        write_atomically(&self.path, &bytes).ok()?;
        Some(values)
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn read_values(path: &Path) -> io::Result<SavedValues> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(SavedValues::default())
        }
        Err(error) => Err(error),
    }
}

fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_os_string();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    temporary.push(format!(".{}.{stamp}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temporary)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
