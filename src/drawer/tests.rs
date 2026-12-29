use super::*;

impl<P, R> DrawerController<P, R> {
    pub(super) fn popup(&self) -> crate::popups::PopupController<P, R> {
        self.link.current().expect("mounted drawer")
    }
    pub(super) fn model(&self) -> Rc<Model> {
        self.popup().drawer().unwrap()
    }
}
use crate::popups::{PopupOpenOptions, PopupResultReason};
use crate::{
    kernel::ChangeSource,
    testing::{Mounted, mount},
};
use gpui::{
    BackGestureEvent, BackGesturePhase, Context, FocusHandle, Render, TestAppContext, div,
    prelude::*, px,
};

const SMALL: SnapPoint = SnapPoint::Px(120.);
const LARGE: SnapPoint = SnapPoint::Px(300.);
fn options() -> DrawerOptions {
    DrawerOptions {
        snap_points: vec![SMALL, LARGE],
        modal_above: Some(SMALL),
        ..Default::default()
    }
}

struct View {
    root: Drawer,
    panel: FocusHandle,
    height: f32,
    taps: Rc<Cell<usize>>,
    has_handle: bool,
    rendered: Rc<RefCell<Option<DrawerContentState>>>,
    outlet: Rc<RefCell<Option<DrawerOutletState>>>,
}
impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = &self.root;
        let content = DrawerContent::bind(
            root,
            self.panel.clone(),
            DrawerContentProps {
                label: Some("Inspector".into()),
                description: Some("Inspect and adjust the visible items".into()),
                ..Default::default()
            },
            window,
            cx,
            |state, _, _| {
                self.rendered.replace(Some(state));
                let taps = self.taps.clone();
                let scroll = root.model.options.borrow().scroll.clone();
                div()
                    .w(px(340.))
                    .h(px(self.height))
                    .debug_selector(|| "drawer-panel".into())
                    .when(self.has_handle, |panel| {
                        panel.child(DrawerHandle::bind(root, "Resize", |_| {
                            div().debug_selector(|| "resize".into()).size(px(32.))
                        }))
                    })
                    .child(
                        div()
                            .id("nested-control")
                            .debug_selector(|| "nested-control".into())
                            .size(px(32.))
                            .on_mouse_down(gpui::MouseButton::Left, |_, w, _| w.prevent_default())
                            .on_click(move |_, _, _| taps.set(taps.get() + 1)),
                    )
                    .when_some(scroll, |panel, handle| {
                        panel.child(
                            div()
                                .id("list")
                                .debug_selector(|| "list".into())
                                .track_scroll(&handle)
                                .overflow_y_scroll()
                                .size(px(100.))
                                .child(div().h(px(600.))),
                        )
                    })
            },
        );
        let outlet = DrawerOutlet::bind(
            root,
            DrawerOutletProps {
                keyframes: DrawerKeyframes::from([(
                    "radius".into(),
                    vec!["0px".into(), "24px".into()],
                )]),
            },
            |state| {
                self.outlet.replace(Some(state));
                div()
            },
        );
        div()
            .size_full()
            .child(outlet)
            .children(DrawerBackdrop::bind(root, |_| div()))
            .children(content)
    }
}
fn show(cx: &mut TestAppContext, options: DrawerOptions) -> Mounted<View> {
    mount(cx, |w, cx| View {
        root: Drawer::new(options, w, cx),
        panel: cx.focus_handle(),
        height: 400.,
        taps: Rc::default(),
        has_handle: true,
        rendered: Rc::default(),
        outlet: Rc::default(),
    })
}
fn finish(v: &mut Mounted<View>) {
    v.context()
        .executor()
        .advance_clock(Duration::from_millis(800));
    v.settle();
}

#[gpui::test]
fn drawer_relayout_during_exit_keeps_the_closed_destination(cx: &mut TestAppContext) {
    let mut view = show(
        cx,
        DrawerOptions {
            default_open: true,
            default_snap_point: Some(LARGE),
            exit_duration: Duration::from_millis(600),
            ..options()
        },
    );
    let api = view.read(|view, _, _| view.root.api().clone());
    finish(&mut view);
    assert_eq!(api.model().extent.get(), 300.);
    view.context().update(|window, cx| {
        assert!(api.close(Default::default(), None, window, cx));
    });
    view.settle();
    let exiting_extent = api.model().extent.get();
    assert!(exiting_extent > 0. && exiting_extent < 300.);
    let entity = view.root().clone();
    entity.update(view.context(), |view, cx| {
        view.height = 340.;
        cx.notify();
    });
    view.settle();
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(180));
    view.settle();
    assert!(!api.is_open() && api.popup().state().mounted);
    assert!(api.model().extent.get() < exiting_extent);
    finish(&mut view);
    assert!(!api.popup().state().mounted);
}

