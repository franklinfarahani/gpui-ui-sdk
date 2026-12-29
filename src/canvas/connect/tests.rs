use super::*;
use crate::direct_manipulation::PointerKind;
use gpui::{Keystroke, MouseButton, MouseUpEvent, point, px};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn port(key: &str, x: f64, y: f64) -> PartBounds {
    PartBounds {
        key: key.to_owned(),
        rect: Rect {
            left: x - 5.,
            top: y - 5.,
            right: x + 5.,
            bottom: y + 5.,
        },
    }
}

fn key(key: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: true,
        prefer_character_input: false,
    }
}

fn touch(id: u64, x: f64) -> Pointer {
    Pointer {
        id,
        kind: PointerKind::Touch,
        primary: id == 1,
        ..Pointer::mouse(Point { x, y: 5. }, Default::default())
    }
}

#[test]
fn confirmation_clears_the_draft_before_forwarding_details_and_announcing_success() {
    let ports = [port("source", 0., 0.), port("target", 20., 0.)];
    let published = Rc::new(RefCell::new(None));
    let reader = published.clone();
    let current = published.clone();
    let observed = published.clone();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = calls.clone();
    let speaking = Rc::new(RefCell::new(Vec::new()));
    let messages = speaking.clone();
    let mut connect = create_connect(ConnectOptions {
        draft: Some(DraftKey {
            read: Rc::new(move || reader.borrow().clone()),
            write: Rc::new(move |draft| *current.borrow_mut() = draft.cloned()),
        }),
        connect: Some(Box::new(move |from, to, details| {
            assert!(observed.borrow().is_none());
            assert_eq!((from, to), ("source", "target"));
            let stroke = details.event.map(|event| match event {
                InputEvent::Key(event) => {
                    assert!(event.is_held);
                    event.keystroke
                }
                _ => panic!("unexpected input"),
            });
            let accept = stroke.is_none();
            recorded.borrow_mut().push((details.reason, stroke));
            accept
        })),
        label: Some(Box::new(|key| key.to_uppercase())),
        message: Some(Box::new(|message, label| {
            format!("Wire: {}", connect_message(message, label))
        })),
        announce: Some(Box::new(move |text, priority| {
            assert_eq!(priority, AnnouncementPriority::Assertive);
            messages.borrow_mut().push(text);
        })),
        ..Default::default()
    });

    assert!(!connect.key_down(&key("enter"), &ports));
    assert!(connect.start("source", &ports));
    assert!(connect.key_down(&key("enter"), &ports));
    assert!(connect.active());
    assert_eq!(published.borrow().as_ref(), connect.draft().as_deref());
    assert!(connect.key_down(&key("right"), &ports));
    let space = key("space");
    assert!(connect.key_down(&space, &ports));
    assert!(!connect.active());
    assert_eq!(speaking.borrow().len(), 2);
    assert_eq!(
        speaking.borrow().as_slice(),
        [
            "Wire: Connecting from SOURCE. Arrows choose a port, Enter connects, Escape cancels.",
            "Wire: To TARGET.",
        ]
    );

    assert!(connect.start("source", &ports));
    assert!(connect.target(Some("target"), &ports));
    assert!(connect.commit(None));
    assert_eq!(
        calls.borrow().as_slice(),
        [
            (ConnectReason::ConnectKey, Some(space.keystroke)),
            (ConnectReason::ConnectKey, None)
        ]
    );
    assert_eq!(
        speaking.borrow().last().map(String::as_str),
        Some("Wire: Connected SOURCE to TARGET.")
    );
}

