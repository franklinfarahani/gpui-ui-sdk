use super::*;
use gpui::{Keystroke, point, px, size};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn keys(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).into()).collect()
}

fn board(lists: &[(&str, &[&str])]) -> TransferLists {
    lists
        .iter()
        .map(|(name, items)| ((*name).into(), keys(items)))
        .collect()
}

#[test]
fn programmatic_grab_takes_only_the_key_and_never_starts_pointer_tracking() {
    let mut reorder = create_reorder(keys(&["a", "b"]), ReorderOptions::default());
    assert!(reorder.grab("b"));
    assert!(reorder.moving("b"));
    assert!(!reorder.dragging("b"));
    assert!(!reorder.focus_left_from("b"));
    assert!(reorder.move_to(0));
    assert!(reorder.drop(None));
    assert_eq!(reorder.committed(), &["b", "a"]);

    let initial = board(&[("left", &["a", "b"]), ("right", &[])]);
    let mut transfer = create_transfer(initial.clone(), TransferOptions::default());
    assert!(transfer.grab("a"));
    assert!(transfer.moving("a"));
    assert!(!transfer.dragging("a"));
    assert!(!transfer.focus_left_from("a"));
    assert!(transfer.move_to("right", 0));
    assert_eq!(
        transfer.lists(),
        &board(&[("left", &["b"]), ("right", &["a"])])
    );
    assert!(transfer.cancel());
    assert_eq!(transfer.lists(), &initial);
}

type ControlledOwner<T> = (Rc<RefCell<T>>, Box<dyn Fn() -> T>);

pub(super) fn controlled_owner<T: Clone + 'static>(initial: T) -> ControlledOwner<T> {
    let owner = Rc::new(RefCell::new(initial));
    let read = owner.clone();
    (owner, Box::new(move || read.borrow().clone()))
}

type Proposals = Rc<RefCell<Vec<(TransferLists, TransferChange)>>>;

fn record_proposals(options: &mut TransferOptions) -> Proposals {
    let proposals = Proposals::default();
    let capture = proposals.clone();
    options.set = Some(Box::new(move |lists, change| {
        capture.borrow_mut().push((lists.clone(), change.clone()));
        true
    }));
    proposals
}

fn press(transfer: &mut Transfer, item: &str, key: &'static str) {
    assert_eq!(
        transfer.keydown(
            &KeyDownEvent {
                keystroke: Keystroke::parse(key).unwrap(),
                is_held: false,
                prefer_character_input: false,
            },
            item,
            false
        ),
        MoveKeyResult::Handled
    );
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

#[gpui::test]
fn grid_navigation_reads_the_rendered_row_and_live_orientation(cx: &mut gpui::TestAppContext) {
    let kind = Rc::new(Cell::new(ReorderOrientation::Grid));
    let read = kind.clone();
    let names = ["a", "b", "c", "d", "e"];
    let mut reorder = create_reorder(
        keys(&names),
        ReorderOptions {
            orientation: Some(Box::new(move || read.get())),
            ..Default::default()
        },
    );
    let parts = crate::kernel::Parts::default();
    let handles = cx.update(|cx| names.map(|name| parts.ensure("item", &name.into(), cx)));
    let layout = |columns: usize| {
        for (i, handle) in handles.iter().enumerate() {
            handle.measure(rect(
                (i % columns) as f32 * 40.,
                (i / columns) as f32 * 40.,
                36.,
                36.,
            ));
        }
    };
    layout(3);
    // Subscription order can differ from the order of the rendered cells.
    let _leases: Vec<_> = handles
        .iter()
        .rev()
        .map(|handle| reorder.bind("item", handle.clone()))
        .collect();
    assert!(reorder.grab("a"));
    let move_key = |list: &mut Reorder, key: &'static str| {
        assert_eq!(
            list.keydown(
                &KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                "a",
                false
            ),
            MoveKeyResult::Handled
        );
    };
    move_key(&mut reorder, "down");
    assert_eq!(reorder.order(), ["b", "c", "d", "a", "e"]);
    layout(2);
    move_key(&mut reorder, "up");
    assert_eq!(reorder.order(), ["b", "a", "c", "d", "e"]);
    kind.set(ReorderOrientation::Horizontal);
    move_key(&mut reorder, "down");
    assert_eq!(reorder.order(), ["b", "a", "c", "d", "e"]);
    kind.set(ReorderOrientation::Vertical);
    move_key(&mut reorder, "down");
    assert_eq!(reorder.order(), ["b", "c", "a", "d", "e"]);
    assert!(reorder.cancel());

    assert!(reorder.grab_pointer("a"));
    let at = point(px(100.), px(0.));
    let rows = || {
        [
            ("b", rect(0., 0., 36., 36.)),
            ("c", rect(40., 0., 36., 36.)),
        ]
    };
    reorder.pointer_position(at, false, rows());
    assert_eq!(reorder.order(), names);
    kind.set(ReorderOrientation::Horizontal);
    assert!(reorder.pointer_position(at, false, rows()));
    assert_eq!(reorder.order(), ["b", "c", "a", "d", "e"]);
}

#[test]
fn pointer_midpoints_count_in_both_directions() {
    let middles = [20., 60., 100.].map(|y| rect(0., y - 10., 20., 20.));
    for (y, index) in [(70., 2), (0., 0), (60., 1)] {
        assert_eq!(
            pointer_index(
                ReorderOrientation::Vertical,
                point(px(0.), px(y)),
                false,
                middles
            ),
            index
        );
    }
    let reversed = [300., 200., 100.].map(|x| rect(x - 10., 0., 20., 20.));
    assert_eq!(
        pointer_index(
            ReorderOrientation::Horizontal,
            point(px(150.), px(0.)),
            true,
            reversed
        ),
        2
    );
}

#[test]
fn reorder_grid_pointer_counts_rows_and_commits_once() {
    let tiles = std::array::from_fn::<_, 6, _>(|i| {
        rect((i % 3) as f32 * 100., (i / 3) as f32 * 40., 100., 40.)
    });
    for (x, y, rtl, index) in [
        (10., 10., false, 0),
        (160., 10., false, 2),
        (10., 50., false, 3),
        (290., 70., false, 6),
        (0., 200., false, 6),
        (140., 10., true, 2),
    ] {
        assert_eq!(
            pointer_index(ReorderOrientation::Grid, point(px(x), px(y)), rtl, tiles),
            index
        );
    }
    let names = ["a", "b", "c", "d", "e", "f"];
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let capture = proposals.clone();
    let mut reorder = create_reorder(
        keys(&names),
        ReorderOptions {
            orientation: Some(Box::new(|| ReorderOrientation::Grid)),
            set: Some(Box::new(move |order, change| {
                capture.borrow_mut().push((order.to_vec(), change.reason));
                true
            })),
            ..Default::default()
        },
    );
    assert!(reorder.grab_pointer("a"));
    assert!(reorder.pointer_position(
        point(px(160.), px(60.)),
        false,
        names.into_iter().zip(tiles)
    ));
    assert_eq!(reorder.order(), ["b", "c", "d", "e", "a", "f"]);
    assert!(proposals.borrow().is_empty());
    assert!(reorder.drop_pointer(None));
    assert!(!reorder.drop(None));
    assert_eq!(
        *proposals.borrow(),
        [(keys(&["b", "c", "d", "e", "a", "f"]), ReorderReason::Drag)]
    );
    assert_eq!(reorder.committed(), ["b", "c", "d", "e", "a", "f"]);
}

