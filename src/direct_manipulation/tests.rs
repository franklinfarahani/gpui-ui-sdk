use super::*;
use crate::canvas::{ConnectOptions, ConnectReason, ConnectRole, create_connect};
use crate::selection::{LassoDraftKey, LassoOptions, LassoReason, create_lasso};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn pointer(x: f64, y: f64) -> Pointer {
    Pointer::mouse(Point { x, y }, Modifiers::default())
}

fn rect(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
    Rect {
        left,
        top,
        right,
        bottom,
    }
}

fn part(key: &str, rect: Rect) -> PartBounds {
    PartBounds {
        key: key.into(),
        rect,
    }
}

fn key(stroke: &'static str) -> Keystroke {
    Keystroke::parse(stroke).unwrap()
}

#[test]
fn lasso_snapshots_eligible_boxes_and_commits_shift_selection_once() {
    let parts = [
        part("locked", rect(120.0, 120.0, 140.0, 140.0)),
        part("hit", rect(140.0, 120.0, 160.0, 140.0)),
        part("edge", rect(170.0, 120.0, 190.0, 140.0)),
    ];
    let surface = rect(100.0, 100.0, 400.0, 400.0);
    let mut lasso = create_lasso(
        vec!["selected".into()],
        LassoOptions {
            selectable: Some(Box::new(|item| item != "locked")),
            ..Default::default()
        },
    );
    let mut down = pointer(105.0, 105.0);
    down.modifiers.shift = true;
    assert!(lasso.pointer_down(down, surface, &parts));
    lasso.pointer_move(pointer(107.0, 107.0));
    assert!(lasso.draft().is_none());
    lasso.pointer_move(pointer(170.0, 160.0));
    assert_eq!(lasso.style(), Some(rect(5.0, 5.0, 70.0, 60.0)));
    assert!(lasso.touches("hit"));
    assert!(!lasso.touches("edge"));
    assert_eq!(lasso.selection(), ["selected"]);
    assert!(lasso.pointer_up(pointer(170.0, 160.0)));
    assert_eq!(lasso.selection(), ["selected", "hit"]);
    assert!(lasso.style().is_none());

    lasso.pointer_down(down, surface, &parts);
    lasso.pointer_move(pointer(130.0, 140.0));
    assert!(lasso.key_down(&key("escape")));
    assert!(!lasso.pointer_up(pointer(130.0, 140.0)));
    assert_eq!(lasso.selection(), ["selected", "hit"]);
}

#[test]
fn lasso_secondary_touch_cannot_replace_or_commit_the_primary_draft() {
    let calls = Rc::new(RefCell::new(Vec::new()));
    let recorded = calls.clone();
    let mut lasso = create_lasso(
        Vec::new(),
        LassoOptions {
            set: Some(Box::new(move |selection, change| {
                recorded.borrow_mut().push((selection, change.reason));
                true
            })),
            ..Default::default()
        },
    );
    let surface = rect(100., 100., 500., 500.);
    let items = [
        part("a", rect(120., 130., 150., 160.)),
        part("d", rect(210., 180., 260., 220.)),
    ];
    let touch = |id, x, y| Pointer {
        id,
        kind: PointerKind::Touch,
        primary: id == 1,
        ..pointer(x, y)
    };

    assert!(lasso.pointer_down(touch(1, 105., 105.), surface, &items));
    lasso.pointer_move(touch(1, 300., 215.));
    assert_eq!(lasso.style(), Some(rect(5., 5., 200., 115.)));
    assert!(lasso.touches("d"));
    assert!(!lasso.pointer_down(touch(2, 450., 350.), surface, &items));
    assert!(!lasso.pointer_up(touch(2, 450., 350.)));
    assert!(calls.borrow().is_empty());
    assert!(lasso.pointer_up(touch(1, 300., 215.)));
    assert_eq!(lasso.selection(), ["a", "d"]);
    assert!(lasso.style().is_none());
    assert_eq!(
        *calls.borrow(),
        [(vec!["a".to_string(), "d".to_string()], LassoReason::Lasso)]
    );
}

#[test]
fn lasso_reads_current_selection_and_clears_the_live_field_before_reporting() {
    let field = Rc::new(RefCell::new(None));
    let get = field.clone();
    let set = field.clone();
    let observed = field.clone();
    let mut lasso = create_lasso(
        vec!["stale".into()],
        LassoOptions {
            draft: Some(LassoDraftKey {
                get: Rc::new(move || get.borrow().clone()),
                set: Rc::new(move |value| *set.borrow_mut() = value),
            }),
            selected: Some(Box::new(|| vec!["current".into()])),
            set: Some(Box::new(move |keys, _| {
                assert!(observed.borrow().is_none());
                assert_eq!(keys, ["current", "hit"]);
                false
            })),
            ..Default::default()
        },
    );
    let mut down = pointer(100., 100.);
    down.modifiers.shift = true;
    let surface = rect(0., 0., 500., 500.);
    let items = [part("hit", rect(120., 110., 140., 130.))];
    assert!(lasso.pointer_down(down, surface, &items));
    lasso.pointer_move(pointer(200., 200.));
    assert_eq!(field.borrow().as_ref().unwrap().keys, ["current", "hit"]);
    assert!(!lasso.pointer_up(pointer(200., 200.)));
    assert!(lasso.style().is_none());
}

#[test]
fn lasso_click_below_drag_threshold_preserves_selection() {
    let mut lasso = create_lasso(
        vec!["selected".into()],
        LassoOptions {
            set: Some(Box::new(|_, _| panic!("click must not update selection"))),
            ..Default::default()
        },
    );
    assert!(lasso.pointer_down(pointer(300., 300.), rect(0., 0., 500., 500.), &[]));
    lasso.pointer_move(pointer(301., 301.));
    assert!(lasso.draft().is_none());
    assert!(!lasso.pointer_up(pointer(301., 301.)));
    assert_eq!(lasso.selection(), ["selected"]);
}

