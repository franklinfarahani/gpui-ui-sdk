use std::{cell::RefCell, rc::Rc};

use gpui::{Bounds, Keystroke, Modifiers, TestAppContext, point, size};

use super::*;

fn span(id: &str, track: &str, start: f64, end: f64) -> Span {
    Span {
        id: id.to_owned().into(),
        track: track.to_owned().into(),
        start,
        end,
        data: (),
    }
}

fn tracks() -> Vec<SpanTrack> {
    ["first", "second"]
        .into_iter()
        .enumerate()
        .map(|(index, id)| SpanTrack {
            id: id.into(),
            bounds: Bounds::new(
                point(px(index as f32 * 100.), px(0.)),
                size(px(100.), px(100.)),
            ),
        })
        .collect()
}

#[test]
fn packs_transitive_intersections_and_ignores_touching_edges() {
    let spans = vec![
        span("a", "first", 0., 20.),
        span("b", "first", 10., 30.),
        span("c", "first", 20., 40.),
        span("d", "first", 40., 50.),
        span("e", "second", 10., 40.),
    ];
    let lanes = stack_spans(&spans);
    let lane = |id: &str| lanes.get(id).copied().unwrap();
    assert_eq!(lane("c"), SpanLane { lane: 0, lanes: 2 });
    assert_eq!(lane("b"), SpanLane { lane: 1, lanes: 2 });
    assert_eq!(lane("d"), SpanLane { lane: 0, lanes: 1 });
    assert_eq!(lane("e"), SpanLane { lane: 0, lanes: 1 });
    assert!(is_span_free(&spans, &span("d", "first", 40., 50.)));
    assert!(!is_span_free(&spans, &span("d", "first", 39., 50.)));
}

#[test]
fn drag_keeps_preview_separate_and_reconciles_owner_updates() {
    let a = span("a", "first", 20., 40.);
    let b = span("b", "first", 60., 80.);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    let options = SpansOptions {
        step: 10.,
        overlap: false,
        set: Some(Box::new(move |spans, change| {
            observed.borrow_mut().push((spans.to_vec(), change.clone()));
            SpanCommit::Apply
        })),
        ..SpansOptions::default()
    };
    let mut editor = create_spans(vec![a.clone()], options);
    let tracks = tracks();
    let origin = point(px(50.), px(23.));
    assert!(editor.span_pointer_down(&tracks, "a", None, origin));
    assert!(!editor.pointer_move(&tracks, point(px(51.), px(24.))));
    assert!(editor.draft().is_none());
    assert!(editor.pointer_move(&tracks, point(px(150.), px(64.))));
    assert_eq!(editor.spans(), &[span("a", "second", 60., 80.)]);
    assert_eq!(editor.value(), std::slice::from_ref(&a));
    assert!(changes.borrow().is_empty());
    editor.set_value(vec![a, b.clone()]);
    assert!(editor.pointer_up());
    assert_eq!(editor.value(), &[span("a", "second", 60., 80.), b]);
    assert_eq!(
        *changes.borrow(),
        [(
            editor.value().to_vec(),
            SpanChange {
                reason: SpansReason::Drag,
                input: Some(SpanInput::Pointer(point(px(150.), px(64.)))),
                id: "a".into(),
                action: SpanAction::Move,
            },
        )]
    );
    assert_eq!(
        editor.take_announcement().as_deref(),
        Some("second, 60 to 80.")
    );
}