#[gpui::test]
fn drawer_closed_destination_resets_only_after_exit_and_preserves_the_next_choice(
    cx: &mut TestAppContext,
) {
    let mut v = show(
        cx,
        DrawerOptions {
            exit_duration: Duration::from_millis(300),
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    assert_eq!(api.get_snap_point(), None);
    v.context().update(|w, cx| {
        assert!(api.set_snap_point(LARGE, None, w, cx));
        assert!(api.set_open(true, Default::default(), w, cx));
        assert_eq!(api.get_snap_point(), Some(LARGE));
    });
    v.settle();
    finish(&mut v);
    v.context().update(|w, cx| {
        assert!(api.close(Default::default(), None, w, cx));
        assert!(api.popup().state().mounted);
        assert_eq!(api.get_snap_point(), Some(LARGE));
    });
    finish(&mut v);
    assert_eq!(api.get_snap_point(), None);
    v.context().update(|w, cx| {
        assert!(api.set_open(true, Default::default(), w, cx));
        assert_eq!(api.get_snap_point(), Some(SMALL));
    });
    v.settle();
    v.context().update(|w, cx| {
        api.close(Default::default(), None, w, cx);
        assert!(api.set_snap_point(LARGE, None, w, cx));
    });
    finish(&mut v);
    assert_eq!(api.get_snap_point(), Some(LARGE));
    v.context()
        .update(|w, cx| api.set_open(true, Default::default(), w, cx));
    assert_eq!(api.get_snap_point(), Some(LARGE));
}

#[gpui::test]
fn drawer_controlled_open_uses_arriving_points_default_and_modality_atomically(
    cx: &mut TestAppContext,
) {
    for controlled in [false, true] {
        let mut v = show(
            cx,
            DrawerOptions {
                open: controlled.then_some(true),
                default_open: !controlled,
                ..options()
            },
        );
        v.read(|v, _, _| {
            let state = v.rendered.borrow();
            let state = state.as_ref().unwrap();
            assert_eq!(state.snap_point, Some(SMALL));
            assert!(state.open && state.interactive);
            assert_eq!(state.modal, Modal::None);
        });
    }
    let mut v = show(
        cx,
        DrawerOptions {
            open: Some(false),
            ..options()
        },
    );
    let entity = v.root().clone();
    entity.update_in(v.context(), |v, w, cx| {
        let api = v.root.api();
        assert!(!api.popup().state().mounted);
        assert_eq!(api.get_snap_point(), None);
        for default in [None, None, Some(LARGE)] {
            let next = DrawerOptions {
                open: Some(true),
                default_snap_point: default,
                ..options()
            };
            v.root.configure(next, w, cx);
            assert!(api.is_open());
            assert_eq!(api.get_snap_point(), Some(default.unwrap_or(SMALL)));
            assert_eq!(
                api.popup().state().modal,
                if default.is_none() {
                    Modal::None
                } else {
                    Modal::Full
                }
            );
            v.root.configure(
                DrawerOptions {
                    open: Some(false),
                    snap_points: vec![LARGE],
                    ..options()
                },
                w,
                cx,
            );
            assert_eq!(api.get_snap_point(), None);
        }
    });
}

#[gpui::test]
fn drawer_owner_controls_nullable_snap_and_refused_swipe_springs_to_accepted_point(
    cx: &mut TestAppContext,
) {
    for controlled in [true, false] {
        let heard = Rc::new(RefCell::new(Vec::new()));
        let report = heard.clone();
        let mut v = show(
            cx,
            DrawerOptions {
                default_open: true,
                default_snap_point: Some(if controlled { LARGE } else { SMALL }),
                snap_point: controlled.then_some(Some(SMALL)),
                on_snap_point_change: Some(Rc::new(move |value, details| {
                    report
                        .borrow_mut()
                        .push((value, details.reason, details.source));
                    if !controlled {
                        details.cancel();
                    }
                })),
                ..options()
            },
        );
        let api = v.read(|v, _, _| v.root.api().clone());
        assert_eq!(api.get_snap_point(), Some(SMALL));
        let grip = v.part("resize").unwrap();
        v.drag(
            grip,
            grip - gpui::point(px(0.), px(175.)),
            Default::default(),
        );
        assert_eq!(
            *heard.borrow(),
            [(
                LARGE,
                DrawerSnapPointChangeReason::Swipe,
                ChangeSource::Mouse
            )]
        );
        assert_eq!(api.get_snap_point(), Some(SMALL));
        assert_eq!(api.model().target(), 120.);
        finish(&mut v);
        assert_eq!(v.part("resize"), Some(grip));
        assert_eq!(api.popup().state().modal, Modal::None);
        v.context()
            .update(|w, cx| api.close(Default::default(), None, w, cx));
        finish(&mut v);
        assert_eq!(api.get_snap_point(), controlled.then_some(SMALL));
    }
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            snap_point: Some(None),
            ..options()
        },
    );
    assert_eq!(v.read(|v, _, _| v.root.api().get_snap_point()), None);
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            default_snap_point: Some(SMALL),
            snap_point: Some(Some(LARGE)),
            ..options()
        },
    );
    v.read(|v, _, _| {
        assert_eq!(v.root.api().get_snap_point(), Some(LARGE));
        assert_eq!(v.root.api().popup().state().modal, Modal::Full);
    });
}