#[test]
fn reorder_moves_group_as_one_block_in_list_order() {
    for (order, picked, group, index, expected) in [
        (
            &["a", "b", "c", "d", "e"][..],
            "b",
            &["d", "b"][..],
            0,
            &["b", "d", "a", "c", "e"][..],
        ),
        (
            &["a", "b", "c", "d", "e"][..],
            "a",
            &["a", "c"][..],
            3,
            &["b", "d", "e", "a", "c"][..],
        ),
        (
            &["a", "b", "c"][..],
            "b",
            &["b", "c"][..],
            1,
            &["a", "b", "c"][..],
        ),
    ] {
        let mut reorder = create_reorder(
            keys(order),
            ReorderOptions {
                group: Some(Box::new(move |_| keys(group))),
                ..Default::default()
            },
        );
        assert!(reorder.grab(picked));
        reorder.move_to(index);
        assert_eq!(reorder.order(), expected);
        assert_eq!(reorder.drop(None), order != expected);
        assert_eq!(reorder.committed(), expected);
    }
}

#[test]
fn reorder_pointer_drop_keeps_owner_removal() {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let capture = proposals.clone();
    let (owner, read) = controlled_owner(keys(&["a", "b", "c", "d"]));
    let mut reorder = create_reorder(
        vec![],
        ReorderOptions {
            key: Some(read),
            set: Some(Box::new(move |order, change| {
                capture.borrow_mut().push((order.to_vec(), change.reason));
                true
            })),
            ..Default::default()
        },
    );
    assert!(reorder.grab_pointer("a"));
    assert!(reorder.pointer_position(
        point(px(10.), px(65.)),
        false,
        [
            ("a", rect(0., 0., 100., 40.)),
            ("b", rect(0., 40., 100., 40.)),
            ("c", rect(0., 80., 100., 40.)),
            ("d", rect(0., 120., 100., 40.)),
        ]
    ));
    assert!(reorder.dragging("a"));
    *owner.borrow_mut() = keys(&["a", "b", "c"]);
    assert!(reorder.drop_pointer(None));
    assert_eq!(
        *proposals.borrow(),
        [(keys(&["b", "a", "c"]), ReorderReason::Drag)]
    );
}

#[test]
fn dropping_reorder_controller_leaves_unacknowledged_owner_value_alone() {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let capture = proposals.clone();
    let (owner, read) = controlled_owner(keys(&["a", "b", "c"]));
    let mut reorder = create_reorder(
        vec![],
        ReorderOptions {
            key: Some(read),
            set: Some(Box::new(move |order, _| {
                capture.borrow_mut().push(order.to_vec());
                true
            })),
            ..Default::default()
        },
    );
    assert!(reorder.grab("a"));
    assert!(reorder.move_to(2));
    assert!(reorder.drop(None));
    assert_eq!(reorder.order(), ["b", "c", "a"]);
    assert_eq!(reorder.committed(), owner.borrow().as_slice());
    assert!(reorder.pending_deadline().is_some());
    drop(reorder);
    assert_eq!(*proposals.borrow(), [keys(&["b", "c", "a"])]);
    assert_eq!(*owner.borrow(), ["a", "b", "c"]);
}