#[test]
fn movement_snaps_live_then_applies_grid_and_bounds_after_clearing_draft() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let draft_events = events.clone();
    let change_events = events.clone();
    let guide = SnapGuide {
        x1: 0.,
        y1: 0.,
        x2: 0.,
        y2: 20.,
    };
    let mut movement = create_move(
        Positions::from([("a".into(), Point::default())]),
        MoveOptions {
            group: Some(Box::new(|_| vec!["a".into(), "disabled".into()])),
            disabled: Some(Box::new(|key| key == "disabled")),
            scale: Some(Box::new(|| 2.0)),
            step: Some(Box::new(|| 10.0)),
            bounds: Some(Box::new(|_| {
                Some(MoveBounds {
                    min: Point::default(),
                    max: Point { x: 25.0, y: 30.0 },
                })
            })),
            snap: Some(Box::new(move |offset, keys, event| {
                assert_eq!(keys, ["a"]);
                MoveSnap {
                    offset: if event.modifiers.alt {
                        offset
                    } else {
                        Point {
                            x: 27.0,
                            y: offset.y,
                        }
                    },
                    guides: Some(vec![guide]),
                }
            })),
            on_draft_change: Some(Box::new(move |draft, _| {
                draft_events
                    .borrow_mut()
                    .push(draft.map_or("clear", |draft| {
                        if draft.offset() == Point::default() {
                            "start"
                        } else {
                            "move"
                        }
                    }));
            })),
            set: Some(Box::new(move |_, _| {
                change_events.borrow_mut().push("commit");
                true
            })),
            ..Default::default()
        },
    );
    movement.pointer_down(pointer(0.0, 0.0), "a");
    movement.pointer_move(pointer(40.0, 22.0));
    assert_eq!(movement.style("a"), Some(Point { x: 27.0, y: 11.0 }));
    assert_eq!(movement.draft().unwrap().guides, Some(vec![guide]));
    assert!(movement.pointer_up(pointer(40.0, 22.0)));
    assert_eq!(movement.positions()["a"], Point { x: 25.0, y: 10.0 });
    assert_eq!(*events.borrow(), ["start", "move", "clear", "commit"]);
    assert!(movement.key_down(&key("alt-left"), "a"));
    assert_eq!(movement.positions()["a"].x, 20.0);
    assert!(movement.move_to("a", Point { x: 13.0, y: 7.0 }));
    assert_eq!(movement.positions()["a"], Point { x: 13.0, y: 7.0 });
}

#[test]
fn resize_keeps_the_primary_pointer_across_secondary_presses_and_releases() {
    let a = ResizeBox {
        x: 100.,
        y: 100.,
        width: 100.,
        height: 50.,
    };
    let b = ResizeBox {
        x: 250.,
        y: 200.,
        width: 50.,
        height: 50.,
    };
    let commits = Rc::new(RefCell::new(Vec::new()));
    let observed = commits.clone();
    let mut resize = create_resize(ResizeOptions {
        boxes: [("a".into(), a), ("b".into(), b)].into(),
        set: Some(Rc::new(move |_, change| {
            let Some(Input::Pointer(pointer)) = change.event else {
                panic!("resize commit lost its pointer");
            };
            observed.borrow_mut().push(pointer.id);
            true
        })),
        ..Default::default()
    });
    let touch = |id, x, y| Pointer {
        id,
        kind: PointerKind::Touch,
        primary: id == 1,
        ..pointer(x, y)
    };
    assert!(resize.pointerdown("a", ResizeHandle::Se, touch(1, 200., 150.)));
    assert!(!resize.drag(pointer(230., 180.)));
    assert!(resize.finish_drag(pointer(230., 180.)).is_none());
    assert!(!resize.drag(touch(2, 230., 180.)));
    assert!(resize.drag(touch(1, 240., 160.)));
    assert!(!resize.pointerdown("b", ResizeHandle::r#move, touch(2, 260., 210.)));
    assert!(resize.finish_drag(touch(2, 260., 210.)).is_none());
    assert_eq!(resize.r#box("b"), Some(b));
    assert!(resize.drag(touch(1, 260., 170.)));
    let change = resize.finish_drag(touch(1, 260., 170.)).unwrap();
    assert_eq!(
        change.rect,
        ResizeBox {
            width: 160.,
            height: 70.,
            ..a
        }
    );
    assert_eq!(resize.r#box("a"), Some(change.rect));
    assert_eq!(resize.r#box("b"), Some(b));
    assert_eq!(commits.borrow().as_slice(), [1]);
}

#[gpui::test]
fn swipe_keeps_the_first_touch_scroll_anchor_when_a_second_row_receives_input(
    cx: &mut gpui::TestAppContext,
) {
    use gpui::prelude::*;
    use gpui::{
        Context, Entity, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, Window, div, point, px,
    };

    struct View {
        group: Entity<SwipeActions>,
        rows: [SwipeRow; 2],
    }
    impl gpui::Render for View {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(300.)).children(self.rows.iter().map(|row| {
                SwipeActions::bind_row(
                    &self.group,
                    row.key.clone(),
                    row.clone(),
                    div().h(px(40.)),
                    |_, _| div().h(px(40.)).into_any_element(),
                    cx,
                )
            }))
        }
    }
    let clock = cx.executor();
    let (view, cx) = cx.add_window_view(|window, cx| View {
        group: create_swipe_actions(Default::default(), window, cx),
        rows: ["a", "b"].map(|key| SwipeRow {
            key: key.into(),
            focus: cx.focus_handle(),
            rtl: false,
            start: Default::default(),
            end: SwipeStrip {
                width: px(80.),
                buttons: vec![cx.focus_handle()],
            },
        }),
    });
    let (group, rows) = view.read_with(cx, |view, _| (view.group.clone(), view.rows.clone()));
    let a = point(px(150.), px(20.));
    let b = point(px(150.), px(60.));
    let pan = |cx: &mut gpui::VisualTestContext, position, phase, dx| {
        cx.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(dx), px(0.))),
            source: ScrollSource::Touch,
            touch_phase: phase,
            ..Default::default()
        });
    };
    for (delta, before, after) in [
        (-50., None, Some(SwipeSide::End)),
        (10., Some(SwipeSide::End), Some(SwipeSide::End)),
    ] {
        cx.simulate_mouse_move(a, None, Modifiers::default());
        pan(cx, a, TouchPhase::Started, 0.);
        pan(cx, a, TouchPhase::Moved, delta);
        let draft = group.read_with(cx, |group, _| {
            assert_eq!(group.open().map(|open| open.side), before);
            assert_eq!(group.offset(&rows[1]), 0.);
            group.draft().unwrap().into_owned()
        });
        cx.simulate_mouse_move(b, None, Modifiers::default());
        pan(cx, b, TouchPhase::Started, 0.);
        pan(cx, b, TouchPhase::Moved, -30.);
        pan(cx, b, TouchPhase::Ended, 0.);
        group.read_with(cx, |group, _| {
            assert_eq!(group.draft().as_deref(), Some(&draft));
            assert_eq!(group.open().map(|open| open.side), before);
        });
        clock.advance_clock(std::time::Duration::from_millis(100));
        pan(cx, a, TouchPhase::Ended, 0.);
        group.read_with(cx, |group, _| {
            assert!(group.draft().is_none());
            assert_eq!(group.open().map(|open| open.side), after);
            assert_eq!(
                group.open().as_ref().map(|open| open.key.as_ref()),
                Some("a")
            );
        });
    }
}

