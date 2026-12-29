mod editor;
use editor::*;
use std::{cell::RefCell, rc::Rc};

use gpui::{
    Bounds, Context, InteractiveElement, IntoElement, Keystroke, Modifiers, MouseButton,
    ParentElement, Render, Styled, TestAppContext, div, point, px, size,
};

use super::*;
use crate::direct_manipulation::*;
use crate::kernel::InputEvent;

fn span_key(key: &'static str) -> gpui::KeyDownEvent {
    gpui::KeyDownEvent {
        keystroke: Keystroke::parse(key).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

struct TimelineFixture {
    controller: TimelineController,
    options: TimelineOptions,
    second: bool,
    current: bool,
    described: bool,
    untitled: bool,
    third: bool,
    nested: Option<gpui::FocusHandle>,
    cancel_page: bool,
    during_draw: Option<Rc<RefCell<Option<TimelineStore>>>>,
}

impl TimelineFixture {
    fn new(controller: TimelineController) -> Self {
        Self {
            controller,
            options: TimelineOptions::default(),
            second: false,
            current: false,
            described: false,
            untitled: false,
            third: false,
            nested: None,
            cancel_page: false,
            during_draw: None,
        }
    }
}

impl Render for TimelineFixture {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut first =
            TimelineItem::new()
                .value("a")
                .size(px(50.))
                .children((!self.untitled).then(|| {
                    TimelineTitle::new().child(if self.described {
                        "Build finished"
                    } else {
                        "First"
                    })
                }));
        if self.described {
            first = first
                .child(TimelineTime::new().child("12:40"))
                .child(TimelineDescription::new().child("All steps passed"));
        }
        if let Some(focus) = &self.nested {
            let cancel = self.cancel_page;
            first = first.child(
                div()
                    .id("child")
                    .size(px(50.))
                    .track_focus(focus)
                    .on_key_down(move |event, window, _| {
                        if cancel && event.keystroke.key == "pagedown" {
                            window.prevent_default();
                        }
                    }),
            );
        }
        let mut timeline = Timeline::new()
            .feed(self.options.feed)
            .busy(self.options.busy)
            .controller(self.controller.clone())
            .aria_label("Timeline")
            .child(first);
        if self.second {
            let mut item = TimelineItem::new()
                .value("b")
                .child(TimelineTitle::new().child(if self.current {
                    "In progress"
                } else {
                    "Second"
                }));
            if self.current {
                item = item.status(TimelineStatus::Current);
            }
            timeline = timeline.child(item);
        }
        if self.third {
            timeline = timeline.child(
                TimelineItem::new()
                    .value("c")
                    .child(TimelineTitle::new().child("Last")),
            );
        }
        if let Some(snapshot) = self.during_draw.clone() {
            let controller = self.controller.clone();
            timeline = timeline.child(gpui::canvas(
                move |_, _, _| {
                    snapshot
                        .borrow_mut()
                        .get_or_insert_with(|| controller.0.instance().unwrap().store().get());
                },
                |_, (), _, _| {},
            ));
        }
        timeline
    }
}

fn timeline_item_handle(controller: &TimelineController, key: &str) -> gpui::FocusHandle {
    controller
        .0
        .instance()
        .unwrap()
        .context()
        .parts()
        .get("item", key)
        .unwrap()
        .focus()
        .clone()
}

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
    assert!(editor.span_pointerdown(&tracks, "a", None, origin));
    assert!(!editor.pointer_move(&tracks, point(px(51.), px(24.)), None));
    assert!(editor.draft().is_none());
    assert!(editor.pointer_move(&tracks, point(px(150.), px(64.)), None));
    assert_eq!(editor.spans().as_ref(), &[span("a", "second", 60., 80.)]);
    assert_eq!(editor.value(), std::slice::from_ref(&a));
    assert!(changes.borrow().is_empty());
    editor.set_value(vec![a, b.clone()]);
    assert!(editor.pointer_up(None));
    assert_eq!(editor.value(), &[span("a", "second", 60., 80.), b]);
    let changes = changes.borrow();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].0, editor.value());
    let change = &changes[0].1;
    assert_eq!(change.reason, SpansReason::Drag);
    assert_eq!(
        change.input,
        Some(SpanInput::Pointer(point(px(150.), px(64.))))
    );
    assert!(change.event.is_none());
    assert_eq!(change.id.as_ref(), "a");
    assert_eq!(change.action, SpanAction::r#move);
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
        assert!(editor.keydown("a", &tracks, &span_key(key)));
        assert_eq!(editor.value()[0], expected);
        assert_eq!(changes.borrow().len(), count);
    }
    {
        let changes = changes.borrow();
        let change = &changes[1].1;
        assert_eq!(change.reason, SpansReason::MoveKey);
        assert_eq!(
            change.input,
            Some(SpanInput::Key(Keystroke::parse("right").unwrap()))
        );
        assert!(matches!(&change.event, Some(InputEvent::Key(e)) if e.keystroke.key == "right"));
        assert_eq!(change.id.as_ref(), "a");
        assert_eq!(change.action, SpanAction::r#move);
        assert_eq!(changes[2].1.action, SpanAction::Resize);
    }
    assert!(editor.keydown("a", &tracks, &span_key("delete")));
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
    assert!(editor.track_pointerdown(&tracks, "first", origin, None));
    assert!(editor.pointer_move(&tracks, point(px(50.), px(33.)), None));
    assert_eq!(editor.spans().as_ref(), [span("new", "first", 30., 70.)]);
    assert!(draws.borrow().is_empty());
    assert!(editor.pointer_up(None));
    assert_eq!(editor.value()[0], span("new", "first", 30., 70.));
    assert_eq!(draws.borrow()[0].1.action, SpanAction::Draw);
    assert_eq!(
        editor.take_announcement().as_deref(),
        Some("Added first, 30 to 70.")
    );

    for cancel in [true, false] {
        assert!(editor.span_pointerdown(&tracks, "new", Some(SpanEdge::End), origin));
        assert!(editor.pointer_move(&tracks, point(px(50.), px(89.)), None));
        assert_eq!(editor.spans()[0].end, 90.);
        if cancel {
            assert!(editor.cancel());
            assert_eq!(
                editor.take_announcement().as_deref(),
                Some("Put back first, 30 to 70.")
            );
        } else {
            assert!(!editor.pointer_up(None));
            assert!(editor.take_announcement().is_none());
        }
        assert_eq!(editor.spans()[0].end, 70.);
    }

    let click = point(px(150.), px(25.));
    assert!(editor.track_pointerdown(&tracks, "second", click, None));
    assert!(editor.cancel());
    assert_eq!(draws.borrow().len(), 1);
    assert!(editor.take_announcement().is_none());
    assert!(editor.track_pointerdown(&tracks, "second", click, None));
    assert!(editor.pointer_up(None));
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
    editor.span_pointerdown(&tracks, "a", None, point(px(50.), px(25.)));
    editor.pointer_move(&tracks, point(px(150.), px(35.)), None);
    editor.pointer_up(None);
    let first = editor.spans().to_vec();
    assert_eq!(editor.action("a"), None);
    assert_eq!(editor.value()[0], owner);
    editor.span_pointerdown(&tracks, "a", None, point(px(150.), px(35.)));
    editor.pointer_move(&tracks, point(px(50.), px(45.)), None);
    editor.pointer_up(None);
    editor.set_value(first);
    assert_eq!(editor.spans()[0], span("a", "first", 40., 60.));
    assert!(editor.expire_pending(editor.pending_deadline().unwrap()));
    assert_eq!(editor.spans()[0], span("a", "second", 30., 50.));
}