#[gpui::test]
fn transfer_keyboard_moves_within_and_across_lists_and_commits_once(cx: &mut gpui::TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let mut options = TransferOptions::default();
    let changes = record_proposals(&mut options);
    let mut transfer = create_transfer(
        board(&[("todo", &["a", "b"]), ("doing", &["c"]), ("done", &[])]),
        options,
    );
    press(&mut transfer, "a", "space");
    let draft = transfer.draft().unwrap();
    assert_eq!((&*draft.key, &*draft.from), ("a", "todo"));
    assert_eq!(draft.keys, ["a"]);
    assert!(!transfer.moving("b"));
    press(&mut transfer, "a", "down");
    assert_eq!(transfer.lists()[0].1, ["b", "a"]);
    press(&mut transfer, "a", "right");
    assert_eq!(
        *transfer.lists(),
        board(&[("todo", &["b"]), ("doing", &["c", "a"]), ("done", &[])])
    );
    press(&mut transfer, "a", "right");
    assert_eq!(transfer.lists()[2].1, ["a"]);
    assert!(changes.borrow().is_empty());
    press(&mut transfer, "a", "space");
    let expected = board(&[("todo", &["b"]), ("doing", &["c"]), ("done", &["a"])]);
    assert_eq!(*transfer.committed(), expected);
    {
        let changes = changes.borrow();
        let [(value, change)] = changes.as_slice() else {
            panic!("expected one transfer")
        };
        assert_eq!(*value, expected);
        assert_eq!(change.reason, ReorderReason::MoveKey);
        assert!(matches!(&change.event, Some(InputEvent::Key(e)) if e.keystroke.key == "space"));
        assert_eq!(
            (&*change.key, &*change.from, &*change.to, change.index),
            ("a", "todo", "done", 0)
        );
        assert_eq!(
            change.moved,
            vec![TransferOrigin {
                key: "a".into(),
                from: "todo".into()
            }]
        );
    }
    assert!(cx.update(|window, cx| transfer.r#move("b", "done", 1, window, cx)));
    assert_eq!(
        changes.borrow()[1].1.moved,
        [TransferOrigin {
            key: "b".into(),
            from: "todo".into()
        }]
    );
}

#[test]
fn transfer_checks_live_membership_before_calling_the_disabled_rule() {
    let (owner, read) = controlled_owner(board(&[("todo", &["a", "b"])]));
    let calls = Rc::new(RefCell::new(Vec::new()));
    let seen = calls.clone();
    let mut transfer = create_transfer(
        vec![],
        TransferOptions {
            key: Some(read),
            disabled: Some(Box::new(move |key| {
                seen.borrow_mut().push(key.to_owned());
                key == "b"
            })),
            ..Default::default()
        },
    );
    *owner.borrow_mut() = board(&[("todo", &["b"])]);
    assert!(!transfer.grab("a"));
    assert!(calls.borrow().is_empty());
    assert!(!transfer.grab("b"));
    assert_eq!(*calls.borrow(), ["b"]);
    assert!(transfer.draft().is_none());
}

#[test]
fn transfer_capacity_uses_current_lists_for_navigation_and_owner_rebase() {
    let (owner, read) =
        controlled_owner(board(&[("todo", &["a"]), ("doing", &["c"]), ("done", &[])]));
    let capacity = owner.clone();
    let mut options = TransferOptions {
        key: Some(read),
        accepts: Some(Box::new(move |_, name| {
            capacity
                .borrow()
                .iter()
                .any(|(list, items)| list == name && items.is_empty())
        })),
        ..Default::default()
    };
    let changes = record_proposals(&mut options);
    let mut transfer = create_transfer(vec![], options);
    press(&mut transfer, "a", "enter");
    press(&mut transfer, "a", "right");
    assert_eq!(transfer.lists()[2].1, ["a"]);
    press(&mut transfer, "a", "escape");
    assert!(transfer.draft().is_none());
    assert_eq!(transfer.committed()[0].1, ["a"]);
    assert!(changes.borrow().is_empty());

    assert!(transfer.grab("a"));
    assert!(transfer.move_to("done", 0));
    *owner.borrow_mut() = board(&[("todo", &["a"]), ("doing", &["c"]), ("done", &["z"])]);
    assert_eq!(transfer.lists()[2].1, ["z"]);
    assert!(transfer.draft().is_none());
    assert!(!transfer.drop(None));
    assert!(changes.borrow().is_empty());
}

#[test]
fn transfer_owner_changes_rebase_the_block_and_delete_its_pickup() {
    for group in [false, true] {
        let (owner, read) = controlled_owner(board(&[
            ("todo", &["a", "b"]),
            ("doing", &["c"]),
            ("done", &[]),
        ]));
        let mut options = TransferOptions {
            key: Some(read),
            group: group.then(|| Box::new(|_: &str| keys(&["a", "c"])) as Box<Group>),
            ..Default::default()
        };
        let changes = record_proposals(&mut options);
        let mut transfer = create_transfer(vec![], options);
        assert!(transfer.grab("a"));
        assert!(transfer.move_to("done", 0));
        let latest = board(&[
            ("todo", &["a", "b", "z"]),
            ("doing", &["c"]),
            ("done", &["y"]),
        ]);
        *owner.borrow_mut() = latest.clone();
        assert!(transfer.lists()[2].1.iter().any(|key| key == "y"));
        assert_eq!(*transfer.committed(), latest);
        assert!(transfer.drop(None));
        let expected = if group {
            board(&[
                ("todo", &["b", "z"]),
                ("doing", &[]),
                ("done", &["a", "c", "y"]),
            ])
        } else {
            board(&[
                ("todo", &["b", "z"]),
                ("doing", &["c"]),
                ("done", &["a", "y"]),
            ])
        };
        assert_eq!(changes.borrow()[0].0, expected);
        assert!(transfer.grab("a"));
        assert!(transfer.move_to("todo", 0));
        let mut removed = expected;
        removed[2].1.retain(|key| key != "a");
        *owner.borrow_mut() = removed.clone();
        assert_eq!(*transfer.lists(), removed);
        assert!(transfer.draft().is_none());
        assert!(!transfer.drop(None));
        assert_eq!(changes.borrow().len(), 1);
    }
}

#[gpui::test]
fn transfer_pending_drops_start_the_next_pickup_and_imperative_move(cx: &mut gpui::TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let (_, read) = controlled_owner(board(&[("todo", &["a", "b"]), ("done", &[])]));
    let mut options = TransferOptions {
        key: Some(read),
        ..Default::default()
    };
    let changes = record_proposals(&mut options);
    let mut transfer = create_transfer(vec![], options);
    press(&mut transfer, "a", "space");
    press(&mut transfer, "a", "right");
    press(&mut transfer, "a", "space");
    assert_eq!(
        *transfer.lists(),
        board(&[("todo", &["b"]), ("done", &["a"])])
    );
    assert!(!transfer.moving("a"));
    assert!(!transfer.dragging("a"));
    assert!(transfer.grab("b"));
    assert!(transfer.moving("b"));
    assert!(transfer.move_to("done", 1));
    assert!(transfer.drop(None));
    assert_eq!(
        changes.borrow()[1].0,
        board(&[("todo", &[]), ("done", &["a", "b"])])
    );
    assert!(cx.update(|window, cx| transfer.r#move("a", "todo", 0, window, cx)));
    assert_eq!(
        changes.borrow()[2].0,
        board(&[("todo", &["a"]), ("done", &["b"])])
    );
}

#[test]
fn transfer_forward_navigation_can_enter_an_explicit_order_from_outside_it() {
    let mut transfer = create_transfer(
        board(&[("todo", &["a"]), ("review", &[]), ("done", &[])]),
        TransferOptions {
            order: Some(Box::new(|| vec!["review".into(), "done".into()])),
            accepts: Some(Box::new(|_, list| list != "review")),
            ..Default::default()
        },
    );
    press(&mut transfer, "a", "space");
    press(&mut transfer, "a", "left");
    assert_eq!(transfer.lists()[0].1, ["a"]);
    press(&mut transfer, "a", "right");
    assert_eq!(transfer.lists()[2].1, ["a"]);
    assert!(transfer.drop(None));
    assert_eq!(transfer.committed()[2].1, ["a"]);
}

#[test]
fn transfer_rejects_a_group_then_loses_the_pickup_at_a_missing_destination() {
    let mut transfer = create_transfer(
        board(&[("todo", &["a", "b"])]),
        TransferOptions {
            group: Some(Box::new(|_| keys(&["b"]))),
            accepts: Some(Box::new(|key, list| list != "review" || key != "b")),
            order: Some(Box::new(|| keys(&["todo", "review", "done"]))),
            ..Default::default()
        },
    );
    press(&mut transfer, "a", "space");
    assert!(!transfer.move_to("review", 0));
    assert!(transfer.moving("b"));
    assert_eq!(*transfer.lists(), board(&[("todo", &["a", "b"])]));
    press(&mut transfer, "a", "right");
    assert!(transfer.draft().is_none());
    assert_eq!(*transfer.lists(), board(&[("todo", &["a", "b"])]));
    assert!(!transfer.drop(None));
}

#[test]
fn pointer_transfer_to_a_stale_binding_clears_the_pickup_without_committing() {
    let mut transfer = create_transfer(board(&[("todo", &["a"])]), TransferOptions::default());
    assert!(transfer.start_grab("a", true));
    assert!(transfer.place_pointer(
        point(px(150.), px(20.)),
        [
            ("todo", rect(0., 0., 100., 40.)),
            ("done", rect(120., 0., 100., 40.)),
        ],
        |_| None,
        None,
    ));
    assert!(transfer.draft().is_none());
    assert_eq!(*transfer.lists(), board(&[("todo", &["a"])]));
    assert!(!transfer.drop(None));
}

#[gpui::test]
fn imperative_transfer_can_append_a_list_and_reports_the_requested_index(
    cx: &mut gpui::TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let mut options = TransferOptions {
        accepts: Some(Box::new(|_, list| list != "review")),
        ..Default::default()
    };
    let changes = record_proposals(&mut options);
    let mut transfer = create_transfer(board(&[("todo", &["a"])]), options);
    cx.update(|window, cx| {
        assert!(!transfer.r#move("a", "review", 0, window, cx));
        assert!(transfer.r#move("a", "done", 10, window, cx));
    });
    assert_eq!(
        transfer.committed(),
        &board(&[("todo", &[]), ("done", &["a"])])
    );
    assert_eq!(changes.borrow().len(), 1);
    assert_eq!(changes.borrow()[0].1.index, 10);
    assert!(changes.borrow()[0].1.event.is_none());
}

#[test]
fn transfer_steps_wrap_pickup_move_cancel_and_commit() {
    let active = Rc::new(Cell::new(false));
    let wrapping = active.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let capture = log.clone();
    let step_log = log.clone();
    let announce_log = log.clone();
    let in_step = active.clone();
    let mut transfer = create_transfer(
        board(&[("todo", &["a", "b"]), ("done", &[])]),
        TransferOptions {
            set: Some(Box::new(move |lists, _| {
                assert!(active.get());
                assert_eq!(*lists, board(&[("todo", &["a"]), ("done", &["b"])]));
                capture.borrow_mut().push("write");
                true
            })),
            announce: Some(Box::new(move |message| {
                assert!(in_step.get());
                announce_log.borrow_mut().push(match message.r#type {
                    MovePhase::Grab => "grab",
                    MovePhase::Move => "move",
                    MovePhase::Cancel => "cancel",
                    MovePhase::Drop => "drop",
                });
            })),
            step: Some(Box::new(move |step| {
                assert!(!wrapping.replace(true));
                step_log.borrow_mut().push("enter");
                step();
                step_log.borrow_mut().push("leave");
                wrapping.set(false);
            })),
            ..Default::default()
        },
    );
    for (item, end) in [("a", "escape"), ("b", "space")] {
        press(&mut transfer, item, "space");
        press(&mut transfer, item, "right");
        press(&mut transfer, item, end);
    }
    assert_eq!(
        *log.borrow(),
        [
            "enter", "grab", "leave", "enter", "move", "leave", "enter", "cancel", "leave",
            "enter", "grab", "leave", "enter", "move", "leave", "enter", "write", "drop", "leave",
        ]
    );
    assert_eq!(
        *transfer.committed(),
        board(&[("todo", &["a"]), ("done", &["b"])])
    );
    assert!(transfer.draft().is_none());
}

#[test]
fn transfer_group_keyboard_move_reports_each_origin_in_list_order() {
    let mut options = TransferOptions {
        group: Some(Box::new(|_| keys(&["a", "e"]))),
        ..Default::default()
    };
    let changes = record_proposals(&mut options);
    let mut transfer = create_transfer(
        board(&[
            ("todo", &["a", "b", "c"]),
            ("doing", &["d", "e"]),
            ("done", &[]),
        ]),
        options,
    );
    press(&mut transfer, "e", "space");
    let draft = transfer.draft().unwrap();
    assert_eq!((&*draft.key, &*draft.from), ("e", "doing"));
    assert_eq!(draft.keys, ["a", "e"]);
    assert_eq!(
        *transfer.lists(),
        board(&[
            ("todo", &["b", "c"]),
            ("doing", &["d", "a", "e"]),
            ("done", &[])
        ])
    );
    assert!(transfer.moving("a"));
    assert!(!transfer.moving("b"));
    press(&mut transfer, "e", "up");
    assert_eq!(transfer.lists()[1].1, ["a", "e", "d"]);
    press(&mut transfer, "e", "right");
    let expected = board(&[
        ("todo", &["b", "c"]),
        ("doing", &["d"]),
        ("done", &["a", "e"]),
    ]);
    assert_eq!(*transfer.lists(), expected);
    assert!(changes.borrow().is_empty());
    press(&mut transfer, "e", "space");
    {
        let changes = changes.borrow();
        let [(value, change)] = changes.as_slice() else {
            panic!("expected one transfer")
        };
        assert_eq!(*value, expected.clone());
        assert_eq!(change.reason, ReorderReason::MoveKey);
        assert!(matches!(&change.event, Some(InputEvent::Key(e)) if e.keystroke.key == "space"));
        assert_eq!(
            (&*change.key, &*change.from, &*change.to, change.index),
            ("e", "doing", "done", 1)
        );
        assert_eq!(
            change.moved,
            vec![
                TransferOrigin {
                    key: "a".into(),
                    from: "todo".into()
                },
                TransferOrigin {
                    key: "e".into(),
                    from: "doing".into()
                }
            ]
        );
    }
    assert_eq!(*transfer.committed(), expected);
}

#[test]
fn transfer_group_checks_every_card_and_leaves_ineligible_cards_behind() {
    let options = TransferOptions {
        group: Some(Box::new(|_| keys(&["a", "b"]))),
        accepts: Some(Box::new(|key, name| key != "a" || name != "done")),
        ..Default::default()
    };
    let original = board(&[("todo", &["a", "b"]), ("done", &[]), ("later", &[])]);
    let mut transfer = create_transfer(original.clone(), options);
    press(&mut transfer, "b", "space");
    assert!(!transfer.move_to("done", 0));
    press(&mut transfer, "b", "right");
    assert_eq!(
        *transfer.lists(),
        board(&[("todo", &[]), ("done", &[]), ("later", &["a", "b"])])
    );
    press(&mut transfer, "b", "escape");
    assert_eq!(*transfer.committed(), original);

    let options = TransferOptions {
        group: Some(Box::new(|_| keys(&["a", "b", "c"]))),
        accepts: Some(Box::new(|key, name| key != "a" || name != "done")),
        disabled: Some(Box::new(|key| key == "b")),
        ..Default::default()
    };
    let original = board(&[("todo", &["a", "b"]), ("done", &["c"])]);
    let mut transfer = create_transfer(original.clone(), options);
    assert!(transfer.grab("c"));
    assert_eq!(transfer.draft().unwrap().keys, ["c"]);
    assert_eq!(*transfer.lists(), original);
}

#[gpui::test]
fn transfer_announcements_name_the_list_and_count_the_group(cx: &mut gpui::TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let messages = Rc::new(RefCell::new(Vec::new()));
    let capture = messages.clone();
    let mut transfer = create_transfer(
        board(&[("todo", &["a"]), ("doing", &["b", "c"])]),
        TransferOptions {
            group: Some(Box::new(|_| keys(&["a", "b"]))),
            announce: Some(Box::new(move |message| {
                capture.borrow_mut().push(transfer_message(&message))
            })),
            ..Default::default()
        },
    );
    assert!(transfer.grab("b"));
    assert_eq!(
        *messages.borrow(),
        ["Picked up 2 items, doing, position 2 of 3."]
    );
    let mut message = TransferMessage {
        r#type: MovePhase::Grab,
        key: "a".into(),
        label: "Write tests".into(),
        count: 3,
        position: 1,
        total: 3,
        list: "Done".into(),
    };
    assert_eq!(
        transfer_message(&message),
        "Picked up 3 items, Done, position 1 of 3."
    );
    message.r#type = MovePhase::Drop;
    message.count = 1;
    assert_eq!(
        transfer_message(&message),
        "Dropped Write tests in Done, position 1 of 3."
    );
    let mut transfer = create_transfer(
        board(&[("todo", &["a"]), ("done", &[])]),
        TransferOptions::default(),
    );
    assert!(cx.update(|window, cx| transfer.r#move("a", "done", 0, window, cx)));
    assert_eq!(
        *transfer.committed(),
        board(&[("todo", &[]), ("done", &["a"])])
    );
}

struct NativeTransferFocus {
    transfer: Transfer,
    focus: gpui::FocusHandle,
}

impl gpui::Render for NativeTransferFocus {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, ParentElement as _};
        gpui::div().children(self.transfer.lists().iter().map(|(name, cards)| {
            gpui::div()
                .id(name.clone())
                .children(cards.iter().map(|key| {
                    gpui::div()
                        .id(key.clone())
                        .track_focus(&self.focus)
                        .child(if name == "doing" {
                            "Doing card"
                        } else {
                            "Card"
                        })
                        .on_key_down(cx.listener(|this, event, window, cx| {
                            this.transfer.keydown(event, "a", false).apply(window, cx);
                            cx.notify();
                        }))
                }))
        }))
    }
}

#[gpui::test]
fn native_transfer_focus_follows_the_card_to_a_different_parent(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        NativeTransferFocus {
            transfer: create_transfer(
                board(&[("todo", &["a"]), ("doing", &[])]),
                TransferOptions::default(),
            ),
            focus,
        }
    });
    cx.simulate_keystrokes("space right");
    view.update(cx, |view, _| assert_eq!(view.transfer.lists()[1].1, ["a"]));
    cx.simulate_keystrokes("space");
    view.update(cx, |view, _| {
        assert!(view.transfer.draft().is_none());
        assert_eq!(view.transfer.committed()[1].1, ["a"]);
    });
}

#[gpui::test]
fn transfer_move_resolves_the_new_card_binding_in_the_destination(cx: &mut gpui::TestAppContext) {
    use gpui::{InteractiveElement, ParentElement, Render};

    struct Board {
        transfer: Transfer,
        card: Rc<crate::kernel::PartHandle>,
        lease: crate::kernel::Subscription,
    }

    impl Render for Board {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::div().children(self.transfer.lists().iter().map(|(name, cards)| {
                gpui::div()
                    .id(name.clone())
                    .children(cards.iter().map(|key| {
                        gpui::div()
                            .track_focus(self.card.focus())
                            .child(key.clone())
                    }))
            }))
        }
    }

    let (view, cx) = cx.add_window_view(|_, cx| {
        let transfer = create_transfer(
            board(&[("todo", &["a"]), ("done", &[])]),
            Default::default(),
        );
        let card = crate::kernel::Parts::default().ensure("item", &"a".into(), cx);
        let lease = transfer.bind_item("a", card.clone());
        Board {
            transfer,
            card,
            lease,
        }
    });
    crate::testing::settle(cx);
    view.update_in(cx, |view, window, cx| view.card.focus().focus(window, cx));
    crate::testing::settle(cx);
    view.update_in(cx, |view, window, cx| {
        assert!(view.card.focus().is_focused(window));
        assert!(view.transfer.r#move("a", "done", 0, window, cx));
        view.card = crate::kernel::Parts::default().ensure("item", &"a".into(), cx);
        view.lease = view.transfer.bind_item("a", view.card.clone());
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let view = view.read(cx);
        assert_eq!(view.transfer.committed()[1].1, ["a"]);
        assert!(view.card.focus().is_focused(window));
    });
}

struct NativeReorderDrag {
    binding: crate::drag_and_drop::DragBinding,
    focus: gpui::FocusHandle,
    clicks: Rc<Cell<usize>>,
    independent_clicks: Rc<Cell<usize>>,
}

impl gpui::Render for NativeReorderDrag {
    fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{
            InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
            Styled as _,
        };
        let clicks = self.clicks.clone();
        let independent_clicks = self.independent_clicks.clone();
        let touch_focus = self.focus.clone();
        self.binding.keyboard(
            gpui::div()
                .size_full()
                .relative()
                .track_focus(&self.focus)
                .child(self.binding.listener())
                .child(
                    gpui::div()
                        .id("independent")
                        .debug_selector(|| "independent-reorder-click".to_owned())
                        .role(gpui::Role::Button)
                        .aria_label("Independent control")
                        .absolute()
                        .left(px(125.))
                        .top_0()
                        .size(px(40.))
                        .on_click(move |_, _, _| {
                            independent_clicks.set(independent_clicks.get() + 1)
                        }),
                )
                .child(
                    self.binding
                        .handle(gpui::div().id("drag").relative().size(px(100.)))
                        .child(
                            gpui::div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .size(px(10.))
                                .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }),
                        )
                        .child(self.binding.touch_handle(move |_, window, cx| {
                            touch_focus.focus(window, cx);
                            true
                        }))
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                ),
        )
    }
}