#[gpui::test]
fn drawer_handle_cycles_steps_without_wrapping_and_back_collapses_before_dismissal(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            on_snap_point_change: Some(Rc::new(move |_, d| {
                log.borrow_mut().push((d.reason, d.source))
            })),
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    for point in [LARGE, SMALL] {
        let grip = v.part("resize").unwrap();
        v.click(grip, Default::default());
        assert_eq!(api.get_snap_point(), Some(point));
        finish(&mut v);
    }
    assert_eq!(
        changes.borrow()[0],
        (
            DrawerSnapPointChangeReason::HandlePress,
            ChangeSource::Mouse
        )
    );
    v.keys("down up up");
    assert_eq!(changes.borrow().len(), 3);
    assert_eq!(
        changes.borrow()[2],
        (
            DrawerSnapPointChangeReason::HandleKey,
            ChangeSource::Keyboard
        )
    );
    assert_eq!(api.get_snap_point(), Some(LARGE));
    finish(&mut v);
    assert_eq!(api.popup().state().modal, Modal::Full);
    v.read(|v, _, _| {
        assert!(v.rendered.borrow().as_ref().unwrap().expanded);
        assert_eq!(
            v.outlet.borrow().as_ref().unwrap().keyframes["radius"],
            "24px"
        );
    });
    v.keys("home");
    assert_eq!(api.get_snap_point(), Some(SMALL));
    v.keys("end");
    assert_eq!(api.get_snap_point(), Some(LARGE));
    for open in [true, false] {
        for phase in [BackGesturePhase::Started, BackGesturePhase::Committed] {
            v.context().simulate_event(BackGestureEvent {
                phase,
                ..Default::default()
            });
        }
        finish(&mut v);
        assert_eq!(api.is_open(), open);
        if open {
            assert_eq!(api.get_snap_point(), Some(SMALL));
            assert_eq!(api.popup().state().modal, Modal::None);
            assert_eq!(
                changes.borrow().last(),
                Some(&(DrawerSnapPointChangeReason::Back, ChangeSource::Touch))
            );
        }
    }
}

#[gpui::test]
fn drawer_logical_sides_and_keys_follow_the_physical_edge(cx: &mut TestAppContext) {
    use PhysicalSide::*;
    for (side, rtl, physical, key) in [
        (DrawerSide::Start, false, Left, "right"),
        (DrawerSide::InlineEnd, true, Left, "right"),
        (DrawerSide::End, false, Right, "left"),
        (DrawerSide::InlineStart, true, Right, "left"),
        (DrawerSide::Top, false, Top, "down"),
        (DrawerSide::Bottom, false, Bottom, "up"),
    ] {
        let mut v = show(
            cx,
            DrawerOptions {
                default_open: true,
                side,
                rtl,
                ..options()
            },
        );
        let api = v.read(|v, _, _| {
            assert_eq!(v.rendered.borrow().as_ref().unwrap().side, physical);
            v.root.api().clone()
        });
        v.keys(key);
        assert_eq!(api.get_snap_point(), Some(LARGE), "{side:?}");
        finish(&mut v);
        let center = v.part("drawer-panel").unwrap();
        let size = v.context().update(|w, _| w.viewport_size());
        match physical {
            Left => assert_eq!(center.x, px(130.)),
            Right => assert_eq!(center.x, size.width - px(130.)),
            Top => assert_eq!(center.y, px(100.)),
            Bottom => assert_eq!(center.y, size.height - px(100.)),
        }
    }
}