#[gpui::test]
fn feed_uses_current_stop_and_exposes_positions(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(controller.clone());
        view.options.feed = true;
        view.options.busy = true;
        view.second = true;
        view.third = true;
        view.current = true;
        view
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    cx.update(|window, cx| controller.focus(None, window, cx));
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "b").is_focused(window)));
    cx.simulate_keystrokes("pagedown pagedown");
    cx.update(|window, cx| {
        assert!(timeline_item_handle(&controller, "c").is_focused(window));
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
        assert!(window.focused(cx).is_some());
    });
    cx.simulate_keystrokes("down");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "a").is_focused(window)));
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
        .with_renderer(Rc::new(|span, _, _| {
            div().child(span.id.clone()).into_any_element()
        }))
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
        assert!(editor.span_pointerdown(&tracks, "a", None, point(px(50.), px(25.))));
        assert!(editor.pointer_move(&tracks, point(px(150.), px(60.)), None));
        assert_eq!(editor.spans().as_ref(), &[span("a", "second", 55., 75.)]);
        let owner = if owner_removes_span {
            vec![blocking]
        } else {
            vec![original, blocking]
        };
        editor.set_value(owner.clone());
        assert!(editor.draft().is_none());
        assert!(!editor.pointer_up(None));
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
    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, _| TimelineFixture::new(controller.clone()));
    cx.run_until_parked();
    assert_eq!(
        controller.0.instance().unwrap().get().stop.as_deref(),
        Some("a")
    );
    view.update(cx, |view, cx| {
        view.second = true;
        view.current = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        controller.0.instance().unwrap().get().stop.as_deref(),
        Some("b")
    );
    cx.update(|window, cx| controller.focus(Some("a".into()), window, cx));
    cx.run_until_parked();
    assert_eq!(
        controller.0.instance().unwrap().get().stop.as_deref(),
        Some("a")
    );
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
    assert!(editor.span_pointerdown(&tracks, "a", None, start));
    assert!(editor.pointer_move(&tracks, dropped, None));
    assert!(editor.pointer_up(None));
    let deadline = editor.pending_deadline().unwrap();
    assert!(editor.span_pointerdown(&tracks, "a", None, dropped));
    assert!(editor.pointer_move(&tracks, next, None));
    assert!(editor.expire_pending(deadline));
    assert_eq!(editor.action("a"), Some(SpanAction::r#move));
    assert_eq!(editor.spans().as_ref(), [span("a", "first", 40., 60.)]);
    assert!(editor.pointer_up(None));
    assert_eq!(editor.spans().as_ref(), [span("a", "first", 40., 60.)]);
    assert_eq!(editor.value(), [span("a", "first", 20., 40.)]);
}

#[gpui::test]
fn timeline_item_exposes_its_title_time_and_description(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(create_timeline_controller());
        view.described = true;
        view
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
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

#[gpui::test]
fn timeline_feed_busy_follows_options(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(controller.clone());
        view.second = true;
        view
    });
    cx.simulate_accessibility_activation();
    for (feed, busy) in [
        (false, true),
        (true, false),
        (true, true),
        (true, false),
        (false, true),
    ] {
        view.update(cx, |view, cx| {
            view.options.feed = feed;
            view.options.busy = busy;
            cx.notify();
        });
        cx.run_until_parked();
        let instance = controller.0.instance().unwrap();
        assert_eq!(instance.get().root.busy, busy);
        cx.update(|window, app| {
            let root = instance
                .part::<(), TimelineState>("root", Default::default(), Rc::new(()), app)
                .unwrap();
            assert_eq!(crate::kernel::attrs(&root).busy, feed && busy);
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            let role = if feed { "Feed" } else { "List" };
            assert!(nodes.values().any(|n| n["aria"]["role"] == role));
            for (index, label) in ["First", "Second"].into_iter().enumerate() {
                let node = nodes
                    .values()
                    .find(|n| n["aria"]["label"] == label)
                    .unwrap();
                assert_eq!(
                    node["aria"]["role"],
                    if feed { "Article" } else { "ListItem" }
                );
                assert_eq!(
                    node["aria"]["position_in_set"].as_u64(),
                    feed.then_some(index as u64 + 1)
                );
                assert_eq!(node["aria"]["size_of_set"].as_u64(), feed.then_some(2));
            }
        });
    }
}

#[gpui::test]
fn timeline_list_ignores_busy(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(controller.clone());
        view.options.busy = true;
        view
    });
    cx.simulate_accessibility_activation();
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = snapshot["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .any(|node| node["aria"]["role"] == "List" && node["aria"]["busy"] != true)
        );
    });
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
        assert_eq!(
            view.editor().spans().as_ref(),
            [span("new", "first", 30., 70.)]
        );
        assert!(view.editor().value().is_empty());
    });
    assert!(commits.borrow().is_empty());
    send(cx, TouchPhase::Moved, end);
    send(cx, TouchPhase::Ended, end + point(px(0.), px(10.)));
    assert_eq!(commits.borrow().len(), 1);
    assert_eq!(commits.borrow()[0].0, [span("new", "first", 60., 80.)]);
    assert_eq!(commits.borrow()[0].1.action, SpanAction::Draw);
    assert_eq!(commits.borrow()[0].1.input, Some(SpanInput::Pointer(end)));
    assert!(matches!(
        &commits.borrow()[0].1.event,
        Some(InputEvent::TouchDrag(event))
            if event.phase == TouchPhase::Moved && event.position == end
    ));

    let tap = start - point(px(0.), px(43.));
    send(cx, TouchPhase::Started, tap);
    send(cx, TouchPhase::Cancelled, tap);
    assert_eq!(commits.borrow().len(), 1);
    send(cx, TouchPhase::Started, tap);
    send(cx, TouchPhase::Ended, tap);
    assert_eq!(commits.borrow().len(), 2);
    assert_eq!(commits.borrow()[1].0, [span("new", "first", 20., 40.)]);
    assert!(matches!(
        &commits.borrow()[1].1.event,
        Some(InputEvent::TouchDrag(event))
            if event.phase == TouchPhase::Started && event.start_position == tap
    ));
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
    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = TimelineFixture::new(controller.clone());
        view.second = true;
        view.options.feed = true;
        view.nested = Some(cx.focus_handle());
        view.cancel_page = true;
        view
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let nested = view.read(cx).nested.clone().unwrap();
        nested.focus(window, cx);
        let row = timeline_item_handle(&controller, "a");
        assert!(row.contains_focused(window, cx));
        assert!(!row.is_focused(window));
    });
    cx.simulate_keystrokes("pagedown down end");
    cx.update(|window, cx| assert!(view.read(cx).nested.as_ref().unwrap().is_focused(window)));
    view.update(cx, |view, cx| {
        view.cancel_page = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("shift-pagedown ctrl-pagedown alt-pagedown");
    cx.update(|window, cx| assert!(view.read(cx).nested.as_ref().unwrap().is_focused(window)));
    cx.simulate_keystrokes("pagedown");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "b").is_focused(window)));
    cx.simulate_keystrokes("pageup");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "a").is_focused(window)));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn timeline_default_list_is_vertical_with_a_single_initial_tab_stop(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(controller.clone());
        view.second = true;
        view
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    assert_eq!(
        controller.0.instance().unwrap().get().stop.as_deref(),
        Some("a")
    );
    cx.update(|window, _| {
        let tree = window.debug_a11y_tree_json().unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert_eq!(snapshot["frame"]["tab_stop_count"], 1, "{tree}");
        let nodes = snapshot["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .any(|node| node["aria"]["role"] == "List"
                    && node["aria"]["orientation"] == "Vertical"),
            "{tree}"
        );
        for label in ["First", "Second"] {
            assert!(
                nodes.values().any(
                    |node| node["aria"]["role"] == "ListItem" && node["aria"]["label"] == label
                ),
                "{tree}"
            );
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
    assert!(editor.span_pointerdown(&tracks, "a", None, point(px(50.), px(25.))));
    assert!(editor.pointer_move(&tracks, point(px(150.), px(50.)), None));
    assert!(editor.pointer_up(None));
    assert_eq!(editor.action("a"), None);
    assert!(!editor.pointer_held());
    assert_eq!(editor.spans().as_ref(), [span("a", "second", 45., 65.)]);
    assert!(editor.keydown("a", &[], &span_key("down")));
    assert_eq!(changes.borrow()[1].0, [span("a", "second", 50., 70.)]);
    assert_eq!(changes.borrow()[1].1.reason, SpansReason::MoveKey);
    assert_eq!(editor.value(), [original]);
}

#[gpui::test]
fn timeline_current_status_sets_the_accessibility_step(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let (_, cx) = cx.add_window_view(|_, _| {
        let mut view = TimelineFixture::new(controller.clone());
        view.second = true;
        view.current = true;
        view
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let instance = controller.0.instance().unwrap();
    let slot = TimelineItemPart::slot();
    for (key, current) in [("a", None), ("b", Some(AriaCurrent::Step))] {
        let handle = instance.context().parts().get("item", key).unwrap();
        let props = handle.props().unwrap();
        let part = slot
            .part(&PartContext {
                instance: instance.clone(),
                props,
                handle,
                around: Scope::default(),
            })
            .unwrap();
        assert_eq!(part.attrs().current, current);
        assert_eq!(part.state().orientation, TimelineOrientation::Vertical);
        assert_eq!(
            part.state().status,
            current.map(|_| TimelineStatus::Current)
        );
    }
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
    view.update(cx, |view, cx| {
        view.set_tracks(
            vec![SpanTrackItem {
                id: "first".into(),
                label: "First track".into(),
            }],
            cx,
        )
    });
    let tracks = tracks();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.edit(
                |editor| {
                    assert!(editor.span_pointerdown(&tracks, "a", None, point(px(50.), px(25.))));
                    assert!(editor.pointer_move(&tracks, point(px(150.), px(35.)), None));
                    assert!(editor.pointer_up(None));
                    assert_eq!(editor.spans().as_ref(), [span("a", "second", 30., 50.)]);
                    assert!(editor.span_pointerdown(&tracks, "a", None, point(px(150.), px(35.))));
                    assert!(editor.pointer_move(&tracks, point(px(50.), px(45.)), None));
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
                    assert_eq!(editor.action("a"), Some(SpanAction::r#move));
                    assert_eq!(editor.spans().as_ref(), [span("a", "first", 40., 60.)]);
                    assert!(editor.cancel());
                    assert_eq!(editor.spans().as_ref(), [span("a", "first", 20., 40.)]);
                },
                cx,
            )
        })
    });
}

#[test]
fn span_owner_reads_preserve_unacknowledged_drops_and_report_draft_lifetime() {
    let owner = Rc::new(RefCell::new(vec![span("a", "first", 20., 40.)]));
    let read = owner.clone();
    let states = Rc::new(RefCell::new(Vec::new()));
    let log = states.clone();
    let mut editor = create_spans(
        vec![],
        SpansOptions {
            key: Some(Box::new(move || read.borrow().clone())),
            draft: Some(record_draft::<SpansDraft>(move |draft| {
                log.borrow_mut().push(draft.map(|draft| draft.id.clone()));
            })),
            set: Some(Box::new(|_, _| SpanCommit::Pending)),
            ..Default::default()
        },
    );
    let tracks = tracks();
    let press = point(px(50.), px(25.));
    let target = point(px(150.), px(35.));
    assert!(editor.span_pointerdown(&tracks, "a", None, press));
    assert!(editor.pointer_move(&tracks, target, None));
    assert!(editor.span_attrs("a").dragging);
    assert!(editor.pointer_up(None));
    assert!(!editor.span_attrs("a").dragging);
    assert_eq!(editor.spans()[0], span("a", "second", 30., 50.));
    assert!(editor.span_pointerdown(&tracks, "a", None, target));
    editor.cancel();
    assert_eq!(editor.spans()[0], span("a", "second", 30., 50.));
    assert!(states.borrow().contains(&Some(Some("a".into()))));
    assert_eq!(states.borrow().last(), Some(&Some(None)));
    owner.replace(editor.spans().to_vec());
    assert!(editor.span_pointerdown(&tracks, "a", None, target));
    assert!(editor.pending_deadline().is_none());
    assert_eq!(states.borrow().last(), Some(&None));
}

#[gpui::test]
fn span_key_navigation_uses_bound_track_order_and_identity(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let parts = crate::kernel::Parts::default();
        let left = parts.ensure("track", &"visual-left".into(), cx);
        let middle = parts.ensure("track", &"visual-middle".into(), cx);
        let right = parts.ensure("track", &"visual-right".into(), cx);
        let mut editor = create_spans(vec![span("a", "first", 20., 40.)], SpansOptions::default());
        let _right = editor.bind_track(right, "third");
        let middle = editor.bind_track(middle, "second");
        let _left = editor.bind_track(left, "first");
        let forward = span_key("right");
        assert!(editor.keydown("a", &[], &forward));
        assert_eq!(editor.value()[0].track.as_ref(), "second");

        drop(middle);
        let back = span_key("left");
        editor.set_value(vec![span("a", "third", 20., 40.)]);
        assert!(editor.keydown("a", &[], &back));
        assert_eq!(editor.value()[0].track.as_ref(), "first");

        editor.options_mut().tracks = Some(vec!["first".into(), "second".into()]);
        assert!(editor.keydown("a", &[], &forward));
        assert_eq!(editor.value()[0].track.as_ref(), "second");
    });
}