#[gpui::test]
fn native_reorder_drag_escape_restores_order_and_consumes_only_its_release(
    cx: &mut gpui::TestAppContext,
) {
    use crate::drag_and_drop::{BindDragOptions, DRAG_THRESHOLD, DragEnd, test_drag};
    use gpui::{Modifiers, MouseButton};

    let writes = Rc::new(Cell::new(0));
    let capture = writes.clone();
    let names = ["a", "b", "c", "d"];
    let reorder = Rc::new(RefCell::new(create_reorder(
        keys(&names),
        ReorderOptions {
            set: Some(Box::new(move |_, _| {
                capture.set(capture.get() + 1);
                true
            })),
            ..Default::default()
        },
    )));
    let pick = reorder.clone();
    let moving = reorder.clone();
    let ending = reorder.clone();
    let binding = test_drag(
        BindDragOptions {
            threshold: DRAG_THRESHOLD,
            cancel_on_escape: true,
            lock: true,
            ..Default::default()
        },
        move |_, _, _| pick.borrow_mut().grab_pointer("a"),
        move |sample, _, _| {
            let rows = names
                .into_iter()
                .enumerate()
                .map(|(i, key)| (key, rect(0., i as f32 * 40., 100., 40.)));
            moving
                .borrow_mut()
                .pointer_position(gpui::point(sample.x, sample.y), false, rows);
        },
        move |end, _, _| {
            match end {
                DragEnd::Released(_, event) => ending.borrow_mut().drop_pointer(event),
                DragEnd::Canceled(..) => ending.borrow_mut().cancel(),
            };
        },
    );
    let clicks = Rc::new(Cell::new(0));
    let independent_clicks = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        NativeReorderDrag {
            binding,
            focus,
            clicks: clicks.clone(),
            independent_clicks: independent_clicks.clone(),
        }
    });
    let blocked = point(px(5.), px(5.));
    let origin = point(px(20.), px(20.));
    let destination = point(px(20.), px(105.));
    let mods = Modifiers::default();
    cx.simulate_mouse_down(blocked, MouseButton::Left, mods);
    cx.simulate_mouse_move(destination, MouseButton::Left, mods);
    assert!(reorder.borrow().draft().is_none());
    cx.simulate_mouse_up(destination, MouseButton::Left, mods);
    assert_eq!(writes.get(), 0);

    cx.simulate_mouse_down(origin, MouseButton::Left, mods);
    cx.simulate_mouse_move(destination, MouseButton::Left, mods);
    cx.update(|window, app| window.simulate_next_frame(app));
    assert!(reorder.borrow().dragging("a"));
    assert_eq!(reorder.borrow_mut().order(), ["b", "c", "a", "d"]);
    cx.simulate_keystrokes("escape");
    assert!(reorder.borrow().draft().is_none());
    assert_eq!(reorder.borrow_mut().order(), names);
    let independent = cx
        .debug_bounds("independent-reorder-click")
        .unwrap()
        .center();
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(2),
            phase,
            position: independent,
            ..Default::default()
        });
    }
    assert_eq!(independent_clicks.get(), 1);
    assert_eq!(clicks.get(), 0);
    cx.simulate_mouse_move(destination, MouseButton::Left, mods);
    cx.simulate_mouse_up(origin, MouseButton::Left, mods);
    assert_eq!(reorder.borrow_mut().order(), names);
    assert_eq!(writes.get(), 0);
    assert_eq!(clicks.get(), 0);
    assert_eq!(independent_clicks.get(), 1);
    cx.simulate_mouse_down(origin, MouseButton::Left, mods);
    cx.simulate_mouse_up(origin, MouseButton::Left, mods);
    assert_eq!(clicks.get(), 1);

    use gpui::{TouchEvent, TouchPhase};
    for (phase, position) in [
        (TouchPhase::Started, origin),
        (TouchPhase::Moved, destination),
    ] {
        cx.simulate_event(TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    }
    assert!(reorder.borrow().dragging("a"));
    cx.simulate_event(TouchEvent {
        id: gpui::TouchId(1),
        phase: TouchPhase::Cancelled,
        position: destination,
        ..Default::default()
    });
    assert!(reorder.borrow().draft().is_none());
    assert_eq!(reorder.borrow().committed(), names);
    assert_eq!(writes.get(), 0);
}