#[test]
fn keyboard_limits_resize_and_moves_tracks() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    let mut editor = create_spans(
        vec![span("a", "first", 20., 40.), span("b", "first", 50., 70.)],
        SpansOptions {
            step: 10.,
            overlap: false,
            min_size: Some(20.),
            set: Some(Box::new(move |spans, change| {
                observed.borrow_mut().push((spans.to_vec(), change.clone()));
                SpanCommit::Apply
            })),
            ..SpansOptions::default()
        },
    );
    let tracks = ["first".into(), "second".into()];
    for (key, expected, count) in [
        ("shift-up", span("a", "first", 20., 40.), 0),
        ("down", span("a", "first", 30., 50.), 1),
        ("down", span("a", "first", 30., 50.), 1),
        ("right", span("a", "second", 30., 50.), 2),
        ("shift-down", span("a", "second", 30., 60.), 3),
    ] {
        assert!(editor.keydown("a", &tracks, &Keystroke::parse(key).unwrap()));
        assert_eq!(editor.value()[0], expected);
        assert_eq!(changes.borrow().len(), count);
    }
    {
        let changes = changes.borrow();
        assert_eq!(
            changes[1].1,
            SpanChange {
                reason: SpansReason::MoveKey,
                input: Some(SpanInput::Key(Keystroke::parse("right").unwrap())),
                id: "a".into(),
                action: SpanAction::Move,
            },
        );
        assert_eq!(changes[2].1.action, SpanAction::Resize);
    }
    assert!(editor.keydown("a", &tracks, &Keystroke::parse("delete").unwrap()));
    assert_eq!(
        editor.take_announcement().as_deref(),
        Some("Deleted second, 30 to 60.")
    );
    assert_eq!(editor.value().len(), 1);
}

#[test]
fn draw_and_rejected_or_canceled_resize() {
    let draws = Rc::new(RefCell::new(Vec::new()));
    let observed = draws.clone();
    let options = SpansOptions {
        step: 10.,
        size: Some(30.),
        create: Some(Box::new(|span| {
            Some(Span {
                id: "new".into(),
                ..span
            })
        })),
        set: Some(Box::new(move |spans, change| {
            if change.action == SpanAction::Resize {
                SpanCommit::Reject
            } else {
                observed.borrow_mut().push((spans.to_vec(), change.clone()));
                SpanCommit::Apply
            }
        })),
        ..SpansOptions::default()
    };
    let mut editor = create_spans(Vec::new(), options);
    let tracks = tracks();
    let origin = point(px(50.), px(63.));
    assert!(editor.track_pointer_down(&tracks, "first", origin));
    assert!(editor.pointer_move(&tracks, point(px(50.), px(33.))));
    assert_eq!(editor.spans(), [span("new", "first", 30., 70.)]);
    assert!(draws.borrow().is_empty());
    assert!(editor.pointer_up());
    assert_eq!(editor.value()[0], span("new", "first", 30., 70.));
    assert_eq!(draws.borrow()[0].1.action, SpanAction::Draw);
    assert_eq!(
        editor.take_announcement().as_deref(),
        Some("Added first, 30 to 70.")
    );

    for cancel in [true, false] {
        assert!(editor.span_pointer_down(&tracks, "new", Some(SpanEdge::End), origin));
        assert!(editor.pointer_move(&tracks, point(px(50.), px(89.))));
        assert_eq!(editor.spans()[0].end, 90.);
        if cancel {
            assert!(editor.cancel());
            assert_eq!(
                editor.take_announcement().as_deref(),
                Some("Put back first, 30 to 70.")
            );
        } else {
            assert!(!editor.pointer_up());
            assert!(editor.take_announcement().is_none());
        }
        assert_eq!(editor.spans()[0].end, 70.);
    }

    let click = point(px(150.), px(25.));
    assert!(editor.track_pointer_down(&tracks, "second", click));
    assert!(editor.cancel());
    assert_eq!(draws.borrow().len(), 1);
    assert!(editor.take_announcement().is_none());
    assert!(editor.track_pointer_down(&tracks, "second", click));
    assert!(editor.pointer_up());
    assert_eq!(editor.value(), [span("new", "second", 20., 50.)]);
    assert_eq!(draws.borrow().len(), 2);
    assert_eq!(draws.borrow()[1].1.input, Some(SpanInput::Pointer(click)));
}

#[test]
fn pending_drop_is_the_base_for_the_next_drag() {
    let owner = span("a", "first", 20., 40.);
    let mut editor = create_spans(
        vec![owner.clone()],
        SpansOptions {
            set: Some(Box::new(|_, _| SpanCommit::Pending)),
            ..SpansOptions::default()
        },
    );
    let tracks = tracks();
    editor.span_pointer_down(&tracks, "a", None, point(px(50.), px(25.)));
    editor.pointer_move(&tracks, point(px(150.), px(35.)));
    editor.pointer_up();
    let first = editor.spans().to_vec();
    assert_eq!(editor.action("a"), None);
    assert_eq!(editor.value()[0], owner);
    editor.span_pointer_down(&tracks, "a", None, point(px(150.), px(35.)));
    editor.pointer_move(&tracks, point(px(50.), px(45.)));
    editor.pointer_up();
    editor.set_value(first);
    assert_eq!(editor.spans()[0], span("a", "first", 40., 60.));
    assert!(editor.expire_pending(editor.pending_deadline().unwrap()));
    assert_eq!(editor.spans()[0], span("a", "second", 30., 50.));
}

