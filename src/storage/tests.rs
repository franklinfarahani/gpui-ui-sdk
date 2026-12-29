// Mapped from upstream `test/storage.test.ts`. Native local storage observes
// changes to the backing file, and cookies store their values in JSON.
use super::*;
use gpui::TestAppContext;
use std::{cell::RefCell, rc::Rc};

fn file(cx: &mut App) -> (PathBuf, impl Drop + use<>) {
    struct Remove(PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ui-sdk-storage-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("storage.json");
    set_storage_file(&path, cx).unwrap();
    (path, Remove(dir))
}

#[test]
#[should_panic(expected = "needs an ID")]
fn needs_an_id() {
    let _ = create_local_storage("");
}

#[gpui::test]
fn keeps_reads_and_removes_a_value_in_local_storage(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        let storage = create_local_storage("color-scheme");
        assert!(storage.available(cx));
        assert_eq!(storage.get(cx), None);
        assert!(storage.set("dark", cx));
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("\"color-scheme\":\"dark\"")
        );
        assert_eq!(
            create_local_storage("color-scheme").get(cx).as_deref(),
            Some("dark")
        );
        assert!(storage.remove(cx));
        assert_eq!(storage.get(cx), None);
    });
}

#[gpui::test]
fn local_and_session_storage_keep_separate_values(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (_path, _remove) = file(cx);
        create_local_storage("color-scheme").set("dark", cx);
        assert_eq!(create_session_storage("color-scheme").get(cx), None);
        create_session_storage("color-scheme").set("light", cx);
        assert_eq!(
            create_session_storage("color-scheme").get(cx).as_deref(),
            Some("light")
        );
        assert_eq!(
            create_local_storage("color-scheme").get(cx).as_deref(),
            Some("dark")
        );
    });
}

#[gpui::test]
fn storages_with_the_same_id_hear_each_others_writes_and_others_dont(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (_path, _remove) = file(cx);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let other = Rc::new(RefCell::new(Vec::new()));
        let push = |list: &Rc<RefCell<Vec<Option<SharedString>>>>| {
            let list = list.clone();
            move |value, _: &mut App| list.borrow_mut().push(value)
        };
        let _a = create_local_storage("color-scheme").subscribe(push(&heard), cx);
        let _b = create_local_storage("density").subscribe(push(&other), cx);
        let _c = create_session_storage("color-scheme").subscribe(push(&other), cx);
        let writer = create_local_storage("color-scheme");
        writer.set("dark", cx);
        writer.remove(cx);
        assert_eq!(*heard.borrow(), [Some("dark".into()), None]);
        assert!(other.borrow().is_empty());
    });
}

#[gpui::test]
fn a_dropped_subscription_stops_hearing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let heard = Rc::new(RefCell::new(0));
        let count = heard.clone();
        let storage = create_session_storage("density");
        let subscription = storage.subscribe(move |_, _| *count.borrow_mut() += 1, cx);
        storage.set("compact", cx);
        drop(subscription);
        storage.set("comfortable", cx);
        assert_eq!(*heard.borrow(), 1);
    });
}

#[gpui::test]
fn a_blocked_storage_reads_none_and_writes_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        // Under a regular file, where no folder can be made.
        let (path, _remove) = file(cx);
        fs::write(&path, b"{}").unwrap();
        set_storage_file(path.join("storage.json"), cx).unwrap();
        let storage = create_local_storage("color-scheme");
        assert!(!storage.available(cx));
        assert_eq!(storage.get(cx), None);
        assert!(!storage.set("dark", cx));
        let cookie = create_cookie_storage("color-scheme", CookieStorageOptions::default());
        assert!(!cookie.available(cx));
        assert!(!cookie.set("dark", cx));
    });
}

#[test]
fn the_default_file_is_per_app_in_the_data_folder() {
    let path = default_storage_file().unwrap();
    let app = std::env::current_exe().unwrap();
    assert!(path.is_absolute());
    assert!(path.ends_with(Path::new(app.file_stem().unwrap()).join("storage.json")));
}

#[gpui::test]
fn a_write_makes_the_files_folders(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        let nested = path.with_file_name("profile").join("storage.json");
        set_storage_file(&nested, cx).unwrap();
        let storage = create_local_storage("color-scheme");
        assert!(storage.available(cx));
        assert!(storage.set("dark", cx));
        assert!(nested.is_file());
    });
}