#[gpui::test]
fn drawer_reopening_the_same_payload_does_not_emit_a_second_change(cx: &mut TestAppContext) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut v = show(cx, options());
    v.context().update(|w, cx| {
        let drawer = Drawer::<&str>::new(
            DrawerOptions {
                on_payload_change: Some(Rc::new(move |value, details| {
                    log.borrow_mut().push((value.copied(), details.reason))
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        for _ in 0..2 {
            drop(drawer.api().open(
                PopupOpenOptions {
                    payload: Some("Ada"),
                    ..Default::default()
                },
                w,
                cx,
            ));
            drawer.api().close(Default::default(), None, w, cx);
        }
    });
    assert_eq!(
        *changes.borrow(),
        [(Some("Ada"), DrawerPayloadChangeReason::Imperative)]
    );
}

#[gpui::test]
fn drawer_reduced_motion_fades_at_rest_and_moves_without_overshoot(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    for driver in [DrawerDriver::Pointer, DrawerDriver::ScrollSnap] {
        let mut v = show(
            cx,
            DrawerOptions {
                driver,
                ..options()
            },
        );
        let api = v.read(|v, _, _| v.root.api().clone());
        v.context()
            .update(|w, cx| api.set_open(true, Default::default(), w, cx));
        v.settle();
        assert_eq!(api.model().extent.get(), 120.);
        assert!(api.model().opacity.get() < 1.);
        finish(&mut v);
        assert_eq!(api.model().opacity.get(), 1.);
        v.context()
            .update(|w, cx| api.set_snap_point(LARGE, None, w, cx));
        v.settle();
        assert!((120.0..300.0).contains(&api.model().extent.get()));
        finish(&mut v);
        assert_eq!(api.model().extent.get(), 300.);
        v.context()
            .update(|w, cx| api.close(Default::default(), None, w, cx));
        v.settle();
        assert!(api.popup().state().mounted);
        assert_eq!(api.model().extent.get(), 300.);
        assert!(api.model().opacity.get() < 1.);
        finish(&mut v);
        assert!(!api.popup().state().mounted);
        assert_eq!(api.model().extent.get(), 0.);
    }
}

#[gpui::test]
fn drawer_content_shrinks_flush_grows_smoothly_and_reports_a_merged_destination(
    cx: &mut TestAppContext,
) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            snap_points: vec![LARGE, SnapPoint::Content],
            on_snap_point_change: Some(Rc::new(move |p, d| log.borrow_mut().push((p, d.reason)))),
            ..Default::default()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    assert_eq!(api.model().extent.get(), 300.);
    let entity = v.root().clone();
    entity.update(v.context(), |v, cx| {
        v.height = 200.;
        cx.notify();
    });
    v.settle();
    assert_eq!(api.model().extent.get(), 200.);
    assert_eq!(api.get_snap_point(), Some(SnapPoint::Content));
    assert_eq!(
        *changes.borrow(),
        [(
            SnapPoint::Content,
            DrawerSnapPointChangeReason::ContentResize
        )]
    );
    entity.update(v.context(), |v, cx| {
        v.height = 500.;
        cx.notify();
    });
    v.settle();
    assert!(api.model().in_motion());
    finish(&mut v);
    assert_eq!(api.model().extent.get(), 500.);
    assert_eq!(changes.borrow().len(), 1);
}

#[gpui::test]
fn drawer_releases_an_active_drag_to_the_resized_detent(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            snap_points: vec![SMALL, LARGE, SnapPoint::Content],
            driver: DrawerDriver::Pointer,
            on_snap_point_change: Some(Rc::new(move |point, details| {
                recorded.borrow_mut().push((point, details.reason));
            })),
            ..Default::default()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let start = v.part("resize").unwrap();
    let end = start - gpui::point(px(0.), px(270.));
    touch(&mut v, Started, start);
    touch(&mut v, Moved, end);
    let dragged = api.model().extent.get();
    assert!(dragged > 350.);
    assert!(api.model().dragging.get());

    let entity = v.root().clone();
    entity.update(v.context(), |view, cx| {
        view.height = 200.;
        cx.notify();
    });
    v.settle();
    assert_eq!(api.model().extent.get(), dragged);
    assert_eq!(api.get_snap_point(), Some(SMALL));
    assert!(changes.borrow().is_empty());

    touch(&mut v, Ended, end);
    finish(&mut v);
    assert_eq!(api.get_snap_point(), Some(SnapPoint::Content));
    assert_eq!(api.model().extent.get(), 200.);
    assert_eq!(
        *changes.borrow(),
        [(SnapPoint::Content, DrawerSnapPointChangeReason::Swipe)]
    );
}

#[gpui::test]
fn drawer_scroll_snap_distinguishes_wheel_axis_idle_and_veto(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    for veto in [false, true] {
        let mut v = show(
            cx,
            DrawerOptions {
                default_open: true,
                driver: DrawerDriver::ScrollSnap,
                on_open_change: Some(Rc::new(move |open, d| {
                    assert!(!open);
                    assert_eq!(d.reason, DrawerOpenChangeReason::Swipe);
                    assert_eq!(d.source, ChangeSource::Mouse);
                    if veto {
                        d.cancel();
                    }
                })),
                ..options()
            },
        );
        let api = v.read(|v, _, _| v.root.api().clone());
        let position = v.part("resize").unwrap();
        let wheel = |v: &mut Mounted<View>, x, y| {
            v.context().simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
                source: ScrollSource::Pointer,
                modifiers: Default::default(),
                touch_phase: TouchPhase::Moved,
            })
        };
        wheel(&mut v, 200., 10.);
        assert_eq!(api.model().extent.get(), 120.);
        wheel(&mut v, 0., 25.);
        finish(&mut v);
        finish(&mut v);
        assert_eq!(api.model().extent.get(), 120.);
        wheel(&mut v, 0., 119.);
        v.settle();
        assert!(api.is_open());
        finish(&mut v);
        finish(&mut v);
        assert_eq!(api.is_open(), veto);
        assert_eq!(api.model().extent.get(), if veto { 120. } else { 0. });
    }
}

#[gpui::test]
fn drawer_nested_escape_and_parent_close_follow_the_topmost_layer(cx: &mut TestAppContext) {
    struct Nested {
        parent: Drawer,
        child: Drawer,
        p: FocusHandle,
        c: FocusHandle,
        depth: usize,
    }
    impl Render for Nested {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let parent = DrawerContent::bind(
                &self.parent,
                self.p.clone(),
                Default::default(),
                w,
                cx,
                |s, _, _| {
                    self.depth = s.stack;
                    div().size(px(350.))
                },
            );
            let child = DrawerContent::bind(
                &self.child,
                self.c.clone(),
                Default::default(),
                w,
                cx,
                |s, _, _| {
                    if s.open {
                        assert!(s.nested);
                    }
                    div().size(px(150.))
                },
            );
            div().size_full().children(parent).children(child)
        }
    }
    let mut v = mount(cx, |w, cx| {
        let parent = Drawer::<()>::new(
            DrawerOptions {
                default_open: true,
                ..Default::default()
            },
            w,
            cx,
        );
        let child = Drawer::<()>::new(Default::default(), w, cx);
        child.set_parent(parent.api());
        Nested {
            parent,
            child,
            p: cx.focus_handle(),
            c: cx.focus_handle(),
            depth: 0,
        }
    });
    let (parent, child) = v.read(|v, _, _| (v.parent.api().clone(), v.child.api().clone()));
    v.context()
        .update(|w, cx| child.set_open(true, Default::default(), w, cx));
    v.settle();
    assert_eq!(v.read(|v, _, _| v.depth), 1);
    v.keys("escape");
    v.settle();
    assert!(!child.is_open() && parent.is_open());
    v.context().update(|w, cx| {
        child.set_open(true, Default::default(), w, cx);
        parent.close(Default::default(), None, w, cx);
    });
    assert!(!child.is_open() && !parent.is_open());
}