#[gpui::test]
fn feed_uses_current_stop_and_exposes_positions(cx: &mut TestAppContext) {
    let (timeline, cx) = cx.add_window_view(|_, cx| {
        let mut current = TimelineItem::new("b", "In progress");
        current.status = Some(TimelineStatus::Current);
        Timeline::new(
            vec![
                TimelineItem::new("a", "First"),
                current,
                TimelineItem::new("c", "Last"),
            ],
            TimelineOptions {
                feed: true,
                busy: true,
                ..TimelineOptions::default()
            },
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| timeline.read(cx).focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("pagedown pagedown");
    cx.update(|window, cx| {
        assert_eq!(timeline.read(cx).stop.as_deref(), Some("c"));
        let tree = window.debug_a11y_tree_json().unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert_eq!(snapshot["frame"]["tab_stop_count"], 1, "{tree}");
        let nodes = snapshot["nodes"].as_object().unwrap();
        assert!(nodes.values().any(|node| node["aria"]["role"] == "Feed"));
        for (index, label) in ["First", "In progress", "Last"].into_iter().enumerate() {
            let article = nodes
                .values()
                .find(|node| node["aria"]["role"] == "Article" && node["aria"]["label"] == label)
                .unwrap_or_else(|| panic!("missing article {label}: {tree}"));
            assert_eq!(article["aria"]["position_in_set"], index + 1);
            assert_eq!(article["aria"]["size_of_set"], 3);
        }
    });
    cx.simulate_keystrokes("down");
    assert_eq!(
        timeline
            .read_with(cx, |timeline, _| timeline.stop.clone())
            .as_deref(),
        Some("a")
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_pointer_draws_previews_cancels_and_commits(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        SpanEditor::new(
            create_spans(
                Vec::<Span>::new(),
                SpansOptions {
                    step: 10.,
                    create: Some(Box::new(|span| {
                        Some(Span {
                            id: "new".into(),
                            ..span
                        })
                    })),
                    ..SpansOptions::default()
                },
            ),
            vec![SpanTrackItem {
                id: "first".into(),
                label: "First track".into(),
            }],
            cx,
        )
        .with_track_size(px(100.), px(100.))
    });
    let track = cx.debug_bounds("span-track-0").unwrap();
    let start = point(track.center().x, track.top() + px(20.));
    let end = point(start.x, start.y + px(40.));
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
    assert!(view.read_with(cx, |view, _| view.editor().draft().is_some()));
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
    assert!(view.read_with(cx, |view, _| view.editor().spans().is_empty()));
    cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().value().to_vec()),
        [span("new", "first", 20., 60.)]
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_drag_resizes_and_preserves_keyboard_focus_across_tracks(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let track_items = tracks()
            .into_iter()
            .map(|track| SpanTrackItem {
                label: track.id.clone(),
                id: track.id,
            })
            .collect();
        SpanEditor::new(
            create_spans(
                vec![span("a", "first", 20., 50.)],
                SpansOptions {
                    step: 10.,
                    create: Some(Box::new(|draft| {
                        Some(Span {
                            id: "drawn".into(),
                            ..draft
                        })
                    })),
                    ..SpansOptions::default()
                },
            ),
            track_items,
            cx,
        )
        .with_track_size(px(100.), px(100.))
    });
    let first = cx.debug_bounds("span-track-0").unwrap();
    let second = cx.debug_bounds("span-track-1").unwrap();
    let modifiers = Modifiers::default();
    let handle = point(first.center().x, first.top() + px(47.));
    let end = point(handle.x, handle.y + px(24.));
    cx.simulate_mouse_down(handle, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().value().to_vec()),
        [span("a", "first", 20., 70.)]
    );

    cx.simulate_accessibility_activation();
    let handle = point(first.center().x, first.top() + px(67.));
    let farther = point(handle.x, handle.y + px(20.));
    cx.simulate_mouse_down(handle, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(farther, MouseButton::Left, modifiers);
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().action("a")),
        Some(SpanAction::Resize)
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(farther, MouseButton::Left, modifiers);
    assert!(view.read_with(cx, |view, _| view.editor().draft().is_none()));
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().value().to_vec()),
        [span("a", "first", 20., 70.)]
    );
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["role"] == "Status" && node["aria"]["label"] == "Put back first, 20 to 70."
        }));
    });

    let from = point(first.center().x, first.top() + px(40.));
    let to = point(second.center().x, second.top() + px(50.));
    cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
    cx.simulate_mouse_move(to, MouseButton::Left, modifiers);
    cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
    cx.simulate_keystrokes("shift-down");
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().value().to_vec()),
        [span("a", "second", 30., 90.)]
    );
}