fn area_options(initial: Point) -> AreaOptions {
    let point = Rc::new(Cell::new(initial));
    let read = point.clone();
    AreaOptions {
        value: Box::new(move || read.get()),
        set: Box::new(move |next, _| {
            point.set(next);
            true
        }),
        x: None,
        y: None,
        disabled: None,
        value_text: None,
        on_commit: None,
    }
}

#[test]
fn area_maps_rtl_and_bottom_up_axes_and_commits_last_change() {
    let commits = Rc::new(RefCell::new(Vec::new()));
    let recorded = commits.clone();
    let disabled = Rc::new(Cell::new(false));
    let locked = disabled.clone();
    let mut area = create_area(AreaOptions {
        disabled: Some(Box::new(move || locked.get())),
        x: Some(Box::new(|| AreaAxis {
            step: 0.1,
            label: Some("Saturation".into()),
            ..AreaAxis::default()
        })),
        on_commit: Some(Box::new(move |at, change| {
            recorded.borrow_mut().push((at, change.reason))
        })),
        ..area_options(Point::default())
    });
    let bounds = rect(0.0, 0.0, 200.0, 100.0);
    assert!(area.pointerdown(pointer(50.0, 20.0), bounds, false));
    assert_eq!(area.value(), Point { x: 0.3, y: 0.8 });
    assert_eq!(area.thumb_attrs().text, "Saturation 30%, Y 80%");
    assert_eq!(area.thumb_style().top, 0.2);
    area.pointer_move(pointer(150.0, 50.0), bounds, true);
    disabled.set(true);
    area.refresh();
    assert_eq!(commits.borrow().len(), 1);
    area.pointer_move(pointer(190.0, 90.0), bounds, true);
    area.pointer_up(pointer(190.0, 90.0));
    assert_eq!(area.value(), Point { x: 0.3, y: 0.5 });
    assert_eq!(
        *commits.borrow(),
        [(Point { x: 0.3, y: 0.5 }, AreaReason::Drag)]
    );
    disabled.set(false);
    area.refresh();
    assert!(area.keydown(&key("right"), true, false));
    assert_eq!(area.value(), Point { x: 0.2, y: 0.5 });
    assert!(area.keydown(&key("pageup"), false, false));
    assert_eq!(area.value(), Point { x: 0.2, y: 0.6 });
    area.pointerdown(pointer(80.0, 70.0), bounds, false);
    area.pointer_move(pointer(120.0, 60.0), bounds, false);
    assert_eq!(area.value(), Point { x: 0.6, y: 0.4 });
    area.teardown();
    assert_eq!(commits.borrow().len(), 3);
    area.pointer_up(pointer(120.0, 60.0));
    assert_eq!(commits.borrow().len(), 3);
}

fn preview_options() -> PreviewOptions {
    let chosen = Rc::new(RefCell::new(Some("light".to_string())));
    let reader = chosen.clone();
    PreviewOptions {
        value: Some(Box::new(move || reader.borrow().clone())),
        choose: Some(Box::new(move |key, _| {
            chosen.replace(Some(key.to_string()));
            true
        })),
        ..Default::default()
    }
}

#[test]
fn area_commits_the_value_the_owner_reports_even_after_an_accepted_proposal() {
    let mut area = create_area(AreaOptions {
        set: Box::new(|_, _| true),
        on_commit: Some(Box::new(|at, _| assert_eq!(at, Point::default()))),
        ..area_options(Point::default())
    });
    assert!(area.keydown(&key("right"), false, false));
}