fn touch(v: &mut Mounted<View>, phase: gpui::TouchPhase, position: gpui::Point<Pixels>) {
    v.context().simulate_event(gpui::TouchEvent {
        id: gpui::TouchId(1),
        position,
        phase,
        ..Default::default()
    });
    v.settle();
}

#[gpui::test]
fn drawer_native_taps_reach_buttons_and_child_drags_leave_the_sheet_alone(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let child = v.part("nested-control").unwrap();
    touch(&mut v, Started, child);
    touch(&mut v, Ended, child);
    assert_eq!(v.read(|v, _, _| v.taps.get()), 1);
    v.drag(
        child,
        child - gpui::point(px(0.), px(180.)),
        Default::default(),
    );
    assert_eq!(api.get_snap_point(), Some(SMALL));
    let handle = v.part("resize").unwrap();
    touch(&mut v, Started, handle);
    touch(&mut v, Ended, handle);
    assert_eq!(api.get_snap_point(), Some(LARGE));
    assert!(api.model().in_motion());
    for distance in [0., 180.] {
        let child = v.part("nested-control").unwrap();
        v.drag(
            child,
            child + gpui::point(px(0.), px(distance)),
            Default::default(),
        );
        assert!(api.model().in_motion());
    }
    finish(&mut v);
    assert_eq!(api.get_snap_point(), Some(LARGE));
    assert_eq!(api.model().extent.get(), 300.);
}