#[test]
fn owner_updates_invalidate_a_conflicting_or_deleted_drag() {
    for owner_removes_span in [false, true] {
        let original = span("a", "first", 20., 40.);
        let blocking = span("b", "second", 50., 80.);
        let mut editor = create_spans(
            vec![original.clone()],
            SpansOptions {
                overlap: false,
                set: Some(Box::new(|_, _| panic!("invalidated drag committed"))),
                ..SpansOptions::default()
            },
        );
        let tracks = tracks();
        assert!(editor.span_pointer_down(&tracks, "a", None, point(px(50.), px(25.))));
        assert!(editor.pointer_move(&tracks, point(px(150.), px(60.))));
        assert_eq!(editor.spans(), &[span("a", "second", 55., 75.)]);
        let owner = if owner_removes_span {
            vec![blocking]
        } else {
            vec![original, blocking]
        };
        editor.set_value(owner.clone());
        assert!(editor.draft().is_none());
        assert!(!editor.pointer_up());
        assert_eq!(editor.value(), owner);
    }
}

#[test]
fn span_style_normalizes_duration_and_lane() {
    let editor = create_spans(
        Vec::<Span>::new(),
        SpansOptions {
            min: 20.,
            max: 180.,
            ..SpansOptions::default()
        },
    );
    let interval = span("a", "first", 80., 100.);
    let style = editor.span_style(&interval, Some(SpanLane { lane: 1, lanes: 4 }));
    assert_eq!((style.start, style.size), (0.375, 0.125));
    assert_eq!((style.across, style.breadth), (0.25, 0.25));
}

#[gpui::test]
fn timeline_updates_preferred_stop_until_an_item_gets_focus(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        Timeline::new(
            vec![TimelineItem::new("a", "First")],
            TimelineOptions::default(),
            cx,
        )
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            assert_eq!(view.stop.as_deref(), Some("a"));
            let first = TimelineItem::new("a", "First");
            let mut current = TimelineItem::new("b", "Second");
            current.status = Some(TimelineStatus::Current);
            view.set_items(vec![first.clone(), current.clone()], cx);
            assert_eq!(view.stop.as_deref(), Some("b"));
            assert!(view.focus(Some("a"), window, cx));
            view.set_items(vec![first, current], cx);
            assert_eq!(view.stop.as_deref(), Some("a"));
        });
    });
}

#[test]
fn expiring_a_pending_drop_preserves_the_active_drag() {
    let mut editor = create_spans(
        vec![span("a", "first", 20., 40.)],
        SpansOptions {
            set: Some(Box::new(|_, _| SpanCommit::Pending)),
            ..SpansOptions::default()
        },
    );
    let tracks = tracks();
    let start = point(px(50.), px(25.));
    let dropped = point(px(150.), px(35.));
    let next = point(px(50.), px(45.));
    assert!(editor.span_pointer_down(&tracks, "a", None, start));
    assert!(editor.pointer_move(&tracks, dropped));
    assert!(editor.pointer_up());
    let deadline = editor.pending_deadline().unwrap();
    assert!(editor.span_pointer_down(&tracks, "a", None, dropped));
    assert!(editor.pointer_move(&tracks, next));
    assert!(editor.expire_pending(deadline));
    assert_eq!(editor.action("a"), Some(SpanAction::Move));
    assert_eq!(editor.spans(), [span("a", "first", 40., 60.)]);
    assert!(editor.pointer_up());
    assert_eq!(editor.spans(), [span("a", "first", 40., 60.)]);
    assert_eq!(editor.value(), [span("a", "first", 20., 40.)]);
}