#[gpui::test]
fn native_transfer_pointer_carries_a_group_and_clears_its_preview(cx: &mut gpui::TestAppContext) {
    use crate::drag_and_drop::{
        BindDragOptions, DRAG_THRESHOLD, DragEnd, bind_drag_preview, test_drag,
    };
    use gpui::{Modifiers, MouseButton};

    let mut options = TransferOptions {
        group: Some(Box::new(|_| keys(&["a", "c"]))),
        ..Default::default()
    };
    let changes = record_proposals(&mut options);
    let transfer = Rc::new(RefCell::new(create_transfer(
        board(&[("todo", &["a", "b", "c"]), ("doing", &["d"])]),
        options,
    )));
    let preview = Rc::new(RefCell::new(None));
    let pick = transfer.clone();
    let moving = transfer.clone();
    let ending = transfer.clone();
    let tracking = preview.clone();
    let clearing = preview.clone();
    let binding = test_drag(
        BindDragOptions {
            threshold: DRAG_THRESHOLD,
            cancel_on_escape: true,
            lock: true,
            ..Default::default()
        },
        move |_, _, _| pick.borrow_mut().start_grab("a", true),
        move |sample, _, _| {
            tracking
                .borrow_mut()
                .get_or_insert_with(|| bind_drag_preview(rect(0., 0., 100., 40.), sample.origin))
                .r#move(gpui::point(sample.x, sample.y));
            moving.borrow_mut().place_pointer(
                gpui::point(sample.x, sample.y),
                [
                    ("todo", rect(0., 0., 100., 200.)),
                    ("doing", rect(120., 0., 100., 200.)),
                ],
                |key| match key {
                    "b" => Some(rect(0., 50., 100., 40.)),
                    "d" => Some(rect(120., 0., 100., 40.)),
                    _ => None,
                },
                None,
            );
        },
        move |end, _, _| {
            clearing.borrow_mut().take();
            match end {
                DragEnd::Released(_, event) => {
                    ending.borrow_mut().finish_drop(ReorderReason::Drag, event)
                }
                DragEnd::Canceled(..) => ending.borrow_mut().cancel(),
            };
        },
    );
    let (_, cx) = cx.add_window_view(|_, cx| NativeReorderDrag {
        binding,
        focus: cx.focus_handle(),
        clicks: Rc::default(),
        independent_clicks: Rc::default(),
    });
    let origin = point(px(50.), px(20.));
    let target = point(px(170.), px(60.));
    let mods = Modifiers::default();
    cx.simulate_mouse_down(origin, MouseButton::Left, mods);
    cx.simulate_mouse_move(point(px(60.), px(20.)), MouseButton::Left, mods);
    cx.update(|window, app| window.simulate_next_frame(app));
    assert!(preview.borrow().is_some());
    assert!(transfer.borrow().dragging("c"));
    assert_eq!(transfer.borrow().draft().unwrap().keys.len(), 2);
    cx.simulate_mouse_move(target, MouseButton::Left, mods);
    cx.update(|window, app| window.simulate_next_frame(app));
    assert_eq!(
        preview.borrow().as_ref().unwrap().el.unwrap().origin,
        point(px(120.), px(40.))
    );
    let expected = board(&[("todo", &["b"]), ("doing", &["d", "a", "c"])]);
    assert_eq!(*transfer.borrow_mut().lists(), expected);
    assert!(changes.borrow().is_empty());
    cx.simulate_mouse_up(target, MouseButton::Left, mods);
    assert!(preview.borrow().is_none());
    assert_eq!(*transfer.borrow().committed(), expected);
    {
        let changes = changes.borrow();
        let [(value, change)] = changes.as_slice() else {
            panic!("expected one transfer")
        };
        assert_eq!(*value, expected);
        assert_eq!(change.reason, ReorderReason::Drag);
        assert!(matches!(&change.event, Some(InputEvent::MouseUp(e)) if e.position == target));
        assert_eq!(
            (&*change.key, &*change.from, &*change.to, change.index),
            ("a", "todo", "doing", 1)
        );
        assert_eq!(
            change.moved,
            vec![
                TransferOrigin {
                    key: "a".into(),
                    from: "todo".into()
                },
                TransferOrigin {
                    key: "c".into(),
                    from: "todo".into()
                }
            ]
        );
    }
}