#[gpui::test]
fn drawer_touch_scroll_expands_then_scrolls_the_registered_viewport(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let handle = gpui::ScrollHandle::new();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let recorded = changes.clone();
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            scroll_handle: Some(handle.clone()),
            on_snap_point_change: Some(Rc::new(move |value, details| {
                recorded
                    .borrow_mut()
                    .push((value, details.reason, details.source));
            })),
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let describe = |view: &mut Mounted<View>| {
        let tree = view.accessibility_tree().unwrap();
        assert!(
            tree["nodes"].as_object().unwrap().values().any(|node| {
                node["aria"]["role"] == "Dialog"
                    && node["aria"]["label"] == "Inspector"
                    && node["aria"]["description"] == "Inspect and adjust the visible items"
            }),
            "{tree}"
        );
    };
    assert_eq!(api.popup().state().modal, Modal::None);
    describe(&mut v);
    for distance in [160., 30.] {
        let start = v.part("list").unwrap() - gpui::point(px(0.), px(30.));
        let end = start - gpui::point(px(0.), px(distance));
        touch(&mut v, Started, start);
        touch(&mut v, Moved, end);
        touch(&mut v, Ended, end);
        finish(&mut v);
        assert_eq!(api.get_snap_point(), Some(LARGE));
        assert_eq!(api.popup().state().modal, Modal::Full);
        describe(&mut v);
        if distance == 160. {
            assert_eq!(handle.offset().y, px(0.));
        } else {
            assert!(handle.offset().y < px(0.));
        }
    }
    assert_eq!(
        *changes.borrow(),
        [(
            LARGE,
            DrawerSnapPointChangeReason::Swipe,
            ChangeSource::Touch
        )]
    );
}

#[test]
fn drawer_option_fixture_covers_each_native_setting_and_slot() {
    let mut names = dialog::shared_schema()
        .fields
        .keys()
        .copied()
        .collect::<Vec<_>>();
    names.extend([
        "side",
        "modal",
        "closeOnOutsidePress",
        "snapPoints",
        "snapPoint",
        "defaultSnapPoint",
        "onSnapPointChange",
        "modalAbove",
        "driver",
        "expandOnScroll",
        "physics",
    ]);
    names.sort_unstable();
    assert_eq!(
        DrawerPrimitive::options()
            .fields
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        names
    );
    assert_eq!(
        DrawerPrimitive::slots(),
        [
            "trigger",
            "title",
            "description",
            "close",
            "shortcut",
            "backdrop",
            "viewport",
            "content",
            "handle",
            "outlet"
        ]
    );
}

#[gpui::test]
fn drawer_motion_starts_with_measured_content_and_retargets_before_rest(cx: &mut TestAppContext) {
    for driver in [DrawerDriver::Pointer, DrawerDriver::ScrollSnap] {
        let mut v = show(
            cx,
            DrawerOptions {
                driver,
                snap_points: vec![SnapPoint::Content],
                ..Default::default()
            },
        );
        let api = v.read(|v, _, _| v.root.api().clone());
        v.context().update(|w, cx| {
            api.set_open(true, Default::default(), w, cx);
            assert!(!api.model().in_motion());
            assert_eq!(api.model().extent.get(), 0.);
        });
        v.settle();
        assert!(api.model().in_motion());
        assert_eq!(api.model().target(), 400.);
        let root = v.root().clone();
        root.update(v.context(), |_, cx| cx.notify());
        v.settle();
        assert!(api.model().in_motion());
        assert_eq!(api.model().target(), 400.);
        root.update(v.context(), |view, cx| {
            view.height = 500.;
            cx.notify();
        });
        v.settle();
        assert!(api.model().in_motion());
        assert_eq!(api.model().target(), 500.);
        finish(&mut v);
        assert_eq!(api.model().extent.get(), 500.);
        assert_eq!(
            v.read(|v, _, _| v.outlet.borrow().as_ref().unwrap().offset),
            px(500.)
        );
        assert!(!api.model().in_motion());
    }
}

#[gpui::test]
fn drawer_programmatic_scroll_does_not_dismiss_after_inner_wheel_or_swipe(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    let handle = gpui::ScrollHandle::new();
    let mut v = show(
        cx,
        DrawerOptions {
            driver: DrawerDriver::ScrollSnap,
            default_open: true,
            default_snap_point: Some(LARGE),
            scroll_handle: Some(handle.clone()),
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let position = v.part("list").unwrap();
    for source in [None, Some(ScrollSource::Pointer), Some(ScrollSource::Touch)] {
        if let Some(source) = source {
            for (phase, dy) in [(TouchPhase::Started, -35.), (TouchPhase::Ended, 0.)] {
                v.context().simulate_event(ScrollEvent {
                    position,
                    source,
                    modifiers: Default::default(),
                    touch_phase: phase,
                    delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                });
            }
            finish(&mut v);
            assert!(handle.offset().y < px(0.));
        }
        handle.set_offset(point(px(0.), px(0.)));
        finish(&mut v);
        assert!(api.is_open());
        assert_eq!(api.model().extent.get(), 300.);
        assert_eq!(api.get_snap_point(), Some(LARGE));
    }
    let start = position + gpui::point(px(100.), px(0.));
    touch(&mut v, TouchPhase::Started, start);
    let end = start + gpui::point(px(0.), px(420.));
    touch(&mut v, TouchPhase::Moved, end);
    touch(&mut v, TouchPhase::Ended, end);
    assert!(!api.is_open());
}

#[gpui::test]
fn drawer_removing_handle_leaves_its_old_location_tappable(cx: &mut TestAppContext) {
    use gpui::TouchPhase::*;
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            ..options()
        },
    );
    let old = v.part("resize").unwrap();
    let entity = v.root().clone();
    entity.update(v.context(), |v, cx| {
        v.has_handle = false;
        cx.notify();
    });
    v.settle();
    assert_eq!(v.part("nested-control"), Some(old));
    touch(&mut v, Started, old);
    touch(&mut v, Ended, old);
    assert_eq!(v.read(|v, _, _| v.taps.get()), 1);
    assert_eq!(v.read(|v, _, _| v.root.api().get_snap_point()), Some(SMALL));
}