#[gpui::test]
fn timeline_item_exposes_its_title_time_and_description(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, cx| {
        let mut item = TimelineItem::new("a", "Build finished");
        item.time = Some("12:40".into());
        item.description = Some("All steps passed".into());
        Timeline::new(vec![item], TimelineOptions::default(), cx)
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = snapshot["nodes"].as_object().unwrap();
        assert!(nodes.values().any(|node| node["aria"]["role"] == "List"));
        let item = nodes
            .values()
            .find(|node| node["aria"]["role"] == "ListItem")
            .unwrap_or_else(|| panic!("missing list item: {tree}"));
        assert_eq!(item["aria"]["label"], "Build finished");
        assert_eq!(item["aria"]["description"], "12:40, All steps passed");
    });
}

#[test]
fn timeline_feed_busy_follows_options() {
    let mut options = TimelineOptions {
        feed: true,
        ..TimelineOptions::default()
    };
    let mut node = gpui::accesskit::Node::new(gpui::accesskit::Role::Feed);
    for busy in [false, true, false] {
        options.busy = busy;
        options.apply_busy(&mut node);
        assert_eq!(node.is_busy(), busy);
    }
}

#[test]
fn timeline_list_ignores_busy() {
    let options = TimelineOptions {
        busy: true,
        ..TimelineOptions::default()
    };
    let mut node = gpui::accesskit::Node::new(gpui::accesskit::Role::List);
    options.apply_busy(&mut node);
    assert!(!node.is_busy());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_touch_draw_previews_then_commits_last_move(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchId, TouchPhase};

    let commits = Rc::new(RefCell::new(Vec::new()));
    let observed = commits.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        SpanEditor::new(
            create_spans(
                Vec::<Span>::new(),
                SpansOptions {
                    step: 10.,
                    size: Some(20.),
                    create: Some(Box::new(|span| {
                        Some(Span {
                            id: "new".into(),
                            ..span
                        })
                    })),
                    set: Some(Box::new(move |spans, change| {
                        observed.borrow_mut().push((spans.to_vec(), change.clone()));
                        SpanCommit::Apply
                    })),
                    ..SpansOptions::default()
                },
            ),
            vec![SpanTrackItem {
                id: "first".into(),
                label: "First".into(),
            }],
            cx,
        )
        .with_track_size(px(100.), px(100.))
    });
    let track = cx.debug_bounds("span-track-0").unwrap();
    let start = point(track.center().x, track.top() + px(63.));
    let reverse = start - point(px(0.), px(30.));
    let end = start + point(px(0.), px(15.));
    let send = |cx: &mut gpui::VisualTestContext, phase, position| {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    };
    send(cx, TouchPhase::Started, start);
    send(cx, TouchPhase::Moved, reverse);
    view.read_with(cx, |view, _| {
        assert_eq!(view.editor().spans(), [span("new", "first", 30., 70.)]);
        assert!(view.editor().value().is_empty());
    });
    assert!(commits.borrow().is_empty());
    send(cx, TouchPhase::Moved, end);
    send(cx, TouchPhase::Ended, end + point(px(0.), px(10.)));
    assert_eq!(commits.borrow().len(), 1);
    assert_eq!(commits.borrow()[0].0, [span("new", "first", 60., 80.)]);
    assert_eq!(commits.borrow()[0].1.action, SpanAction::Draw);
    assert_eq!(commits.borrow()[0].1.input, Some(SpanInput::Pointer(end)));

    let tap = start - point(px(0.), px(43.));
    send(cx, TouchPhase::Started, tap);
    send(cx, TouchPhase::Cancelled, tap);
    assert_eq!(commits.borrow().len(), 1);
    send(cx, TouchPhase::Started, tap);
    send(cx, TouchPhase::Ended, tap);
    assert_eq!(commits.borrow().len(), 2);
    assert_eq!(commits.borrow()[1].0, [span("new", "first", 20., 40.)]);
}