#[test]
fn transfer_pointer_measures_rows_after_pending_drop_expires() {
    let (_, read) = controlled_owner(board(&[("todo", &["a", "b"]), ("doing", &["c"])]));
    let mut transfer = create_transfer(
        vec![],
        TransferOptions {
            key: Some(read),
            ..Default::default()
        },
    );
    assert!(transfer.start_grab("b", true));
    assert!(transfer.move_to("doing", 0));
    assert!(transfer.drop(None));
    assert!(transfer.start_grab("a", true));
    assert_eq!(transfer.lists()[1].1, ["b", "c"]);

    transfer.deadline = Some(Instant::now());
    assert!(transfer.place_pointer(
        point(px(150.), px(30.)),
        [("doing", rect(120., 0., 100., 200.))],
        |key| match key {
            "b" => Some(rect(120., 0., 100., 40.)),
            "c" => Some(rect(120., 40., 100., 40.)),
            _ => None,
        },
        None,
    ));
    assert_eq!(
        *transfer.lists(),
        board(&[("todo", &["b"]), ("doing", &["a", "c"])])
    );
}

#[gpui::test]
fn scrolling_inside_a_list_moves_its_rows_without_crossing_into_the_next_list(
    cx: &mut gpui::TestAppContext,
) {
    use crate::drag_and_drop::{DragBinding, DragScroll, ScrollTarget};
    use gpui::{Modifiers, MouseButton, MouseDownEvent, ScrollHandle, div, prelude::*};

    struct Host(ScrollHandle, DragBinding);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div()
                .child(
                    div()
                        .id("upper")
                        .size(px(100.))
                        .overflow_y_scroll()
                        .track_scroll(&self.0)
                        .child(div().h(px(300.))),
                )
                .child(self.1.listener())
        }
    }
    let scroll = ScrollHandle::new();
    let port = scroll.clone();
    let model = Rc::new(RefCell::new(create_transfer(
        board(&[("upper", &["a", "b"]), ("lower", &[])]),
        TransferOptions {
            create_auto_scroll: DragScroll::Custom(
                Default::default(),
                Rc::new(move |_, _, _| {
                    Some(vec![ScrollTarget {
                        id: 1,
                        handle: port.clone(),
                        inset: Default::default(),
                    }])
                }),
            ),
            ..Default::default()
        },
    )));
    let _guards = cx.update(|cx| {
        let parts = crate::kernel::Parts::default();
        let part = |slot, key: &str, bounds, cx: &mut gpui::App| {
            let part = parts.ensure(slot, &key.into(), cx);
            part.measure(bounds);
            part
        };
        let transfer = model.borrow();
        [
            transfer.bind_list("upper", part("list", "upper", rect(0., 0., 100., 100.), cx)),
            transfer.bind_list(
                "lower",
                part("list", "lower", rect(0., 100., 100., 100.), cx),
            ),
            transfer.bind_item("a", part("item", "a", rect(0., 0., 100., 40.), cx)),
            transfer.bind_item("b", part("item", "b", rect(0., 86., 100., 40.), cx)),
        ]
    });
    let binding = Transfer::pointerdown(
        &model,
        &MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(50.), px(20.)),
            ..Default::default()
        },
        "a",
    )
    .unwrap();
    let (_, cx) = cx.add_window_view(|_, _| Host(scroll.clone(), binding));
    let target = point(px(50.), px(98.));
    cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(
        scroll.offset().y < px(-8.),
        "{:?}, {:?}, {:?}",
        scroll.bounds(),
        scroll.offset(),
        scroll.max_offset()
    );
    assert_eq!(
        *model.borrow_mut().lists(),
        board(&[("upper", &["b", "a"]), ("lower", &[])])
    );
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_bound_transfer_preview_keeps_its_grab_offset_through_group_relayout(
    cx: &mut gpui::TestAppContext,
) {
    use gpui::{Modifiers, MouseButton, MouseDownEvent};

    let (todo, doing, a, d, e) = cx.update(|cx| {
        let parts = crate::kernel::Parts::default();
        let part = |slot, key: &str, bounds, cx: &mut gpui::App| {
            let part = parts.ensure(slot, &key.into(), cx);
            part.measure(bounds);
            part
        };
        (
            part("list", "todo", rect(0., 0., 100., 200.), cx),
            part("list", "doing", rect(120., 0., 100., 200.), cx),
            part("item", "a", rect(0., 0., 100., 40.), cx),
            part("item", "d", rect(120., 0., 100., 40.), cx),
            part("item", "e", rect(120., 50., 100., 40.), cx),
        )
    });
    let owner = Rc::new(RefCell::new(create_transfer(
        board(&[("todo", &["a"]), ("doing", &["d", "e"])]),
        TransferOptions {
            group: Some(Box::new(|_| keys(&["a", "e"]))),
            draft: Some(Box::new({
                let e = e.clone();
                move |draft| {
                    if let Some(index) =
                        draft.and_then(|draft| draft.lists[1].1.iter().position(|key| key == "e"))
                    {
                        e.measure(rect(120., index as f32 * 50., 100., 40.));
                    }
                }
            })),
            create_auto_scroll: crate::drag_and_drop::DragScroll::Disabled,
            ..Default::default()
        },
    )));
    let _guards = {
        let transfer = owner.borrow();
        [
            transfer.bind_list("todo", todo),
            transfer.bind_list("doing", doing),
            transfer.bind_item("a", a),
            transfer.bind_item("d", d),
            transfer.bind_item("e", e.clone()),
        ]
    };
    let origin = point(px(170.), px(70.));
    let target = point(px(170.), px(80.));
    let binding = Transfer::pointerdown(
        &owner,
        &MouseDownEvent {
            button: MouseButton::Left,
            position: origin,
            ..Default::default()
        },
        "e",
    )
    .unwrap();
    let (_, cx) = cx.add_window_view(|_, cx| NativeReorderDrag {
        binding: binding.clone(),
        focus: cx.focus_handle(),
        clicks: Rc::default(),
        independent_clicks: Rc::default(),
    });
    cx.simulate_mouse_move(target, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));

    let laid_out = e.bounds().unwrap();
    assert_eq!(laid_out.top(), px(100.));
    let preview = binding.preview().unwrap();
    assert_eq!(preview.count, 2);
    assert_eq!(target - preview.el.unwrap().origin, point(px(50.), px(20.)));
    assert_eq!(
        preview.el.unwrap().origin - laid_out.origin,
        point(px(0.), px(-40.))
    );
    cx.simulate_mouse_up(target, MouseButton::Left, Modifiers::default());
    assert!(binding.preview().is_none());
    assert_eq!(
        *owner.borrow().committed(),
        board(&[("todo", &[]), ("doing", &["d", "a", "e"])])
    );
}