#[gpui::test]
fn a_failed_write_reports_false_and_keeps_the_value(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        let storage = create_local_storage("color-scheme");
        assert!(storage.set("dark", cx));
        let heard = Rc::new(RefCell::new(0));
        let count = heard.clone();
        let _subscription = storage.subscribe(move |_, _| *count.borrow_mut() += 1, cx);
        // A directory where the file should be: the rename can't replace it.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(!storage.set("light", cx));
        assert_eq!(storage.get(cx).as_deref(), Some("dark"));
        assert_eq!(*heard.borrow(), 0);
    });
}

#[gpui::test]
fn keeps_a_value_in_a_cookie_and_removes_it(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (_path, _remove) = file(cx);
        let storage = create_cookie_storage("color-scheme", CookieStorageOptions::default());
        assert!(storage.reads_on_server());
        assert!(storage.available(cx));
        assert!(storage.set("dark; or not", cx));
        let again = create_cookie_storage("color-scheme", CookieStorageOptions::default());
        assert_eq!(again.get(cx).as_deref(), Some("dark; or not"));
        storage.remove(cx);
        assert_eq!(storage.get(cx), None);
    });
}

#[gpui::test]
fn a_cookie_with_no_max_age_left_is_gone(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (_path, _remove) = file(cx);
        let options = CookieStorageOptions {
            max_age: Some(0),
            ..Default::default()
        };
        let storage = create_cookie_storage("color-scheme", options);
        assert!(storage.set("dark", cx));
        assert_eq!(storage.get(cx), None);
    });
}

#[gpui::test]
fn a_write_keeps_what_another_process_saved(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        create_local_storage("color-scheme").set("dark", cx);
        let mut on_disk: SavedValues = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        on_disk.local.insert("density".into(), "compact".into());
        fs::write(&path, serde_json::to_vec(&on_disk).unwrap()).unwrap();
        assert!(create_local_storage("color-scheme").set("light", cx));
        assert_eq!(
            create_local_storage("density").get(cx).as_deref(),
            Some("compact")
        );
    });
}

#[gpui::test]
fn the_file_carries_values_to_the_next_run(cx: &mut TestAppContext) {
    let path = cx.update(|cx| {
        let (path, remove) = file(cx);
        create_local_storage("color-scheme").set("dark", cx);
        std::mem::forget(remove);
        path
    });
    let next = TestAppContext::single();
    next.update(|cx| {
        set_storage_file(&path, cx).unwrap();
        assert_eq!(
            create_local_storage("color-scheme").get(cx).as_deref(),
            Some("dark")
        );
    });
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[cfg(unix)]
#[gpui::test]
fn the_file_and_its_new_folders_are_private(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        let nested = path.with_file_name("profile").join("storage.json");
        set_storage_file(&nested, cx).unwrap();
        assert!(create_local_storage("color-scheme").set("dark", cx));
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&nested), 0o600);
        assert_eq!(mode(nested.parent().unwrap()), 0o700);
    });
}

#[gpui::test]
fn a_file_that_isnt_a_storage_file_is_refused_and_left_alone(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        let other = path.with_file_name("preferences.json");
        fs::write(&other, br#"{"scheme":"dark"}"#).unwrap();
        assert!(set_storage_file(&other, cx).is_err());
        assert!(create_local_storage("density").set("compact", cx));
        assert_eq!(fs::read(&other).unwrap(), br#"{"scheme":"dark"}"#);
    });
}

#[gpui::test]
fn a_write_tells_listeners_what_another_process_changed(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _remove) = file(cx);
        create_local_storage("color-scheme").set("dark", cx);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let list = heard.clone();
        let _subscription = create_local_storage("color-scheme")
            .subscribe(move |value, _| list.borrow_mut().push(value), cx);
        let mut on_disk: SavedValues = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        on_disk.local.insert("color-scheme".into(), "light".into());
        fs::write(&path, serde_json::to_vec(&on_disk).unwrap()).unwrap();
        assert!(create_local_storage("density").set("compact", cx));
        assert_eq!(*heard.borrow(), [Some("light".into())]);
        assert!(create_local_storage("density").set("cozy", cx));
        assert_eq!(heard.borrow().len(), 1);
    });
}