#[gpui::test]
fn drawer_new_snap_supersedes_pending_wheel_settle(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            driver: DrawerDriver::ScrollSnap,
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let position = v.part("resize").unwrap();
    v.context().simulate_event(ScrollEvent {
        position,
        source: ScrollSource::Pointer,
        modifiers: Default::default(),
        touch_phase: TouchPhase::Moved,
        delta: ScrollDelta::Pixels(point(px(0.), px(120.))),
    });
    assert_eq!(api.model().extent.get(), 0.);
    v.context()
        .update(|w, cx| assert!(api.set_snap_point(LARGE, None, w, cx)));
    finish(&mut v);
    finish(&mut v);
    assert!(api.is_open());
    assert_eq!(api.get_snap_point(), Some(LARGE));
    assert_eq!(api.model().extent.get(), 300.);
}

#[gpui::test]
fn drawer_reduced_motion_snap_during_entrance_finishes_visible(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut v = show(cx, options());
    let api = v.read(|v, _, _| v.root.api().clone());
    v.context()
        .update(|w, cx| api.set_open(true, Default::default(), w, cx));
    v.settle();
    assert!(api.model().opacity.get() < 1.);
    v.context()
        .update(|w, cx| api.set_snap_point(LARGE, None, w, cx));
    finish(&mut v);
    assert_eq!(api.model().extent.get(), 300.);
    assert_eq!(api.model().opacity.get(), 1.);
}