#[gpui::test]
#[cfg(debug_assertions)]
fn native_touch_span_takeover_is_silent_and_resize_commits(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchId, TouchPhase};

    let commits = Rc::new(RefCell::new(Vec::new()));
    let observed = commits.clone();
    let (view, cx) = cx.add_window_view(|_, cx| {
        SpanEditor::new(
            create_spans(
                vec![span("a", "first", 20., 50.)],
                SpansOptions {
                    step: 10.,
                    set: Some(Box::new(move |spans, change| {
                        observed.borrow_mut().push((spans.to_vec(), change.clone()));
                        SpanCommit::Apply
                    })),
                    ..SpansOptions::default()
                },
            ),
            vec![SpanTrackItem {
                id: "first".into(),
                label: "First".into(),
            }],
            cx,
        )
        .with_track_size(px(100.), px(100.))
    });
    let announcements = Rc::new(RefCell::new(Vec::new()));
    let heard = announcements.clone();
    let _subscription = cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &SpanAnnounced, _| {
            heard.borrow_mut().push(event.0.clone())
        })
    });
    let track = cx.debug_bounds("span-track-0").unwrap();
    let body = point(track.center().x, track.top() + px(35.));
    let edge = point(body.x, track.top() + px(47.));
    let end = point(body.x, track.top() + px(80.));
    let send = |cx: &mut gpui::VisualTestContext, phase, position| {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    };
    send(cx, TouchPhase::Started, body);
    send(cx, TouchPhase::Cancelled, body);
    assert!(commits.borrow().is_empty());
    assert!(announcements.borrow().is_empty());
    assert!(view.read_with(cx, |view, _| view.editor().draft().is_none()));

    send(cx, TouchPhase::Started, body);
    send(cx, TouchPhase::Moved, end);
    send(cx, TouchPhase::Cancelled, end);
    assert!(commits.borrow().is_empty());
    assert_eq!(
        announcements.borrow().as_slice(),
        ["Put back first, 20 to 50."]
    );
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().value().to_vec()),
        [span("a", "first", 20., 50.)]
    );

    send(cx, TouchPhase::Started, edge);
    send(cx, TouchPhase::Moved, end);
    assert!(commits.borrow().is_empty());
    assert_eq!(
        view.read_with(cx, |view, _| view.editor().action("a")),
        Some(SpanAction::Resize)
    );
    send(cx, TouchPhase::Ended, end);
    assert_eq!(commits.borrow().len(), 1);
    assert_eq!(commits.borrow()[0].0, [span("a", "first", 20., 80.)]);
    assert_eq!(commits.borrow()[0].1.action, SpanAction::Resize);
}