#[test]
fn preview_scrubs_through_options_and_keeps_only_on_release_or_confirmation() {
    let parts = [
        part("dark", rect(0.0, 0.0, 10.0, 10.0)),
        part("blue", rect(10.0, 0.0, 20.0, 10.0)),
    ];
    let mut preview = create_preview(PreviewOptions {
        disabled: Some(Box::new(|key| key == "off")),
        ..preview_options()
    });
    preview.pointer_down(pointer(5.0, 5.0), "dark", &parts);
    preview.pointer_move(pointer(15.0, 5.0));
    assert_eq!(preview.current().as_deref(), Some("blue"));
    assert_eq!(preview.value().as_deref(), Some("light"));
    assert!(!preview.pointer_up(pointer(25.0, 5.0)));
    assert_eq!(preview.current(), None);
    assert!(!preview.show(Some("off"), Change::new(PreviewReason::Imperative, None)));
    assert!(preview.show(
        Some("dark"),
        Change::new(PreviewReason::ListNavigation, None)
    ));
    assert!(preview.key_down(&key("enter"), "blue"));
    assert_eq!(preview.value().as_deref(), Some("dark"));
    assert_eq!(preview.current(), None);
    preview.pointer_down(pointer(5.0, 5.0), "dark", &parts);
    assert!(preview.pointer_up(pointer(15.0, 5.0)));
    assert_eq!(preview.value().as_deref(), Some("blue"));
}

fn connection_key(stroke: &'static str) -> gpui::KeyDownEvent {
    gpui::KeyDownEvent {
        keystroke: key(stroke),
        is_held: false,
        prefer_character_input: false,
    }
}

#[test]
fn connect_uses_directional_navigation_and_radius_snapping() {
    let ports = [
        part("out", rect(95.0, 45.0, 105.0, 55.0)),
        part("east.in", rect(295.0, 45.0, 305.0, 55.0)),
        part("south.in", rect(95.0, 195.0, 105.0, 205.0)),
    ];
    let connections = Rc::new(RefCell::new(Vec::new()));
    let recorded = connections.clone();
    let mut connect = create_connect(ConnectOptions {
        can_connect: Some(Box::new(|_, to| to.ends_with(".in"))),
        connect: Some(Box::new(move |from, to, change| {
            recorded
                .borrow_mut()
                .push((from.to_string(), to.to_string(), change.reason));
            true
        })),
        point: Some(Box::new(|point| Point {
            x: point.x / 2.0,
            y: point.y / 2.0,
        })),
        ..Default::default()
    });
    assert!(connect.start("out", &ports));
    assert_eq!(connect.role("out"), Some(ConnectRole::Source));
    assert_eq!(connect.role("east.in"), Some(ConnectRole::Candidate));
    assert!(connect.key_down(&connection_key("down"), &ports));
    assert!(connect.key_down(&connection_key("left"), &ports));
    assert_eq!(connect.role("south.in"), Some(ConnectRole::Target));
    assert_eq!(
        connect.draft().unwrap().point(),
        Point { x: 50.0, y: 100.0 }
    );
    assert!(connect.key_down(&connection_key("right"), &ports));
    assert!(connect.key_down(&connection_key("enter"), &ports));
    assert!(!connect.active());

    connect.pointer_down(pointer(100.0, 50.0), "out", &ports);
    connect.pointer_move(pointer(272.0, 50.0));
    assert_eq!(connect.role("east.in"), Some(ConnectRole::Target));
    assert!(connect.pointer_up(pointer(272.0, 50.0), None));
    assert_eq!(
        *connections.borrow(),
        [
            (
                "out".to_string(),
                "east.in".to_string(),
                ConnectReason::ConnectKey
            ),
            (
                "out".to_string(),
                "east.in".to_string(),
                ConnectReason::Drag
            ),
        ]
    );
}

#[test]
fn connect_escape_clears_roles_without_committing() {
    let ports = [
        part("out", rect(0., 0., 10., 10.)),
        part("in", rect(30., 0., 40., 10.)),
    ];
    let mut connect = create_connect(ConnectOptions {
        connect: Some(Box::new(|_, _, _| panic!("Escape must not connect"))),
        ..Default::default()
    });
    assert!(connect.start("out", &ports));
    assert_eq!(connect.role("out"), Some(ConnectRole::Source));
    assert_eq!(connect.role("in"), Some(ConnectRole::Candidate));
    assert!(connect.key_down(&connection_key("escape"), &ports));
    assert!(connect.draft().is_none());
    assert_eq!(connect.role("out"), None);
}

#[test]
fn connect_pointer_abort_clears_the_draft_and_blocks_stale_release() {
    let ports = [
        part("out", rect(0., 0., 10., 10.)),
        part("in", rect(30., 0., 40., 10.)),
    ];
    let writes = Rc::new(RefCell::new(Vec::new()));
    let observed = writes.clone();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let connected = commits.clone();
    let mut connect = create_connect(ConnectOptions {
        draft: Some(record_draft(move |draft| {
            observed.borrow_mut().push(draft.cloned())
        })),
        connect: Some(Box::new(move |from, to, _| {
            connected
                .borrow_mut()
                .push((from.to_owned(), to.to_owned()));
            true
        })),
        ..Default::default()
    });
    let sample = |id, x| Pointer {
        id,
        kind: PointerKind::Touch,
        primary: id == 1,
        ..pointer(x, 5.)
    };
    assert!(connect.pointer_down(sample(1, 5.), "out", &ports));
    connect.pointer_move(sample(1, 35.));
    assert_eq!(connect.role("in"), Some(ConnectRole::Target));
    assert!(!connect.pointer_down(sample(2, 35.), "in", &ports));
    assert!(!connect.pointer_up(sample(2, 35.), None));
    connect.cancel();
    assert!(!connect.active());
    assert_eq!(writes.borrow().last(), Some(&None));
    assert_eq!(connect.role("out"), None);
    connect.pointer_move(sample(1, 35.));
    assert!(!connect.pointer_up(sample(1, 35.), None));
    assert!(commits.borrow().is_empty());

    assert!(connect.pointer_down(sample(1, 5.), "out", &ports));
    connect.pointer_move(sample(1, 35.));
    assert!(connect.pointer_up(sample(1, 35.), None));
    assert_eq!(
        commits.borrow().as_slice(),
        [("out".to_owned(), "in".to_owned())]
    );
}

