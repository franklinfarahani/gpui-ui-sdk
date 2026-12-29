use super::*;
use gpui::TestAppContext;

fn queue() -> Toaster {
    create_toaster(ToasterOptions {
        overlays: crate::page::create_overlays(),
        ..Default::default()
    })
}

#[gpui::test]
fn promise_keeps_the_entry_it_published_to_reentrant_subscribers(cx: &mut TestAppContext) {
    for reuse in [false, true] {
        let queue = queue();
        if reuse {
            queue.show(ToastOptions {
                id: Some("save".into()),
                ..ToastOptions::new("Previous save")
            });
        }
        let stop = queue.subscribe({
            let queue = queue.clone();
            move || {
                if queue
                    .toasts()
                    .first()
                    .is_some_and(|toast| toast.r#type == ToastType::Loading)
                {
                    queue.dismiss(Some("save"));
                    queue.show(ToastOptions {
                        id: Some("save".into()),
                        ..ToastOptions::new("New save")
                    });
                }
            }
        });

        cx.update(|cx| {
            assert_eq!(
                queue.promise(
                    Task::ready(Ok::<_, ()>(())),
                    ToastPromiseMessages {
                        loading: ToastOptions {
                            id: Some("save".into()),
                            ..ToastOptions::new("Old save")
                        },
                        success: Some(Box::new(|()| {
                            panic!("a replaced task cannot format a result")
                        })),
                        error: None,
                    },
                    cx,
                ),
                "save"
            );
        });
        stop();
        cx.run_until_parked();
        let snapshot = queue.toasts();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].id, "save");
        assert_eq!(snapshot[0].title.as_deref(), Some("New save"));
        assert_eq!(snapshot[0].r#type, ToastType::Default);
    }
}

#[test]
fn notification_visits_live_subscribers_in_registration_order() {
    let queue = queue();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let stop_second = Rc::new(RefCell::new(None::<Box<dyn Fn()>>));
    let stop_first = queue.subscribe({
        let calls = calls.clone();
        let queue = queue.clone();
        let stop_second = stop_second.clone();
        move || {
            calls.borrow_mut().push("first");
            if let Some(stop_second) = stop_second.borrow_mut().take() {
                stop_second();
                let _stop_third = queue.subscribe({
                    let calls = calls.clone();
                    move || calls.borrow_mut().push("third")
                });
            }
        }
    });
    *stop_second.borrow_mut() = Some(Box::new(queue.subscribe({
        let calls = calls.clone();
        move || calls.borrow_mut().push("second")
    })));

    queue.show("One");
    assert_eq!(*calls.borrow(), ["first", "third"]);
    stop_first();
    queue.show("Two");
    assert_eq!(*calls.borrow(), ["first", "third", "third"]);
}

#[test]
fn dismissal_removes_only_the_version_that_was_proposed() {
    let queue = queue();
    queue.show(ToastOptions {
        id: Some("save".into()),
        on_dismiss: Some(ToastDismissHandler::new({
            let queue = Rc::downgrade(&queue.0);
            move |details| {
                assert_eq!(details.reason, ToastDismissReason::Imperative);
                assert!(Toaster(queue.upgrade().unwrap()).update("save", "Updated while closing"));
            }
        })),
        ..ToastOptions::new("Saved")
    });

    let snapshot = queue.toasts();
    queue.dismiss(Some("save"));
    let current = queue.toasts();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].title.as_deref(), Some("Updated while closing"));
    assert_eq!(current[0].order, snapshot[0].order);
    assert_eq!(current[0].version, snapshot[0].version + 1);
}

#[test]
fn toaster_merges_options_and_applies_the_default_lifetime_and_priority() {
    let queue = queue();
    let first = queue.show("Saved");
    let second = queue.show(ToastOptions {
        description: Some("Just now".into()),
        duration: Some(ToastDuration::Timed(Duration::from_secs(1))),
        ..ToastOptions::new("Deleted")
    });
    let original = queue.toasts();
    let [newer, older] = original.as_slice() else {
        panic!("two messages")
    };
    assert_eq!(older.id, first);
    assert_eq!(older.title.as_deref(), Some("Saved"));
    assert_eq!(older.r#type, ToastType::Default);
    assert_eq!(older.duration, ToastDuration::Timed(Duration::from_secs(5)));
    assert_eq!(newer.id, second);
    assert_eq!(newer.title.as_deref(), Some("Deleted"));
    assert_eq!(newer.description.as_deref(), Some("Just now"));
    assert_eq!(newer.duration, ToastDuration::Timed(Duration::from_secs(1)));
    queue.error("Failed");
    queue.loading("Saving");
    queue.success("Saved");
    let snapshot = queue.toasts();
    assert_eq!(snapshot[0].r#type, ToastType::Success);
    assert_eq!(snapshot[0].priority, ToastPriority::Polite);
    assert_eq!(snapshot[0].duration, older.duration);
    assert_eq!(snapshot[1].r#type, ToastType::Loading);
    assert_eq!(snapshot[1].duration, ToastDuration::Persistent);
    assert_eq!(snapshot[2].r#type, ToastType::Error);
    assert_eq!(snapshot[2].priority, ToastPriority::Assertive);
}

#[test]
fn toaster_dismisses_by_id_or_in_snapshot_order_and_allows_reason_specific_veto() {
    let queue = queue();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let push = |title: &'static str| {
        let reasons = reasons.clone();
        queue.show(ToastOptions {
            on_dismiss: Some(ToastDismissHandler::new(move |details| {
                reasons.borrow_mut().push((title, details.reason));
                if details.reason == ToastDismissReason::Swipe {
                    details.cancel();
                }
            })),
            ..ToastOptions::new(title)
        })
    };
    let a = push("A");
    push("B");
    queue.show("C");
    queue.dismiss(Some(&a));
    assert_eq!(
        queue
            .toasts()
            .iter()
            .map(|item| item.title.as_deref())
            .collect::<Vec<_>>(),
        [Some("C"), Some("B")]
    );
    queue.dismiss(None);
    assert!(queue.toasts().is_empty());
    assert_eq!(
        *reasons.borrow(),
        [
            ("A", ToastDismissReason::Imperative),
            ("B", ToastDismissReason::Imperative)
        ]
    );
    let id = push("Unsaved");
    let internal = toaster_internals(&queue);
    assert!(!internal.close(&id, ToastDismissReason::Swipe, None, ChangeSource::Touch));
    assert_eq!(queue.toasts().len(), 1);
    assert!(internal.close(
        &id,
        ToastDismissReason::ClosePress,
        None,
        ChangeSource::Keyboard
    ));
    assert!(queue.toasts().is_empty());
}