#[test]
fn keyboard_uses_live_eligibility_and_geometry_and_tab_cancels() {
    let mut ports = [
        port("source", 0., 0.),
        port("off-axis", 3., 10.),
        port("straight", 100., 0.),
    ];
    let allowed = Rc::new(Cell::new(true));
    let eligibility = allowed.clone();
    let spoken = Rc::new(RefCell::new(Vec::new()));
    let messages = spoken.clone();
    let mut connect = create_connect(ConnectOptions {
        can_connect: Some(Box::new(move |_, to| to != "straight" || eligibility.get())),
        connect: Some(Box::new(|_, _, _| panic!("Tab must not connect"))),
        announce: Some(Box::new(move |text, _| messages.borrow_mut().push(text))),
        ..Default::default()
    });

    assert!(!connect.start("missing", &ports));
    assert!(connect.start("source", &ports));
    assert!(connect.key_down(&key("right"), &ports));
    assert_eq!(connect.role("straight"), Some(ConnectRole::Target));
    assert!(connect.target(None, &ports));
    assert_eq!(connect.draft().unwrap().point(), Point { x: 100., y: 0. });
    allowed.set(false);
    assert!(!connect.target(Some("straight"), &ports));
    assert_eq!(connect.role("straight"), None);
    ports[1] = port("off-axis", 12., 4.);
    assert!(connect.key_down(&key("right"), &ports));
    assert_eq!(connect.draft().unwrap().point(), Point { x: 12., y: 4. });
    assert!(connect.key_down(&key("shift-tab"), &ports));
    assert!(!connect.active());
    assert_eq!(
        spoken.borrow().last().map(String::as_str),
        Some("Canceled.")
    );
}

#[test]
fn pointer_cancel_matches_the_active_pointer_and_release_uses_the_snapshot() {
    let ports = [
        port("source", 5., 5.),
        port("first", 55., 5.),
        port("second", 75., 5.),
    ];
    let radius = Rc::new(Cell::new(10.));
    let radius_read = radius.clone();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = calls.clone();
    let mut connect = create_connect(ConnectOptions {
        radius: Some(Box::new(move || radius_read.get())),
        point: Some(Box::new(|p| Point {
            x: p.x * 2.,
            y: p.y * 2.,
        })),
        connect: Some(Box::new(move |from, to, details| {
            assert!(details.event.is_none());
            recorded
                .borrow_mut()
                .push((from.to_owned(), to.to_owned(), details.reason));
            true
        })),
        announce: Some(Box::new(|text, _| {
            assert_eq!(text, "Connected source to first.");
        })),
        ..Default::default()
    });

    assert!(!connect.pointer_down(touch(2, 5.), "source", &ports));
    assert!(connect.pointer_down(touch(1, 5.), "source", &ports));
    radius.set(1.);
    connect.pointer_move(touch(2, 65.));
    assert_eq!(connect.draft().unwrap().point(), Point { x: 10., y: 10. });
    connect.pointer_move(touch(1, 65.));
    assert_eq!(connect.role("first"), Some(ConnectRole::Target));
    assert_eq!(connect.draft().unwrap().point(), Point { x: 110., y: 10. });
    assert!(!connect.pointer_cancel(touch(2, 65.)));
    assert!(connect.pointer_cancel(touch(1, 65.)));
    assert!(!connect.active());
    assert!(!connect.pointer_up(touch(1, 65.), None));
    assert!(calls.borrow().is_empty());

    assert!(connect.pointer_down(touch(1, 5.), "source", &ports));
    connect.pointer_move(touch(1, 65.));
    assert_eq!(connect.role("first"), Some(ConnectRole::Candidate));
    connect.pointer_move(touch(1, 55.));
    let release = touch(1, 75.);
    assert!(connect.pointer_up(release, None));
    assert_eq!(
        calls.borrow().as_slice(),
        [("source".into(), "first".into(), ConnectReason::Drag)]
    );
}

#[test]
fn an_empty_target_is_kept_in_the_draft_without_requesting_a_connection() {
    let ports = [port("source", 0., 0.), port("", 20., 0.)];
    let mut connect = create_connect(ConnectOptions {
        connect: Some(Box::new(|_, _, _| panic!("empty target must not connect"))),
        announce: Some(Box::new(|text, _| assert!(text.starts_with("Connecting")))),
        ..Default::default()
    });

    assert!(connect.start("source", &ports));
    assert!(connect.key_down(&key("right"), &ports));
    assert_eq!(connect.draft().unwrap().to, None);
    assert!(connect.target(Some(""), &ports));
    assert_eq!(connect.draft().unwrap().to.as_deref(), Some(""));
    assert_eq!(connect.draft().unwrap().point(), Point { x: 0., y: 0. });
    assert!(connect.key_down(&key("enter"), &ports));
    assert!(connect.active());
    assert!(!connect.commit(None));
    assert!(!connect.active());
}