#[gpui::test]
fn bound_span_uses_delayed_pickup_latest_geometry_and_releases_its_lease(cx: &mut TestAppContext) {
    struct Binding(crate::drag_and_drop::DragBinding);
    impl Render for Binding {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.listener())
        }
    }
    let committed = Rc::new(RefCell::new(None));
    let observed = committed.clone();
    let editor = Rc::new(RefCell::new(create_spans(
        vec![span("a", "first", 20., 40.)],
        SpansOptions {
            set: Some(Box::new(move |_, change| {
                observed.replace(change.event.clone());
                SpanCommit::Pending
            })),
            ..Default::default()
        },
    )));
    let clock = cx.executor();
    let start = point(px(50.), px(25.));
    let event = gpui::MouseDownEvent {
        position: start,
        button: MouseButton::Left,
        ..Default::default()
    };
    let (track, _track_lease, item_lease, binding) = cx.update(|cx| {
        let parts = crate::kernel::Parts::default();
        let track = parts.ensure("track", &"first".into(), cx);
        let item = parts.ensure("span", &"a".into(), cx);
        track.measure(tracks()[0].bounds);
        item.measure(Bounds::new(point(px(0.), px(20.)), size(px(100.), px(20.))));
        let track_lease = editor.borrow().bind_track(track.clone(), "first");
        let item_lease = editor.borrow().bind_span(item, "a");
        let binding = Spans::bind_pointer(&editor, "a".into(), None, &event).unwrap();
        (track, track_lease, item_lease, binding)
    });
    let (view, cx) = cx.add_window_view(|_, _| Binding(binding));
    cx.simulate_mouse_move(
        point(px(50.), px(26.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(!editor.borrow().pointer_held());
    cx.simulate_mouse_move(
        point(px(50.), px(35.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|w, app| w.simulate_next_frame(app));
    view.read_with(cx, |view, _| assert!(view.0.preview().is_none()));
    assert_eq!(editor.borrow().spans()[0].start, 30.);
    track.measure(Bounds::new(
        point(px(0.), px(-10.)),
        size(px(100.), px(100.)),
    ));
    cx.simulate_mouse_move(
        point(px(50.), px(45.)),
        MouseButton::Left,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    cx.simulate_mouse_up(
        point(px(50.), px(46.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(matches!(
        &*committed.borrow(),
        Some(InputEvent::MouseMove(event))
            if event.position == point(px(50.), px(45.)) && event.modifiers.shift
    ));
    assert_eq!(editor.borrow().spans()[0].start, 50.);
    assert_eq!(editor.borrow().value()[0].start, 20.);
    cx.run_until_parked();
    clock.advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert!(editor.borrow().draft().is_none());
    assert_eq!(editor.borrow().spans()[0].start, 20.);
    drop(item_lease);
    assert!(Spans::bind_pointer(&editor, "a".into(), None, &event).is_none());
}

#[gpui::test]
fn timeline_publishes_bound_text_and_item_order_together(cx: &mut TestAppContext) {
    let controller = create_timeline_controller();
    let mut view = crate::testing::mount(cx, |_, _| {
        let mut fixture = TimelineFixture::new(controller.clone());
        fixture.untitled = true;
        fixture
    });
    view.settle();
    let instance = controller.0.instance().unwrap();
    let store = instance.store().clone();
    let updates = Rc::new(RefCell::new(Vec::new()));
    let _subscription = store.subscribe({
        let store = store.clone();
        let updates = updates.clone();
        move |update| {
            updates
                .borrow_mut()
                .push((update.changed.clone(), store.get()));
        }
    });
    let root = view.root().clone();
    let snapshot = Rc::new(RefCell::new(None));
    for described in [true, false, true] {
        let before = store.get();
        root.update(view.context(), |view, cx| {
            view.during_draw = Some(snapshot.clone());
            view.untitled = !described;
            view.described = described;
            view.second = described;
            cx.notify();
        });
        view.settle();
        let during = snapshot.take().unwrap();
        assert_eq!(during.text, before.text);
        assert_eq!(during.order, before.order);
        let writes = updates.take();
        assert_eq!(writes.len(), 1, "{writes:?}");
        let (changed, state) = &writes[0];
        assert!(changed.contains(&"text") && changed.contains(&"order"));
        if described {
            assert_eq!(state.order, ["a", "b"]);
            assert_eq!(state.text.len(), 4);
            for (item, slot, expected) in [
                ("a", "title", "Build finished"),
                ("a", "time", "12:40"),
                ("a", "description", "All steps passed"),
                ("b", "title", "Second"),
            ] {
                assert_eq!(state.text[&(item.into(), slot)], expected);
            }
        } else {
            assert_eq!(state.order, ["a"]);
            assert!(state.text.is_empty());
        }
    }
    root.update(view.context(), |view, cx| {
        view.described = false;
        cx.notify();
    });
    view.settle();
    let writes = updates.take();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0].0, ["text"]);
    assert_eq!(writes[0].1.text[&("a".into(), "title")], "First");
    assert_eq!(writes[0].1.text.len(), 2);
}

#[gpui::test]
fn timeline_title_disappears_and_rebinds_without_a_stale_accessible_name(cx: &mut TestAppContext) {
    let mut view = crate::testing::mount(cx, |_, _| {
        let mut fixture = TimelineFixture::new(create_timeline_controller());
        fixture.untitled = true;
        fixture
    });
    let root = view.root().clone();
    for untitled in [true, false, true, false] {
        root.update(view.context(), |view, cx| {
            view.untitled = untitled;
            cx.notify();
        });
        view.settle();
        let tree = view.accessibility_tree().unwrap();
        let item = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "ListItem")
            .unwrap();
        assert_eq!(
            item["aria"]["label"].as_str(),
            (!untitled).then_some("First")
        );
    }
}

#[gpui::test]
fn timeline_live_insertion_and_removal_reconcile_roving_order_and_feed_positions(
    cx: &mut TestAppContext,
) {
    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        let mut fixture = TimelineFixture::new(controller.clone());
        fixture.options.feed = true;
        fixture.third = true;
        fixture
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    cx.update(|window, cx| controller.focus(Some("c".into()), window, cx));
    crate::testing::settle(cx);

    view.update(cx, |fixture, cx| {
        fixture.second = true;
        fixture.current = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "c").is_focused(window)));
    cx.simulate_keystrokes("up");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "b").is_focused(window)));

    view.update(cx, |fixture, cx| {
        fixture.second = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| controller.focus(None, window, cx));
    crate::testing::settle(cx);
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "a").is_focused(window)));
    cx.simulate_keystrokes("down");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, "c").is_focused(window)));
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    cx.update(|window, _| {
        let raw = window.debug_a11y_tree_json().unwrap();
        let tree: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(tree["frame"]["tab_stop_count"], 1, "{raw}");
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .all(|node| node["aria"]["label"] != "In progress")
        );
        let last = nodes
            .values()
            .find(|node| node["aria"]["label"] == "Last")
            .unwrap();
        assert_eq!(last["aria"]["position_in_set"], 2);
        assert_eq!(last["aria"]["size_of_set"], 2);
    });
}