#[test]
fn connect_keyboard_requires_an_eligible_target() {
    let ports = [
        part("out", rect(0., 0., 10., 10.)),
        part("in", rect(30., 0., 40., 10.)),
    ];
    let mut connect = create_connect(ConnectOptions {
        can_connect: Some(Box::new(|_, _| false)),
        ..Default::default()
    });
    assert!(!connect.start("out", &ports));
    assert!(connect.draft().is_none());
}

#[test]
fn movement_alt_arrows_use_fractional_grid() {
    let mut movement = create_move(
        Positions::from([("a".into(), Point { x: 4.5, y: 0.0 })]),
        MoveOptions {
            step: Some(Box::new(|| 0.5)),
            ..Default::default()
        },
    );
    for stroke in ["alt-right", "alt-right", "alt-down"] {
        assert!(movement.key_down(&key(stroke), "a"));
    }
    assert_eq!(movement.positions()["a"], Point { x: 5.5, y: 0.5 });
}

#[test]
fn movement_snap_guides_and_pointer_modifiers_reach_the_drop() {
    let guide = SnapGuide {
        x1: 100.0,
        y1: 0.0,
        x2: 100.0,
        y2: 50.0,
    };
    for alt in [false, true] {
        let mut movement = create_move(
            Positions::from([("a".into(), Point::default())]),
            MoveOptions {
                snap: Some(Box::new(move |mut offset, _, event| {
                    let guides = if !event.modifiers.alt && (offset.x - 100.0).abs() < 8.0 {
                        offset.x = 100.0;
                        Some(vec![guide])
                    } else {
                        None
                    };
                    MoveSnap { offset, guides }
                })),
                ..Default::default()
            },
        );
        let release = pointer(95.0, if alt { 0.0 } else { 20.0 });
        let mut sample = release;
        sample.modifiers.alt = alt;
        assert!(movement.pointer_down(pointer(0.0, 0.0), "a"));
        movement.pointer_move(sample);
        let expected = Point {
            x: if alt { 95.0 } else { 100.0 },
            y: release.position.y,
        };
        assert_eq!(movement.draft().unwrap().keys, ["a"]);
        assert_eq!(movement.draft().unwrap().offset(), expected);
        assert_eq!(
            movement.draft().unwrap().guides,
            (!alt).then(|| vec![guide])
        );
        assert!(movement.pointer_up(release));
        assert_eq!(movement.positions()["a"], expected);
    }
}

#[test]
fn movement_escape_clears_draft_without_committing() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    let mut movement = create_move(
        Positions::from([("a".into(), Point::default())]),
        MoveOptions {
            on_draft_change: Some(Box::new(move |draft, _| {
                seen.borrow_mut().push(draft.map(|draft| draft.offset()));
            })),
            ..Default::default()
        },
    );
    assert!(movement.pointer_down(pointer(0.0, 0.0), "a"));
    movement.pointer_move(pointer(40.0, 0.0));
    assert!(movement.key_down(&key("escape"), "a"));
    assert!(movement.draft().is_none());
    assert_eq!(
        events.borrow().as_slice(),
        [
            Some(Point::default()),
            Some(Point { x: 40.0, y: 0.0 }),
            None,
        ]
    );
    assert!(!movement.pointer_up(pointer(40.0, 0.0)));
    assert_eq!(movement.positions()["a"], Point::default());
}

#[test]
fn preview_escape_clears_and_ignores_chosen_or_disabled_options() {
    let mut preview = create_preview(PreviewOptions {
        disabled: Some(Box::new(|key| key == "off")),
        ..preview_options()
    });
    let details = Change::new(PreviewReason::Imperative, None);
    assert!(preview.show(Some("dark"), details));
    assert!(preview.key_down(&key("escape"), "dark"));
    assert_eq!(preview.current(), None);
    assert_eq!(preview.value().as_deref(), Some("light"));
    assert!(!preview.show(Some("light"), details));
    assert!(!preview.show(Some("off"), details));
}

#[test]
fn area_keyboard_moves_each_axis_on_its_decimal_grid() {
    let axis = || AreaAxis {
        step: 0.1,
        ..Default::default()
    };
    let mut area = create_area(AreaOptions {
        x: Some(Box::new(axis)),
        y: Some(Box::new(axis)),
        ..area_options(Point { x: 0.5, y: 0.5 })
    });
    for stroke in ["right", "up", "up"] {
        assert!(area.keydown(&key(stroke), false, false));
    }
    assert_eq!(area.value(), Point { x: 0.6, y: 0.7 });
    assert!(area.keydown(&key("shift-down"), false, false));
    assert_eq!(area.value().y, 0.0);
    assert!(area.keydown(&key("end"), false, false));
    assert_eq!(area.value().x, 1.0);
}