#[test]
fn imperative_commit_and_keyboard_start_do_not_replace_the_pointer_source() {
    let ports = [
        port("source", 5., 5.),
        port("other", 35., 5.),
        port("target", 85., 5.),
    ];
    let mut connect = create_connect(ConnectOptions {
        connect: Some(Box::new(|from, to, _| {
            assert_eq!((from, to), ("source", "target"));
            true
        })),
        ..Default::default()
    });

    assert!(connect.pointer_down(touch(1, 5.), "source", &ports));
    connect.pointer_move(touch(1, 85.));
    assert!(connect.commit(None));
    assert!(!connect.active());
    connect.pointer_move(touch(1, 85.));
    assert_eq!(connect.draft().unwrap().from, "source");

    assert!(connect.start("other", &ports));
    assert_eq!(connect.draft().unwrap().from, "other");
    connect.pointer_move(touch(1, 85.));
    let draft = connect.draft().unwrap();
    assert_eq!(draft.from, "source");
    assert!(!draft.keyboard);
    assert!(connect.pointer_up(touch(1, 85.), None));
    connect.pointer_move(touch(1, 85.));
    assert!(!connect.active());
}

#[test]
fn live_owner_replacements_drive_roles_and_confirmation() {
    let ports = [port("source", 0., 0.), port("target", 20., 0.)];
    let owner = Rc::new(RefCell::new(None::<ConnectDraft>));
    let read = owner.clone();
    let write = owner.clone();
    let callback = owner.clone();
    let mut connect = create_connect(ConnectOptions {
        draft: Some(DraftKey {
            read: Rc::new(move || read.borrow().clone()),
            write: Rc::new(move |draft| *write.borrow_mut() = draft.cloned()),
        }),
        connect: Some(Box::new(move |from, to, _| {
            assert!(callback.borrow().is_none());
            assert_eq!((from, to), ("target", "source"));
            *callback.borrow_mut() = Some(ConnectDraft {
                from: "next".into(),
                to: None,
                x: 40.,
                y: 0.,
                keyboard: true,
            });
            false
        })),
        ..Default::default()
    });
    assert!(connect.start("source", &ports));
    *owner.borrow_mut() = Some(ConnectDraft {
        from: "target".into(),
        to: Some("source".into()),
        x: 0.,
        y: 0.,
        keyboard: true,
    });
    assert_eq!(connect.role("target"), Some(ConnectRole::Source));
    assert_eq!(connect.role("source"), Some(ConnectRole::Target));
    assert!(connect.key_down(&key("enter"), &ports));
    assert_eq!(connect.role("next"), Some(ConnectRole::Source));
    owner.borrow_mut().take();
    assert!(!connect.active());
}

#[test]
fn forwards_the_real_release_even_when_its_position_differs_from_the_target() {
    let ports = [port("source", 5., 5.), port("target", 45., 5.)];
    let release = MouseUpEvent {
        button: MouseButton::Left,
        position: point(px(90.), px(26.)),
        click_count: 2,
        ..Default::default()
    };
    let expected_position = release.position;
    let mut connect = create_connect(ConnectOptions {
        connect: Some(Box::new(move |from, to, details| {
            assert_eq!((from, to), ("source", "target"));
            assert_eq!(details.reason, ConnectReason::Drag);
            let Some(InputEvent::MouseUp(event)) = details.event else {
                panic!("missing native mouse release");
            };
            assert_eq!(event.position, expected_position);
            assert_eq!(event.click_count, 2);
            true
        })),
        ..Default::default()
    });
    let pointer = |x| Pointer::mouse(Point { x, y: 5. }, Default::default());
    assert!(connect.pointer_down(pointer(5.), "source", &ports));
    connect.pointer_move(pointer(45.));
    assert!(connect.pointer_up(Pointer::from(&release), InputEvent::MouseUp(release)));
}