#[gpui::test]
fn a_reentrant_write_supersedes_an_external_value_imported_during_save(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _guard) = file(cx);
        let density = create_local_storage("density");
        let scheme = create_local_storage("color-scheme");
        let heard = Rc::new(RefCell::new(Vec::new()));
        let _observe = scheme.subscribe(
            {
                let heard = heard.clone();
                move |value, _| heard.borrow_mut().push(value)
            },
            cx,
        );
        let _correct = density.subscribe(
            {
                let scheme = scheme.clone();
                move |_, cx| {
                    assert_eq!(scheme.get(cx).as_deref(), Some("external"));
                    assert!(scheme.set("corrected", cx));
                }
            },
            cx,
        );
        fs::write(&path, br#"{"local":{"color-scheme":"external"}}"#).unwrap();
        assert!(density.set("compact", cx));
        assert_eq!(scheme.get(cx).as_deref(), Some("corrected"));
        assert_eq!(
            read_values(&path)
                .unwrap()
                .lookup(scheme.kind(), &scheme.id),
            Some("corrected".into())
        );
        assert_eq!(*heard.borrow(), [Some("corrected".into())]);
    });
}

#[gpui::test]
fn local_subscription_hears_an_external_file_write_and_removal(cx: &mut TestAppContext) {
    let wanted = create_local_storage("color-scheme");
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (path, _guard, subscription, other, _session) = cx.update(|cx| {
        let (path, guard) = file(cx);
        let subscription = wanted.subscribe(
            {
                let heard = heard.clone();
                let wanted = wanted.clone();
                move |value, cx| {
                    assert_eq!(wanted.get(cx), value);
                    heard.borrow_mut().push(value);
                }
            },
            cx,
        );
        let other =
            create_local_storage("density").subscribe(|_, _| panic!("another key changed"), cx);
        let session = create_session_storage("color-scheme")
            .subscribe(|_, _| panic!("session storage heard a file write"), cx);
        (path, guard, subscription, other, session)
    });
    cx.run_until_parked();
    fs::write(
        &path,
        br#"{"local":{"color-scheme":"light","unwatched":"a"}}"#,
    )
    .unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("light".into())]);
    fs::write(&path, b"invalid JSON").unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("light".into())]);

    fs::write(&path, br#"{"local":{"unwatched":"b"}}"#).unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("light".into()), None]);

    drop(subscription);
    fs::write(&path, br#"{"local":{"color-scheme":"dark"}}"#).unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("light".into()), None]);
    drop(other);
    cx.update(|cx| assert!(cx.global::<Listeners>().0.borrow().watcher.is_none()));
    fs::write(&path, br#"{"local":{"color-scheme":"light"}}"#).unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(wanted.get(cx).as_deref(), Some("dark")));
}

#[gpui::test]
fn a_reentrant_write_supersedes_the_external_value_for_remaining_listeners(
    cx: &mut TestAppContext,
) {
    let wanted = create_local_storage("color-scheme");
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (path, _guard, _correct, _observe) = cx.update(|cx| {
        let (path, guard) = file(cx);
        let correct = wanted.subscribe(
            {
                let wanted = wanted.clone();
                move |value, cx| {
                    assert_eq!(value.as_deref(), Some("external"));
                    assert!(wanted.set("corrected", cx));
                }
            },
            cx,
        );
        let observe = wanted.subscribe(
            {
                let heard = heard.clone();
                move |value, _| heard.borrow_mut().push(value)
            },
            cx,
        );
        (path, guard, correct, observe)
    });
    cx.run_until_parked();
    fs::write(&path, br#"{"local":{"color-scheme":"external"}}"#).unwrap();
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("corrected".into())]);
    cx.executor().advance_clock(STORAGE_POLL_INTERVAL);
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [Some("corrected".into())]);
}

#[gpui::test]
fn local_storage_recovers_after_its_path_accepts_writes_again(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let (path, _guard) = file(cx);
        let storage = create_local_storage("color-scheme");
        assert!(storage.set("dark", cx));
        let backup = path.with_extension("bak");
        fs::rename(&path, &backup).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(!storage.available(cx));
        assert!(!storage.set("light", cx));
        assert_eq!(storage.get(cx).as_deref(), Some("dark"));
        fs::remove_dir(&path).unwrap();
        fs::rename(backup, &path).unwrap();
        assert!(storage.available(cx));
        assert!(storage.set("light", cx));
        let same_id = create_local_storage("color-scheme");
        assert_eq!(same_id.get(cx).as_deref(), Some("light"));
    });
}