#[test]
fn area_delivers_track_drag_and_keyboard_reasons_to_change_and_commit() {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let commits = Rc::new(RefCell::new(Vec::new()));
    let change_events = changes.clone();
    let commit_events = commits.clone();
    let mut options = area_options(Point { x: 0.5, y: 0.5 });
    let mut area = create_area(AreaOptions {
        x: Some(Box::new(|| AreaAxis {
            step: 0.1,
            label: Some("Saturation".into()),
            ..Default::default()
        })),
        y: Some(Box::new(|| AreaAxis {
            step: 0.1,
            label: Some("Brightness".into()),
            ..Default::default()
        })),
        set: Box::new(move |value, details| {
            change_events.borrow_mut().push(details.reason);
            (options.set)(value, details)
        }),
        on_commit: Some(Box::new(move |_, details| {
            commit_events.borrow_mut().push(details.reason);
        })),
        ..options
    });
    let surface = rect(0.0, 0.0, 200.0, 100.0);
    let press = pointer(50.0, 20.0);
    let end = pointer(150.0, 80.0);
    assert!(area.pointerdown(press, surface, false));
    assert_eq!(area.value(), Point { x: 0.3, y: 0.8 });
    assert_eq!(area.thumb_attrs().role, gpui::accesskit::Role::Slider);
    assert_eq!(area.thumb_attrs().text, "Saturation 30%, Brightness 80%");
    assert_eq!(area.thumb_style().top, 0.2);
    area.pointer_up(press);
    assert!(area.pointerdown(press, surface, false));
    area.pointer_move(end, surface, false);
    area.pointer_up(end);
    assert!(area.keydown(&key("right"), false, false));
    let expected = [
        AreaReason::TrackPress,
        AreaReason::Drag,
        AreaReason::StepKey,
    ];
    assert_eq!(*changes.borrow(), expected);
    assert_eq!(*commits.borrow(), expected);
}

#[test]
fn preview_escape_during_scrub_reports_the_last_pointer_and_ignores_release() {
    let field = Rc::new(RefCell::new(None));
    let mut preview = create_preview(PreviewOptions {
        key: Some(field.clone()),
        set: Some(Box::new(move |preview, details| {
            if preview.is_none() {
                assert_eq!(details.reason, PreviewReason::FocusOut);
                assert!(
                    matches!(details.event, Some(Input::Pointer(event)) if event.position == pointer(35.,30.).position)
                );
            }
            field.replace(preview);
            true
        })),
        ..preview_options()
    });
    let dark = part("dark", rect(0.0, 0.0, 50.0, 50.0));
    let within_dark = pointer(25.0, 25.0);
    assert!(preview.pointer_down(within_dark, "dark", &[dark]));
    preview.pointer_move(pointer(35., 30.));
    assert_eq!(preview.current().as_deref(), Some("dark"));
    assert!(preview.key_down(&key("escape"), "dark"));
    assert!(!preview.dragging());
    assert_eq!(preview.current(), None);
    assert!(!preview.pointer_up(within_dark));
    assert_eq!(preview.value().as_deref(), Some("light"));
}

#[test]
fn movement_group_imperative_and_keyboard_changes_report_once_per_input() {
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let recorded = reasons.clone();
    let mut movement = create_move(
        Positions::from([
            ("a".into(), Point::default()),
            ("b".into(), Point { x: 200.0, y: 0.0 }),
            ("c".into(), Point { x: 20.0, y: 150.0 }),
        ]),
        MoveOptions {
            step: Some(Box::new(|| 10.0)),
            large_step: Some(Box::new(|| 50.0)),
            set: Some(Box::new(move |_, details| {
                recorded.borrow_mut().push(details.reason);
                true
            })),
            ..Default::default()
        },
    );
    assert!(movement.key_down(&key("alt-right"), "a"));
    assert_eq!(movement.positions()["a"], Point { x: 10.0, y: 0.0 });
    assert!(movement.key_down(&key("alt-shift-down"), "a"));
    assert_eq!(movement.positions()["a"], Point { x: 10.0, y: 50.0 });
    assert_eq!(
        *reasons.borrow(),
        [MoveReason::MoveKey, MoveReason::MoveKey]
    );
    movement.sync_positions(Positions::from([
        ("a".into(), Point::default()),
        ("b".into(), Point { x: 200.0, y: 0.0 }),
        ("c".into(), Point { x: 20.0, y: 150.0 }),
    ]));
    assert!(movement.move_by(&["a".into(), "c".into()], Point { x: 5.0, y: -5.0 }));
    assert_eq!(movement.positions()["a"], Point { x: 5.0, y: -5.0 });
    assert_eq!(movement.positions()["b"], Point { x: 200.0, y: 0.0 });
    assert_eq!(movement.positions()["c"], Point { x: 25.0, y: 145.0 });
    assert_eq!(reasons.borrow().last(), Some(&MoveReason::Imperative));
}

#[test]
fn movement_uses_the_first_touch_before_and_after_the_drag_threshold() {
    for second_after_threshold in [false, true] {
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let recorded = reasons.clone();
        let mut movement = create_move(
            Positions::from([
                ("a".into(), Point::default()),
                ("b".into(), Point { x: 200.0, y: 0.0 }),
            ]),
            MoveOptions {
                step: Some(Box::new(|| 10.0)),
                set: Some(Box::new(move |_, details| {
                    recorded.borrow_mut().push(details.reason);
                    true
                })),
                ..Default::default()
            },
        );
        let touch = |id, x, y| Pointer {
            kind: PointerKind::Touch,
            id,
            primary: id == 1,
            ..pointer(x, y)
        };
        assert!(movement.pointer_down(touch(1, 10.0, 10.0), "a"));
        if second_after_threshold {
            movement.pointer_move(touch(1, 14.0, 16.0));
            assert_eq!(movement.style("a"), Some(Point { x: 4.0, y: 6.0 }));
            assert_eq!(movement.style("b"), None);
            movement.pointer_move(touch(1, 40.0, 10.0));
        }
        assert!(!movement.pointer_down(touch(2, 210.0, 10.0), "b"));
        assert!(!movement.pointer_up(touch(2, 210.0, 10.0)));
        assert!(reasons.borrow().is_empty());

        movement.pointer_move(touch(1, 40.0, 10.0));
        assert_eq!(movement.draft().unwrap().keys, ["a"]);
        assert_eq!(movement.style("a"), Some(Point { x: 30.0, y: 0.0 }));
        assert_eq!(movement.style("b"), None);
        movement.pointer_move(touch(1, 60.0, 30.0));
        assert!(movement.pointer_up(touch(1, 60.0, 30.0)));
        assert_eq!(movement.positions()["a"], Point { x: 50.0, y: 20.0 });
        assert!(movement.draft().is_none());
        assert_eq!(*reasons.borrow(), [MoveReason::Drag]);
    }
}