#[gpui::test]
fn feed_page_navigation_respects_a_child_that_prevents_default(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let child = cx.focus_handle();
        Timeline::new(
            vec![
                TimelineItem::new("a", "First"),
                TimelineItem::new("b", "Second"),
            ],
            TimelineOptions {
                feed: true,
                ..TimelineOptions::default()
            },
            cx,
        )
        .with_renderer(Rc::new(move |item, _, _, _| {
            div()
                .when(item.value.as_ref() == "a", |body| {
                    body.track_focus(&child).on_mouse_down(MouseButton::Left, {
                        let child = child.clone();
                        move |_, window, cx| {
                            child.focus(window, cx);
                            cx.stop_propagation();
                        }
                    })
                })
                .on_key_down(|event, window, _| {
                    if event.keystroke.key == "pagedown" {
                        window.prevent_default();
                    }
                })
                .size(px(50.))
                .into_any_element()
        }))
    });
    cx.simulate_mouse_down(
        point(px(10.), px(10.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|window, cx| {
        let row = view.read(cx).focus_handle(cx);
        assert!(row.contains_focused(window, cx));
        assert!(!row.is_focused(window));
    });
    cx.simulate_keystrokes("pagedown");
    assert_eq!(
        view.read_with(cx, |view, _| view.stop.clone()).as_deref(),
        Some("a")
    );
    cx.update(|window, cx| view.update(cx, |view, cx| view.focus(Some("b"), window, cx)));
    cx.simulate_keystrokes("pageup");
    assert_eq!(
        view.read_with(cx, |view, _| view.stop.clone()).as_deref(),
        Some("a")
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn timeline_default_list_is_vertical_with_a_single_initial_tab_stop(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        Timeline::new(
            vec![
                TimelineItem::new("a", "First"),
                TimelineItem::new("b", "Second"),
            ],
            TimelineOptions::default(),
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, cx| {
        assert_eq!(view.read(cx).stop.as_deref(), Some("a"));
        let tree = window.debug_a11y_tree_json().unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert_eq!(snapshot["frame"]["tab_stop_count"], 1, "{tree}");
        let nodes = snapshot["nodes"].as_object().unwrap();
        assert!(
            nodes.values().any(|node| {
                node["aria"]["role"] == "List" && node["aria"]["orientation"] == "Vertical"
            }),
            "{tree}"
        );
        for label in ["First", "Second"] {
            let item = nodes
                .values()
                .find(|node| node["aria"]["role"] == "ListItem" && node["aria"]["label"] == label)
                .unwrap_or_else(|| panic!("{tree}"));
            if let Some(children) = item["children"].as_array() {
                assert!(
                    children.iter().all(|id| {
                        let child = &nodes[id.as_str().unwrap()];
                        child["aria"]["role"] == "Label" && child["aria"]["label"] == label
                    }),
                    "{tree}"
                );
            }
        }
    });
}

#[test]
fn pending_drop_is_the_base_for_keyboard_edits_without_an_active_action() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let observed = changes.clone();
    let original = span("a", "first", 20., 40.);
    let mut editor = create_spans(
        vec![original.clone()],
        SpansOptions {
            step: 5.,
            set: Some(Box::new(move |spans, change| {
                observed.borrow_mut().push((spans.to_vec(), change.clone()));
                SpanCommit::Pending
            })),
            ..SpansOptions::default()
        },
    );
    let tracks = tracks();
    assert!(editor.span_pointer_down(&tracks, "a", None, point(px(50.), px(25.))));
    assert!(editor.pointer_move(&tracks, point(px(150.), px(50.))));
    assert!(editor.pointer_up());
    assert_eq!(editor.action("a"), None);
    assert!(!editor.pointer_held());
    assert_eq!(editor.spans(), [span("a", "second", 45., 65.)]);
    assert!(editor.keydown("a", &[], &Keystroke::parse("down").unwrap()));
    assert_eq!(changes.borrow()[1].0, [span("a", "second", 50., 70.)]);
    assert_eq!(changes.borrow()[1].1.reason, SpansReason::MoveKey);
    assert_eq!(editor.value(), [original]);
}

#[test]
fn timeline_current_status_sets_the_accessibility_step() {
    let mut current = Node::new(Role::ListItem);
    TimelineStatus::Current.apply(&mut current);
    assert_eq!(current.aria_current(), Some(AriaCurrent::Step));

    let mut complete = Node::new(Role::ListItem);
    TimelineStatus::Complete.apply(&mut complete);
    assert_eq!(complete.aria_current(), None);
}

#[gpui::test]
fn span_editor_settles_a_pending_drop_while_a_new_drag_stays_active(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let options = SpansOptions {
            set: Some(Box::new(|_, _| SpanCommit::Pending)),
            ..SpansOptions::default()
        };
        SpanEditor::new(
            create_spans(vec![span("a", "first", 20., 40.)], options),
            vec![],
            cx,
        )
    });
    let tracks = tracks();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.edit(
                |editor| {
                    assert!(editor.span_pointer_down(&tracks, "a", None, point(px(50.), px(25.))));
                    assert!(editor.pointer_move(&tracks, point(px(150.), px(35.))));
                    assert!(editor.pointer_up());
                    assert_eq!(editor.spans(), [span("a", "second", 30., 50.)]);
                    assert!(editor.span_pointer_down(&tracks, "a", None, point(px(150.), px(35.))));
                    assert!(editor.pointer_move(&tracks, point(px(50.), px(45.))));
                },
                cx,
            )
        })
    });
    cx.run_until_parked();
    clock.advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.edit(
                |editor| {
                    assert!(editor.pending_deadline().is_none());
                    assert_eq!(editor.action("a"), Some(SpanAction::Move));
                    assert_eq!(editor.spans(), [span("a", "first", 40., 60.)]);
                    assert!(editor.cancel());
                    assert_eq!(editor.spans(), [span("a", "first", 20., 40.)]);
                },
                cx,
            )
        })
    });
}