#[gpui::test]
fn timeline_focus_moves_notify_only_the_two_items(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, subscribe};

    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        let mut fixture = TimelineFixture::new(controller.clone());
        fixture.second = true;
        fixture.current = true;
        fixture.third = true;
        fixture
    });
    crate::testing::settle(cx);
    let instance = controller.0.instance().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let _listeners = cx.update(|_, app| {
        let root = instance
            .part::<(), TimelineState>("root", Default::default(), Rc::new(()), app)
            .unwrap();
        let log = heard.clone();
        let mut listeners = vec![subscribe(&root, move |_| log.borrow_mut().push("root"))];
        for key in ["a", "b", "c"] {
            let props = instance
                .context()
                .parts()
                .get("item", key)
                .unwrap()
                .props::<TimelineItemProps>()
                .unwrap();
            let item = instance
                .part::<_, TimelineItemState>("item", Default::default(), props.clone(), app)
                .unwrap();
            let log = heard.clone();
            listeners.push(subscribe(&item, move |_| log.borrow_mut().push(key)));
            let scope = Scope::default().with(Rc::new(TimelineOwner {
                root: instance.clone(),
                key: key.into(),
                status: props.status,
            }));
            scope.enter(|| {
                for slot in ["marker", "connector", "title", "time", "description"] {
                    let part = instance
                        .part::<(), TimelineItemState>(
                            slot,
                            BaseSlotProps {
                                id: Some(key.into()),
                            },
                            Rc::new(()),
                            app,
                        )
                        .unwrap();
                    let log = heard.clone();
                    listeners.push(subscribe(&part, move |_| log.borrow_mut().push(slot)));
                }
            });
        }
        listeners
    });
    cx.update(|window, app| controller.focus(Some("a".into()), window, app));
    crate::testing::settle(cx);
    for (feed, target, expected) in [(false, "b", ["a", "b"]), (true, "c", ["b", "c"])] {
        view.update(cx, |view, cx| {
            view.options.feed = feed;
            cx.notify();
        });
        crate::testing::settle(cx);
        heard.borrow_mut().clear();
        cx.update(|window, app| controller.focus(Some(target.into()), window, app));
        crate::testing::settle(cx);
        assert_eq!(instance.get().stop.as_deref(), Some(target));
        let mut actual = heard.take();
        actual.sort_unstable();
        assert_eq!(actual, expected);
    }
    // The three text parts bind together. Only their own item reads the new text.
    view.update(cx, |fixture, cx| {
        fixture.described = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(heard.take(), ["a"]);
    view.update(cx, |fixture, cx| {
        fixture.third = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(instance.get().order, ["a", "b"]);
    assert_eq!(instance.get().stop.as_deref(), Some("b"));
}

#[gpui::test]
fn timeline_complete_decorations_are_hidden(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, attrs, define_primitive, part_state};
    let instance = define_primitive::<TimelineApi>().create("timeline", TimelineOptions::default());
    cx.update(|app| {
        let first = PartContext {
            instance: instance.clone(),
            handle: instance.context().parts().ensure("item", &"a".into(), app),
            props: Rc::new(TimelineItemProps {
                value: "a".into(),
                status: Some(TimelineStatus::Complete),
            }),
            around: Scope::default(),
        };
        let scope = TimelineItemPart::provide(&first);
        scope.enter(|| {
            for slot in ["marker", "connector"] {
                let part = instance
                    .part::<(), TimelineItemState>(
                        slot,
                        BaseSlotProps {
                            id: Some("a".into()),
                        },
                        Rc::new(()),
                        app,
                    )
                    .unwrap();
                assert!(attrs(&part).hidden);
                assert_eq!(part_state(&part).status, Some(TimelineStatus::Complete));
            }
        })
    });
}

#[gpui::test]
fn timeline_generated_items_follow_rendered_text_and_live_direction(cx: &mut TestAppContext) {
    struct Events(TimelineController, bool);
    impl Render for Events {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Timeline::new()
                .controller(self.0.clone())
                .rtl(self.1)
                .orientation(TimelineOrientation::Horizontal)
                .r#loop(false)
                .child(
                    TimelineItem::new()
                        .status(TimelineStatus::Current)
                        .child(TimelineTitle::new().with_state(|title, state| {
                            title.child(if state.status == Some(TimelineStatus::Current) {
                                "Now"
                            } else {
                                "Other"
                            })
                        }))
                        .child(TimelineTime::new().with_state(|time, _| time.child("Noon"))),
                )
                .child(TimelineItem::new().child(TimelineTitle::new().child("Later")))
        }
    }
    let controller = create_timeline_controller();
    let (view, cx) = cx.add_window_view(|_, _| Events(controller.clone(), false));
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    let state = controller.0.instance().unwrap().get();
    let [first, second] = state.order.as_slice() else {
        panic!("{state:?}")
    };
    assert_ne!(first, second);
    cx.update(|window, app| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(
            nodes.values().any(|n| n["aria"]["role"] == "ListItem"
                && n["aria"]["label"] == "Now"
                && n["aria"]["description"] == "Noon"),
            "{tree}"
        );
        assert!(
            nodes
                .values()
                .any(|n| n["aria"]["role"] == "ListItem" && n["aria"]["label"] == "Later")
        );
        controller.focus(None, window, app);
    });
    cx.simulate_keystrokes("left down shift-right");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, first).is_focused(window)));
    cx.simulate_keystrokes("right right");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, second).is_focused(window)));
    view.update(cx, |view, cx| {
        view.1 = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("right");
    cx.update(|window, _| assert!(timeline_item_handle(&controller, first).is_focused(window)));
}

#[gpui::test]
fn timeline_first_item_claims_the_stop_before_binding(cx: &mut TestAppContext) {
    let instance = crate::kernel::define_primitive::<TimelineApi>()
        .create("timeline", TimelineOptions::default());
    cx.update(|app| {
        for (value, tab) in [("a", true), ("b", false)] {
            let context = PartContext {
                instance: instance.clone(),
                handle: instance
                    .context()
                    .parts()
                    .ensure("item", &value.into(), app),
                props: Rc::new(TimelineItemProps {
                    value: value.into(),
                    ..Default::default()
                }),
                around: Scope::default(),
            };
            let item = TimelineItemPart::slot().part(&context).unwrap();
            assert_eq!(item.into_props(None, vec![]).1.focus.unwrap().1, tab);
        }
    });
}

#[gpui::test]
fn timeline_reordered_events_match_a_fresh_feed(cx: &mut TestAppContext) {
    struct Events(TimelineController, Vec<&'static str>);
    impl Render for Events {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Timeline::new()
                .feed(true)
                .aria_label("Releases")
                .controller(self.0.clone())
                .children(self.1.iter().map(|&key| {
                    div().child(
                        TimelineItem::new()
                            .value(key)
                            .child(TimelineTitle::new().child(key))
                            .child(TimelineTime::new().child("Today")),
                    )
                }))
        }
    }
    let controller = create_timeline_controller();
    let mut live =
        crate::testing::mount(cx, |_, _| Events(controller.clone(), vec!["a", "b", "c"]));
    for keys in [
        vec!["c", "a", "b"],
        vec!["c", "b"],
        vec![],
        vec!["b", "d", "c"],
    ] {
        live.root().clone().update(live.context(), |events, cx| {
            events.1.clone_from(&keys);
            cx.notify();
        });
        live.settle();
        let other = create_timeline_controller();
        let _fresh = crate::testing::mount(cx, |_, _| Events(other.clone(), keys.clone()));
        let state = controller.0.instance().unwrap().get();
        assert_eq!(state.order, keys);
        assert_eq!(state, other.0.instance().unwrap().get());
    }
}

#[gpui::test]
fn timeline_focus_reveals_the_event_in_a_scrolling_feed(cx: &mut TestAppContext) {
    struct Feed(TimelineController, gpui::ScrollHandle);
    impl Render for Feed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            use gpui::StatefulInteractiveElement;
            Timeline::new()
                .controller(self.0.clone())
                .feed(true)
                .aria_label("Activity")
                .w(px(160.))
                .h(px(80.))
                .overflow_y_scroll()
                .track_scroll(&self.1)
                .children(["a", "b", "c", "d"].map(|key| {
                    TimelineItem::new()
                        .value(key)
                        .h(px(40.))
                        .child(TimelineTitle::new().child(key))
                }))
        }
    }
    let controller = create_timeline_controller();
    let scroll = gpui::ScrollHandle::new();
    let (_, cx) = cx.add_window_view(|_, _| Feed(controller.clone(), scroll.clone()));
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    cx.update(|window, app| controller.focus(None, window, app));
    cx.simulate_keystrokes("pagedown pagedown");
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().y, px(-40.));
    cx.update(|window, app| controller.focus(Some("d".into()), window, app));
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().y, px(-80.));
    cx.simulate_keystrokes("home");
    crate::testing::settle(cx);
    assert_eq!(scroll.offset().y, px(0.));
}