#[test]
fn bound_move_rebases_on_the_owner_and_clears_the_draft_before_commit() {
    let field = Rc::new(RefCell::new(Positions::from([(
        "a".to_string(),
        Point { x: 4., y: 6. },
    )])));
    let reader = field.clone();
    let writer = field.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let changes = log.clone();
    let before_commit = log.clone();
    let mut movement = create_move(
        Default::default(),
        MoveOptions {
            key: Some(Box::new(move || reader.borrow().clone())),
            draft: Some(record_draft::<MoveDraft>(move |draft| {
                changes.borrow_mut().push(draft.map(|d| d.dx))
            })),
            set: Some(Box::new(move |positions, _| {
                *writer.borrow_mut() = positions;
                assert_eq!(before_commit.borrow().last(), Some(&None));
                true
            })),
            ..Default::default()
        },
    );
    assert!(movement.pointer_down(pointer(0., 0.), "a"));
    movement.pointer_move(pointer(8., 0.));
    field.borrow_mut().get_mut("a").unwrap().x = 40.;
    assert!(movement.pointer_up(pointer(8., 0.)));
    assert_eq!(movement.positions()["a"].x, 48.);
    assert_eq!(*log.borrow(), [Some(0.), Some(8.), None]);
}

#[gpui::test]
fn preview_uses_the_named_slot_and_clears_its_native_field(cx: &mut gpui::TestAppContext) {
    use gpui::{Bounds, point, px, size};
    let field = Rc::new(RefCell::new(None));
    let mut preview = create_preview(PreviewOptions {
        key: Some(field.clone()),
        slot: Some("choice"),
        ..preview_options()
    });
    let parts = crate::kernel::Parts::default();
    let _handles = cx.update(|app| {
        [("red", 0.), ("blue", 10.)].map(|(key, x)| {
            let h = parts.ensure("choice", &key.into(), app);
            h.measure(Bounds::new(point(px(x), px(0.)), size(px(10.), px(10.))));
            h.lease()
        })
    });
    assert!(preview.pointerdown(pointer(5., 5.), "red", &parts));
    assert_eq!(field.borrow().as_deref(), Some("red"));
    preview.pointer_move(pointer(15., 5.));
    assert_eq!(field.borrow().as_deref(), Some("blue"));
    assert!(preview.pointer_up(pointer(15., 5.)));
    assert!(field.borrow().is_none());
    assert_eq!(preview.value().as_deref(), Some("blue"));
}

fn resize_start() -> ResizeBox {
    ResizeBox {
        x: 10.,
        y: 20.,
        width: 100.,
        height: 50.,
    }
}

#[test]
fn resize_shift_on_edge_scales_about_the_other_axis_center() {
    let mut resize = create_resize([("a".into(), resize_start())]);
    assert!(resize.pointerdown("a", ResizeHandle::E, pointer(0., 0.)));
    let mut event = pointer(40., 0.);
    event.modifiers.shift = true;
    assert!(resize.drag(event));
    assert_eq!(
        resize.r#box("a"),
        Some(ResizeBox {
            y: 10.,
            width: 140.,
            height: 70.,
            ..resize_start()
        })
    );
}

#[test]
fn resize_publishes_start_before_snap_and_clear_before_grid_and_set() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let record = || {
        let log = log.clone();
        move |s: &'static str| log.borrow_mut().push(s)
    };
    let (write, notify, snap, grid, set) = (record(), record(), record(), record(), record());
    let mut resize = create_resize(ResizeOptions {
        boxes: [("a".into(), resize_start())].into(),
        draft: Some(record_draft(move |draft| {
            write(if draft.is_some() { "write" } else { "clear" })
        })),
        on_draft_change: Some(Rc::new(move |draft, _| {
            notify(if draft.is_some() { "notify" } else { "end" })
        })),
        snap: Some(Rc::new(move |_, _| snap("snap"))),
        step: Some(Rc::new(move || {
            grid("grid");
            1.
        })),
        set: Some(Rc::new(move |_, _| {
            set("set");
            false
        })),
        ..Default::default()
    });
    assert!(resize.pointerdown("a", ResizeHandle::E, pointer(0., 0.)));
    assert!(resize.drag(pointer(5., 0.)));
    resize.drag(pointer(5., 2.));
    assert!(resize.finish_drag(pointer(5., 2.)).is_none());
    assert_eq!(resize.r#box("a"), Some(resize_start()));
    assert_eq!(
        *log.borrow(),
        [
            "write", "notify", "snap", "write", "notify", "snap", "write", "notify", "clear",
            "end", "grid", "set"
        ]
    );
}

#[test]
fn dropping_move_clears_the_owner_draft_with_the_press_sample() {
    let events = Rc::new(RefCell::new(Vec::new()));
    let observed = events.clone();
    let mut movement = create_move(
        Default::default(),
        MoveOptions {
            on_draft_change: Some(Box::new(move |draft, event| {
                observed
                    .borrow_mut()
                    .push((draft.is_some(), event.position.x))
            })),
            ..Default::default()
        },
    );
    movement.pointer_down(pointer(2., 0.), "a");
    movement.pointer_move(pointer(6., 0.));
    drop(movement);
    assert_eq!(*events.borrow(), [(true, 6.), (true, 6.), (false, 2.)]);
}