#[gpui::test]
fn drawer_unmount_releases_owner_and_resets_controlled_and_closed_choices(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    for controlled in [true, false] {
        let controller = create_drawer_controller::<(), String>();
        let root = cx.update(|w, cx| {
            Drawer::new(
                DrawerOptions {
                    controller: Some(controller.clone()),
                    snap_point: controlled.then_some(Some(LARGE)),
                    ..options()
                },
                w,
                cx,
            )
        });
        if !controlled {
            cx.update(|w, cx| assert!(controller.set_snap_point(LARGE, None, w, cx)));
        }
        drop(root);
        assert_eq!(controller.get_snap_point(), None);
        let new = cx.update(|w, cx| {
            Drawer::new(
                DrawerOptions {
                    controller: Some(controller.clone()),
                    default_open: true,
                    ..options()
                },
                w,
                cx,
            )
        });
        assert_eq!(new.api().get_snap_point(), Some(SMALL));
    }
}
#[gpui::test]
async fn drawer_detached_controller_cannot_open_or_retain_old_payload(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let controller = create_drawer_controller::<&str, String>();
    let root = cx.update(|w, cx| {
        Drawer::new(
            DrawerOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    let pending = cx.update(|w, cx| {
        controller.open(
            PopupOpenOptions {
                payload: Some("first"),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    drop(root);
    assert_eq!(pending.await.reason, PopupResultReason::Unmount);
    assert_eq!(controller.get_payload(), None);
    cx.update(|w, cx| {
        assert!(!controller.set_open(true, Default::default(), w, cx));
        assert!(!controller.set_snap_point(LARGE, None, w, cx));
    });
    let detached = cx.update(|w, cx| controller.open(Default::default(), w, cx));
    assert!(!controller.is_open());
    assert_eq!(detached.await.reason, PopupResultReason::Unmount);
}

#[gpui::test]
fn drawer_touch_momentum_cannot_restart_the_sheet_after_a_pan_ends(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    let mut v = show(
        cx,
        DrawerOptions {
            default_open: true,
            driver: DrawerDriver::ScrollSnap,
            ..options()
        },
    );
    let api = v.read(|v, _, _| v.root.api().clone());
    let position = v.part("nested-control").unwrap();
    for (phase, amount) in [
        (TouchPhase::Started, 12.),
        (TouchPhase::Ended, 0.),
        (TouchPhase::Moved, 120.),
        (TouchPhase::Ended, 0.),
    ] {
        v.context().simulate_event(ScrollEvent {
            position,
            source: ScrollSource::Touch,
            modifiers: Default::default(),
            touch_phase: phase,
            delta: ScrollDelta::Pixels(point(px(0.), px(amount))),
        });
    }
    finish(&mut v);
    finish(&mut v);
    assert!(api.is_open());
    assert_eq!(api.get_snap_point(), Some(SMALL));
}

#[gpui::test]
fn drawer_new_touch_stops_the_inner_scroll_coast(cx: &mut TestAppContext) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    for interrupt in [false, true] {
        let handle = gpui::ScrollHandle::new();
        let mut v = show(
            cx,
            DrawerOptions {
                default_open: true,
                driver: DrawerDriver::Pointer,
                scroll_handle: Some(handle.clone()),
                ..options()
            },
        );
        let pan = |v: &mut Mounted<View>, position, touch_phase, delta| {
            v.context().simulate_event(ScrollEvent {
                position,
                source: ScrollSource::Touch,
                modifiers: Default::default(),
                touch_phase,
                delta: ScrollDelta::Pixels(point(px(0.), px(delta))),
            });
        };
        let origin = v.part("list").unwrap() - point(px(0.), px(30.));
        for (phase, delta) in [
            (TouchPhase::Started, -100.),
            (TouchPhase::Moved, -130.),
            (TouchPhase::Ended, 0.),
        ] {
            pan(&mut v, origin, phase, delta);
            v.context()
                .executor()
                .advance_clock(Duration::from_millis(16));
        }
        let released = handle.offset().y;
        assert!(released < px(0.));
        if interrupt {
            let position = v.part("list").unwrap() - point(px(0.), px(30.));
            pan(&mut v, position, TouchPhase::Started, 0.);
        }
        v.settle();
        if interrupt {
            assert_eq!(handle.offset().y, released);
        } else {
            assert!(handle.offset().y < released);
        }
    }
}

#[gpui::test]
fn drawer_dismissal_changes_preserve_the_open_detent_during_and_after_entry(
    cx: &mut TestAppContext,
) {
    use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase, point};
    let settings = |dismissible| DrawerOptions {
        dismissible,
        driver: DrawerDriver::ScrollSnap,
        snap_points: vec![SnapPoint::Content],
        ..DrawerOptions::default()
    };
    let mut v = show(cx, settings(true));
    let api = v.read(|view, _, _| view.root.api().clone());
    v.context().update(|window, cx| {
        assert!(api.set_open(true, Default::default(), window, cx));
    });
    v.settle();
    assert!(api.model().in_motion());
    let entity = v.root().clone();
    entity.update_in(v.context(), |view, window, cx| {
        view.height = 500.;
        view.root.configure(settings(false), window, cx);
        cx.notify();
    });
    v.settle();
    assert_eq!(api.model().target(), 500.);
    finish(&mut v);
    assert_eq!(api.model().extent.get(), 500.);
    entity.update_in(v.context(), |view, window, cx| {
        view.root.configure(settings(true), window, cx);
        cx.notify();
    });
    v.settle();
    assert!(!api.model().in_motion());
    for amount in [10., 0.] {
        let position = v.part("resize").unwrap();
        v.context().simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(amount))),
            source: ScrollSource::Pointer,
            modifiers: Default::default(),
            touch_phase: TouchPhase::Moved,
        });
        finish(&mut v);
        finish(&mut v);
        assert!(api.is_open());
        assert_eq!(api.get_snap_point(), Some(SnapPoint::Content));
        assert_eq!(api.model().extent.get(), 500.);
    }
}

#[gpui::test]
fn drawer_controller_swap_keeps_the_live_destination(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
    let first = create_drawer_controller::<(), String>();
    let second = create_drawer_controller();
    let configured = |controller| DrawerOptions {
        controller: Some(controller),
        default_open: true,
        ..options()
    };
    let root = cx.update(|w, cx| Drawer::new(configured(first.clone()), w, cx));
    cx.update(|w, cx| assert!(first.set_snap_point(LARGE, None, w, cx)));
    cx.update(|w, cx| root.configure(configured(second.clone()), w, cx));
    assert_eq!(first.get_snap_point(), None);
    assert!(!first.is_open());
    assert_eq!(second.get_snap_point(), Some(LARGE));
    assert!(second.is_open());
    assert!(!cx.update(|w, cx| first.set_snap_point(SMALL, None, w, cx)));
    drop(root);
    assert_eq!(second.get_snap_point(), None);
}