#[gpui::test]
fn bound_reorder_tracks_the_pointer_and_releases_preview(cx: &mut gpui::TestAppContext) {
    use gpui::{Modifiers, MouseButton, MouseDownEvent};
    let drafts = Rc::new(RefCell::new(Vec::new()));
    let published = drafts.clone();
    let steps = Rc::new(Cell::new(0));
    let step = steps.clone();
    let writes = Rc::new(RefCell::new(Vec::new()));
    let write = writes.clone();
    let owner = Rc::new(RefCell::new(create_reorder(
        keys(&["a", "b", "c"]),
        ReorderOptions {
            slot: "item",
            preview: true,
            group: Some(Box::new(|_| keys(&["a", "b"]))),
            step: Some(Box::new(move |apply| {
                step.set(step.get() + 1);
                apply();
            })),
            set: Some(Box::new(move |order, change| {
                assert!(matches!(&change.event, Some(InputEvent::MouseMove(e))
                    if e.modifiers.shift && e.position == point(px(15.), px(87.))));
                write.borrow_mut().push((order.to_vec(), change.reason));
                true
            })),
            draft: Some(Box::new(move |draft| {
                published
                    .borrow_mut()
                    .push(draft.map(|d| d.order.to_owned()))
            })),
            message: Some(Box::new(|m| format!("{} at {}", m.label, m.position))),
            ..Default::default()
        },
    )));
    let leases = cx.update(|cx| {
        let parts = crate::kernel::Parts::default();
        ["a", "b", "c"]
            .into_iter()
            .enumerate()
            .map(|(i, key)| {
                let handle = parts.ensure("item", &key.into(), cx);
                handle.measure(rect(0., i as f32 * 30., 100., 30.));
                owner.borrow().bind("item", handle)
            })
            .collect::<Vec<_>>()
    });
    let down = MouseDownEvent {
        position: point(px(15.), px(15.)),
        button: MouseButton::Left,
        ..Default::default()
    };
    let binding = Reorder::pointerdown(&owner, &down, "a", false).unwrap();
    let (_, cx) = cx.add_window_view(|_, cx| NativeReorderDrag {
        binding: binding.clone(),
        focus: cx.focus_handle(),
        clicks: Rc::default(),
        independent_clicks: Rc::default(),
    });
    let destination = point(px(15.), px(87.));
    cx.simulate_mouse_move(
        destination,
        MouseButton::Left,
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    cx.update(|window, app| window.simulate_next_frame(app));
    assert_eq!(owner.borrow_mut().order(), ["c", "a", "b"]);
    assert_eq!(binding.preview().unwrap().count, 2);
    assert_eq!(binding.preview().unwrap().el.unwrap().top(), px(72.));
    assert_eq!(owner.borrow().announcement(), Some("a at 2"));
    assert_eq!(steps.get(), 2);
    assert!(writes.borrow().is_empty());
    cx.simulate_mouse_up(destination, MouseButton::Left, Modifiers::default());
    assert!(binding.preview().is_none());
    assert_eq!(owner.borrow().committed(), ["c", "a", "b"]);
    assert_eq!(steps.get(), 3);
    assert_eq!(
        writes.borrow().as_slice(),
        &[(keys(&["c", "a", "b"]), ReorderReason::Drag)]
    );
    assert_eq!(
        drafts.borrow().as_slice(),
        [
            Some(keys(&["a", "b", "c"])),
            Some(keys(&["c", "a", "b"])),
            None
        ]
    );
    drop(leases);
    assert!(Reorder::pointerdown(&owner, &down, "a", false).is_none());
}

#[gpui::test]
fn reorder_pointerdown_replaces_a_stale_primary_press_without_committing(
    cx: &mut gpui::TestAppContext,
) {
    let initial = ["a", "b", "c", "d"];
    let writes = Rc::new(RefCell::new(Vec::new()));
    let record = writes.clone();
    let model = Rc::new(RefCell::new(create_reorder(
        keys(&initial),
        ReorderOptions {
            slot: "item",
            preview: true,
            set: Some(Box::new(move |order, _| {
                record.borrow_mut().push(order.to_vec());
                true
            })),
            ..Default::default()
        },
    )));
    check_replacement(
        cx,
        |_, part, _, _| model.borrow().bind("item", part),
        |event, key| Reorder::pointerdown(&model, event, key, false),
        || {
            model.borrow().draft().map(|draft| {
                assert!(draft.pointer);
                draft.key.to_owned()
            })
        },
        || {
            let mut model = model.borrow_mut();
            if writes.borrow().is_empty() {
                assert_eq!(model.committed(), initial);
            }
            model.order().to_owned()
        },
        &writes,
    );
    assert!(model.borrow_mut().grab("c"));
    assert!(Reorder::pointerdown(&model, &MouseDownEvent::default(), "b", false).is_none());
    assert!(model.borrow().moving("c"));
}

#[gpui::test]
fn transfer_recovers_a_missed_release_before_testing_its_draft(cx: &mut gpui::TestAppContext) {
    let writes = Rc::new(RefCell::new(Vec::new()));
    let record = writes.clone();
    let initial = ["a", "b", "c", "d"];
    let model = Rc::new(RefCell::new(create_transfer(
        board(&[("list", &initial)]),
        TransferOptions {
            set: Some(Box::new(move |lists, change| {
                assert!(matches!(&change.event, Some(InputEvent::MouseMove(_))));
                record.borrow_mut().push(lists[0].1.clone());
                true
            })),
            ..Default::default()
        },
    )));
    let _list = cx.update(|cx| {
        let list = crate::kernel::Parts::default().ensure("list", &"list".into(), cx);
        list.measure(rect(0., 0., 100., 160.));
        model.borrow().bind_list("list", list)
    });
    check_replacement(
        cx,
        |key, part, _, _| model.borrow().bind_item(key, part),
        |event, key| Transfer::pointerdown(&model, event, key),
        || {
            model.borrow().draft().map(|draft| {
                assert!(draft.pointer);
                draft.key.clone()
            })
        },
        || {
            let mut model = model.borrow_mut();
            if writes.borrow().is_empty() {
                assert_eq!(model.committed()[0].1, initial);
            }
            model.lists()[0].1.clone()
        },
        &writes,
    );
    assert!(model.borrow_mut().grab("c"));
    assert!(Transfer::pointerdown(&model, &MouseDownEvent::default(), "b").is_none());
    assert!(model.borrow().moving("c"));
}

#[gpui::test]
fn tree_recovers_a_missed_release_before_testing_its_draft(cx: &mut gpui::TestAppContext) {
    use crate::drag_and_drop::{
        TreeReorder, TreeReorderOptions, TreeReorderRow, create_tree_reorder,
    };

    let writes = Rc::new(RefCell::new(Vec::new()));
    let record = writes.clone();
    let initial = ["a", "b", "c", "d"];
    let rows = initial.map(|key| TreeReorderRow {
        key: key.to_owned(),
        depth: 0,
    });
    let model = Rc::new(RefCell::new(
        create_tree_reorder(
            rows.to_vec(),
            TreeReorderOptions::<String> {
                preview: true,
                set: Some(Box::new(move |rows, _| {
                    record
                        .borrow_mut()
                        .push(rows.iter().map(|row| row.key.clone()).collect());
                    true
                })),
                ..Default::default()
            },
        )
        .unwrap(),
    ));
    check_replacement(
        cx,
        |key, part, window, cx| TreeReorder::bind(&model, key.into(), part, window, cx),
        |event, key| TreeReorder::pointerdown(&model, event, &key.to_owned(), false),
        || {
            let tree = model.borrow();
            tree.grabbed().map(|key| {
                assert!(tree.dragging(key));
                key.clone()
            })
        },
        || {
            model
                .borrow_mut()
                .rows()
                .iter()
                .map(|row| row.key.clone())
                .collect()
        },
        &writes,
    );
    assert!(model.borrow_mut().grab(&"c".into()));
    assert!(
        TreeReorder::pointerdown(&model, &MouseDownEvent::default(), &"b".into(), false).is_none()
    );
    assert!(model.borrow().moving(&"c".into()));
}

fn check_replacement(
    cx: &mut gpui::TestAppContext,
    bind: impl Fn(
        &str,
        Rc<crate::kernel::PartHandle>,
        &mut Window,
        &mut App,
    ) -> crate::kernel::Subscription,
    pointerdown: impl Fn(&MouseDownEvent, &str) -> Option<crate::drag_and_drop::DragBinding>,
    dragged: impl Fn() -> Option<String>,
    order: impl Fn() -> Vec<String>,
    writes: &RefCell<Vec<Vec<String>>>,
) {
    use gpui::{Modifiers, MouseButton};

    let initial = ["a", "b", "c", "d"];
    let first = point(px(20.), px(20.));
    let second = point(px(80.), px(60.));
    let first_moved = point(px(20.), px(110.));
    let second_moved = point(px(80.), px(110.));
    let down = |button, position| MouseDownEvent {
        button,
        position,
        ..Default::default()
    };
    let mut leases = Vec::new();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let parts = crate::kernel::Parts::default();
        for (index, key) in initial.into_iter().enumerate() {
            let part = parts.ensure("item", &key.into(), cx);
            part.measure(rect(0., index as f32 * 40., 100., 40.));
            leases.push(bind(key, part, window, cx));
        }
        NativeReorderDrag {
            binding: pointerdown(&down(MouseButton::Left, first), "a").unwrap(),
            focus: cx.focus_handle(),
            clicks: Rc::default(),
            independent_clicks: Rc::default(),
        }
    });
    let first_binding = cx.update(|_, cx| view.read(cx).binding.clone());
    let modifiers = Modifiers::default();
    cx.simulate_mouse_move(first_moved, MouseButton::Left, modifiers);
    cx.update(|window, app| window.simulate_next_frame(app));
    assert_eq!(dragged().as_deref(), Some("a"));
    assert_eq!(order(), ["b", "c", "a", "d"]);
    assert!(pointerdown(&down(MouseButton::Left, second), "missing").is_none());
    assert!(first_binding.preview().is_some());

    assert!(pointerdown(&down(MouseButton::Right, second), "b").is_none());
    assert_eq!(dragged().as_deref(), Some("a"));

    let second_binding = pointerdown(&down(MouseButton::Left, second), "b").unwrap();
    assert_eq!(dragged(), None);
    assert_eq!(order(), initial);
    assert!(first_binding.preview().is_none());
    view.update(cx, |view, cx| {
        view.binding = second_binding;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_mouse_move(second_moved, MouseButton::Left, modifiers);
    cx.update(|window, app| window.simulate_next_frame(app));
    assert_eq!(dragged().as_deref(), Some("b"));
    assert_eq!(order(), ["a", "c", "b", "d"]);
    assert!(writes.borrow().is_empty());
    drop(first_binding);
    assert_eq!(dragged().as_deref(), Some("b"));
    cx.simulate_mouse_up(second_moved, MouseButton::Left, modifiers);
    assert_eq!(order(), ["a", "c", "b", "d"]);
    assert_eq!(dragged(), None);
    assert_eq!(writes.borrow().as_slice(), &[keys(&["a", "c", "b", "d"])]);

    let touch = |id, phase, position| gpui::TouchEvent {
        id: gpui::TouchId(id),
        phase,
        position,
        ..Default::default()
    };
    use gpui::TouchPhase;
    cx.simulate_event(touch(1, TouchPhase::Started, second));
    cx.simulate_event(touch(1, TouchPhase::Moved, first));
    assert_eq!(dragged().as_deref(), Some("b"));
    cx.simulate_event(touch(2, TouchPhase::Started, first));
    cx.simulate_event(touch(2, TouchPhase::Ended, first));
    assert!(pointerdown(&down(MouseButton::Left, first), "a").is_none());
    assert_eq!(dragged().as_deref(), Some("b"));
    cx.simulate_event(touch(1, TouchPhase::Cancelled, first));
    assert_eq!(dragged(), None);
    assert_eq!(order(), ["a", "c", "b", "d"]);
    assert_eq!(writes.borrow().len(), 1);
}

#[test]
fn owner_removal_before_drop_cannot_resurrect_the_picked_up_item() {
    let value = Rc::new(RefCell::new(keys(&["a", "b", "c"])));
    let read = value.clone();
    let mut order = create_reorder(
        vec![],
        ReorderOptions {
            key: Some(Box::new(move || read.borrow().clone())),
            set: Some(Box::new(|_, _| panic!("removed pickup must not commit"))),
            ..Default::default()
        },
    );
    assert!(order.grab_pointer("a"));
    assert!(order.move_to(2));
    value.borrow_mut().remove(0);
    assert!(!order.drop(None));
    assert_eq!(order.order(), ["b", "c"]);
    assert!(order.draft().is_none());
}

#[test]
fn explicit_transfer_order_drives_navigation_and_announcement() {
    let mut transfer = create_transfer(
        board(&[("todo", &["a"]), ("done", &[]), ("review", &[])]),
        TransferOptions {
            order: Some(Box::new(|| keys(&["todo", "review", "done"]))),
            ..Default::default()
        },
    );
    press(&mut transfer, "a", "space");
    press(&mut transfer, "a", "right");
    assert_eq!(transfer.announcement(), Some("a, review, position 1 of 1."));
    assert!(transfer.drop(None));
    assert_eq!(transfer.committed()[2].1, ["a"]);
}

#[test]
fn explicit_drop_forwards_its_event_even_during_pointer_pickup() {
    let mut model = create_reorder(
        keys(&["a", "b"]),
        ReorderOptions {
            set: Some(Box::new(|_, change| {
                assert_eq!(change.reason, ReorderReason::MoveKey);
                assert!(
                    matches!(&change.event, Some(InputEvent::Key(e)) if e.is_held && e.keystroke.key == "enter")
                );
                true
            })),
            ..Default::default()
        },
    );
    assert!(model.grab_pointer("a"));
    assert!(model.move_to(1));
    let event = KeyDownEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    };
    assert!(model.drop(Some(InputEvent::Key(event))));
}

#[test]
fn reorder_veto_keeps_an_independent_synchronous_owner_write() {
    let (owner, read) = controlled_owner(keys(&["a", "b"]));
    let mut model = create_reorder(
        vec![],
        ReorderOptions {
            key: Some(read),
            set: Some(Box::new(move |order, _| {
                owner.replace(order.to_vec());
                false
            })),
            ..Default::default()
        },
    );
    assert!(model.grab("a"));
    assert!(model.move_to(1));
    assert!(!model.drop(None));
    assert_eq!(model.committed(), ["b", "a"]);
    assert!(model.pending_deadline().is_none());
}