#[test]
fn resize_commands_keep_owner_state_and_announce_only_accepted_proposals() {
    let boxes = Rc::new(RefCell::new(std::collections::BTreeMap::from([(
        "a".into(),
        resize_start(),
    )])));
    let reader = boxes.clone();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let seen = proposals.clone();
    let messages = Rc::new(RefCell::new(Vec::new()));
    let spoken = messages.clone();
    let mut resize = create_resize(ResizeOptions {
        read_boxes: Some(Rc::new(move || reader.borrow().clone())),
        step: Some(Rc::new(|| 4.)),
        disabled: Some(Rc::new(|key| key == "locked")),
        label: Some(Rc::new(|_| "Frame".into())),
        announce: Some(Rc::new(move |message, priority| {
            spoken.borrow_mut().push((message, priority))
        })),
        set: Some(Rc::new(move |next, details| {
            let Some(Input::Key(event)) = details.event else {
                panic!("expected keyboard input")
            };
            seen.borrow_mut()
                .push((details.reason, event.key.clone(), next.clone()));
            event.modifiers.shift
        })),
        ..Default::default()
    });
    for name in ["alt-right", "cmd-right", "ctrl-right", "down", "end"] {
        assert!(!resize.keydown(&key(name), "a", ResizeHandle::E).0);
    }
    boxes.borrow_mut().insert("locked".into(), resize_start());
    for id in ["locked", "missing"] {
        assert!(resize.keydown(&key("right"), id, ResizeHandle::E).0);
        assert!(!resize.keydown(&key("home"), id, ResizeHandle::E).0);
        assert!(
            resize
                .resize_by(id, ResizeHandle::E, Point { x: 12., y: 0. })
                .is_none()
        );
    }
    assert!(proposals.borrow().is_empty());
    assert!(resize.pointerdown("a", ResizeHandle::E, pointer(0., 0.)));
    assert!(resize.drag(pointer(10., 0.)));
    assert!(
        resize
            .keydown(&key("right"), "a", ResizeHandle::E)
            .1
            .is_none()
    );
    assert!(messages.borrow().is_empty());
    assert!(
        resize
            .keydown(&key("shift-right"), "a", ResizeHandle::E)
            .1
            .is_some()
    );
    assert_eq!(resize.r#box("a").unwrap().width, 110.);
    assert_eq!(resize.box_style("a"), Some(resize_start()));
    assert_eq!(
        *messages.borrow(),
        [(
            "Frame resized to 140 by 50.".into(),
            AnnouncementPriority::Assertive
        )]
    );
    let proposals = proposals.borrow();
    assert_eq!(proposals.len(), 2);
    assert_eq!(proposals[0].0, ResizeReason::ResizeKey);
    assert_eq!(proposals[0].1, "right");
    assert_eq!(proposals[0].2["a"].width, 104.);
    assert_eq!(proposals[1].2["locked"], resize_start());
    *boxes.borrow_mut() = proposals[1].2.clone();
    assert!(resize.keydown(&key("escape"), "a", ResizeHandle::E).0);
    let fresh = create_resize(boxes.borrow().clone());
    assert_eq!(resize.r#box("a"), fresh.r#box("a"));
    assert_eq!(resize.r#box("a").unwrap().width, 140.);
}

#[test]
fn resize_filters_presses_recovers_lost_release_and_clears_on_drop() {
    let cleared = Rc::new(RefCell::new(Vec::new()));
    let events = cleared.clone();
    let mut resize = create_resize(ResizeOptions {
        boxes: [("a".into(), resize_start())].into(),
        on_draft_change: Some(Rc::new(move |draft, event| {
            if draft.is_none() {
                events.borrow_mut().push(event.position.x);
            }
        })),
        ..Default::default()
    });
    let down = pointer(2., 0.);
    let foreign = Pointer {
        id: 2,
        kind: PointerKind::Touch,
        ..down
    };
    for invalid in [
        Pointer {
            prevented: true,
            ..down
        },
        Pointer {
            main_button: false,
            ..down
        },
        Pointer {
            primary: false,
            ..foreign
        },
    ] {
        assert!(!resize.surface_pointerdown("a", Point::default(), invalid));
    }
    assert!(resize.pointerdown("a", ResizeHandle::N, down));
    assert!(!resize.keydown(&key("escape"), "a", ResizeHandle::N).0);
    assert!(resize.drag(pointer(12., 4.)));
    assert!(!resize.pointer_cancel(foreign));
    assert!(!resize.pointerdown("a", ResizeHandle::N, foreign));
    assert!(resize.pointerdown("a", ResizeHandle::E, pointer(8., 0.)));
    assert!(resize.draft().is_none());
    assert!(resize.drag(pointer(15., 0.)));
    assert!(resize.pointer_cancel(pointer(16., 0.)));
    assert!(resize.pointerdown("a", ResizeHandle::E, pointer(20., 0.)));
    assert!(resize.drag(pointer(24., 0.)));
    drop(resize);
    assert_eq!(*cleared.borrow(), [2., 16., 20.]);
}

#[test]
fn movement_reads_live_controlled_positions_and_cancels_only_the_owner() {
    let owner = Rc::new(RefCell::new(Positions::default()));
    let reader = owner.clone();
    let mut movement = create_move(
        Default::default(),
        MoveOptions {
            key: Some(Box::new(move || reader.borrow().clone())),
            set: Some(Box::new(|_, _| true)),
            ..Default::default()
        },
    );
    owner
        .borrow_mut()
        .insert("a".into(), Point { x: 40., y: 0. });
    assert!(movement.move_to("a", Point { x: 65., y: 0. }));
    assert_eq!(movement.positions()["a"].x, 40.);
    assert!(movement.pointer_down(pointer(1., 1.), "a"));
    movement.pointer_move(pointer(6., 1.));
    assert!(!movement.pointer_cancel(Pointer {
        id: 2,
        ..pointer(6., 1.)
    }));
    assert!(movement.dragging("a"));
    assert!(movement.pointer_cancel(pointer(6., 1.)));
    assert!(!movement.pointer_up(pointer(8., 1.)));
    assert_eq!(movement.positions()["a"].x, 40.);
}
