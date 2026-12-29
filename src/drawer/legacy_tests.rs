use super::*;
use crate::{
    kernel::InputEvent,
    popups::Modal,
    testing::{Mounted, mount},
};
use gpui::{
    Bounds, Context, FocusHandle, Modifiers, Pixels, Point, Render, TestAppContext, TouchEvent,
    TouchId, TouchPhase, canvas, div, point, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

struct View {
    drawer: Drawer,
    panel: FocusHandle,
    handle: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = self.handle.clone();
        div().size_full().children(DrawerContent::bind(
            &self.drawer,
            self.panel.clone(),
            DrawerContentProps {
                label: Some("Drawer".into()),
                ..Default::default()
            },
            window,
            cx,
            |_, _, _| {
                div().size(px(350.)).child(DrawerHandle::bind(
                    &self.drawer,
                    "Resize drawer",
                    |_| {
                        div().relative().size(px(18.)).child(
                            canvas(
                                move |bounds, _, _| handle.set(Some(bounds)),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                    },
                ))
            },
        ))
    }
}

fn mounted(cx: &mut TestAppContext, options: DrawerOptions) -> Mounted<View> {
    mount(cx, |window, cx| View {
        drawer: Drawer::new(options, window, cx),
        panel: cx.focus_handle(),
        handle: Rc::default(),
    })
}

fn configure(view: &mut Mounted<View>, options: DrawerOptions) {
    let root = view.root().clone();
    root.update_in(view.context(), |view, window, cx| {
        view.drawer.configure(options, window, cx);
        cx.notify();
    });
    view.settle();
}

fn point_at_rest(view: &mut Mounted<View>) -> Option<SnapPoint> {
    view.read(|view, _, _| view.drawer.api().get_snap_point())
}

fn grip(view: &mut Mounted<View>) -> Point<Pixels> {
    view.read(|view, _, _| view.handle.get().expect("mounted handle").center())
}

fn visible_extent(view: &mut Mounted<View>, side: DrawerSide) -> Pixels {
    let grip = grip(view);
    view.context().update(|window, _| match side {
        DrawerSide::Right => window.viewport_size().width - grip.x + px(9.),
        DrawerSide::Bottom => window.viewport_size().height - grip.y + px(9.),
        _ => unreachable!(),
    })
}

fn finish_motion(view: &mut Mounted<View>) {
    view.context()
        .executor()
        .advance_clock(Duration::from_secs(2));
    view.settle();
}

fn dispatch(view: &mut Mounted<View>, phase: TouchPhase, position: Point<Pixels>) {
    view.context().simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position,
        ..Default::default()
    });
}

fn touch_drag(view: &mut Mounted<View>, start: Point<Pixels>, end: Point<Pixels>) {
    dispatch(view, TouchPhase::Started, start);
    dispatch(view, TouchPhase::Moved, end);
    dispatch(view, TouchPhase::Ended, end);
}

fn replace_open_drawer_snap_points(
    cx: &mut TestAppContext,
    default_point: SnapPoint,
    replacement: Vec<SnapPoint>,
    expected: SnapPoint,
    extent: Pixels,
) {
    let options = DrawerOptions {
        default_open: true,
        snap_points: vec![SnapPoint::Px(250.), SnapPoint::Px(350.)],
        default_snap_point: Some(default_point),
        ..Default::default()
    };
    let mut view = mounted(cx, options.clone());
    configure(
        &mut view,
        DrawerOptions {
            snap_points: replacement,
            ..options
        },
    );
    finish_motion(&mut view);
    assert_eq!(point_at_rest(&mut view), Some(expected));
    assert_eq!(visible_extent(&mut view, DrawerSide::Bottom), extent);
}

#[gpui::test]
fn open_drawer_uses_first_replacement_when_current_and_default_disappear(cx: &mut TestAppContext) {
    replace_open_drawer_snap_points(
        cx,
        SnapPoint::Px(250.),
        vec![SnapPoint::Px(100.), SnapPoint::Px(300.)],
        SnapPoint::Px(100.),
        px(100.),
    );
}

#[gpui::test]
fn open_drawer_uses_default_when_it_becomes_available(cx: &mut TestAppContext) {
    replace_open_drawer_snap_points(
        cx,
        SnapPoint::Px(300.),
        vec![
            SnapPoint::Px(100.),
            SnapPoint::Px(300.),
            SnapPoint::Px(350.),
        ],
        SnapPoint::Px(300.),
        px(300.),
    );
}

#[gpui::test]
fn open_drawer_keeps_a_snap_point_when_replacement_is_empty(cx: &mut TestAppContext) {
    let options = DrawerOptions {
        default_open: true,
        snap_points: vec![SnapPoint::Px(180.), SnapPoint::Px(300.)],
        default_snap_point: Some(SnapPoint::Px(300.)),
        ..Default::default()
    };
    let mut view = mounted(cx, options.clone());
    configure(
        &mut view,
        DrawerOptions {
            snap_points: vec![],
            ..options
        },
    );
    finish_motion(&mut view);
    assert!(point_at_rest(&mut view).is_some());
    assert_eq!(visible_extent(&mut view, DrawerSide::Bottom), px(350.));
}

#[gpui::test]
fn drawer_swipes_to_another_snap_then_dismisses(cx: &mut TestAppContext) {
    let mut view = mounted(
        cx,
        DrawerOptions {
            default_open: true,
            snap_points: vec![SnapPoint::Px(100.), SnapPoint::Px(220.)],
            modal_above: Some(SnapPoint::Px(100.)),
            ..Default::default()
        },
    );
    let start = grip(&mut view);
    let raised = point(start.x, start.y - px(113.));
    view.drag(start, raised, Modifiers::default());
    finish_motion(&mut view);
    assert_eq!(point_at_rest(&mut view), Some(SnapPoint::Px(220.)));

    let start = grip(&mut view);
    let lowered = point(start.x, start.y + px(185.));
    view.drag(start, lowered, Modifiers::default());
    assert!(!view.read(|view, _, _| view.drawer.api().is_open()));
}

#[gpui::test]
fn drawer_native_touch_locks_axis_cancels_and_snaps(cx: &mut TestAppContext) {
    let mut view = mounted(
        cx,
        DrawerOptions {
            default_open: true,
            snap_points: vec![SnapPoint::Px(120.), SnapPoint::Px(240.)],
            modal_above: Some(SnapPoint::Px(120.)),
            ..Default::default()
        },
    );
    let start = grip(&mut view);
    dispatch(&mut view, TouchPhase::Started, start);
    dispatch(
        &mut view,
        TouchPhase::Moved,
        start + point(px(40.), px(-2.)),
    );
    dispatch(
        &mut view,
        TouchPhase::Moved,
        start + point(px(40.), px(-105.)),
    );
    dispatch(
        &mut view,
        TouchPhase::Ended,
        start + point(px(40.), px(-105.)),
    );
    assert_eq!(point_at_rest(&mut view), Some(SnapPoint::Px(120.)));

    let lifted = point(start.x, start.y - px(100.));
    dispatch(&mut view, TouchPhase::Started, start);
    dispatch(&mut view, TouchPhase::Moved, lifted);
    view.settle();
    assert!(visible_extent(&mut view, DrawerSide::Bottom) > px(120.));
    dispatch(&mut view, TouchPhase::Cancelled, lifted);
    finish_motion(&mut view);
    assert_eq!(visible_extent(&mut view, DrawerSide::Bottom), px(120.));

    touch_drag(&mut view, start, lifted);
    finish_motion(&mut view);
    assert_eq!(point_at_rest(&mut view), Some(SnapPoint::Px(240.)));
    assert_eq!(visible_extent(&mut view, DrawerSide::Bottom), px(240.));
    assert_eq!(
        view.read(|view, _, _| view.drawer.api().popup().state().modal),
        Modal::Full
    );

    let start = grip(&mut view);
    touch_drag(&mut view, start, point(start.x, start.y + px(235.)));
    assert!(!view.read(|view, _, _| view.drawer.api().is_open()));
}

#[gpui::test]
fn drawer_native_touch_reports_refusal_and_respects_controlled_close(cx: &mut TestAppContext) {
    for dismissible in [false, true] {
        let refused = Rc::new(RefCell::new(Vec::new()));
        let proposed = Rc::new(RefCell::new(Vec::new()));
        let options = DrawerOptions {
            open: Some(true),
            side: DrawerSide::Right,
            snap_points: vec![SnapPoint::Px(120.)],
            dismissible,
            on_dismiss_attempt: Some(Rc::new({
                let refused = refused.clone();
                move |details| {
                    assert!(matches!(details.event, Some(InputEvent::TouchDrag(_))));
                    refused.borrow_mut().push(details.reason);
                }
            })),
            on_open_change: Some(Rc::new({
                let proposed = proposed.clone();
                move |open, details| {
                    assert!(!open);
                    assert!(matches!(details.event, Some(InputEvent::TouchDrag(_))));
                    proposed.borrow_mut().push(details.reason);
                }
            })),
            ..Default::default()
        };
        let mut view = mounted(cx, options.clone());
        let start = grip(&mut view);
        touch_drag(&mut view, start, point(start.x + px(110.), start.y));
        finish_motion(&mut view);
        assert!(view.read(|view, _, _| view.drawer.api().is_open()));
        assert_eq!(visible_extent(&mut view, DrawerSide::Right), px(120.));
        if dismissible {
            assert_eq!(proposed.take(), [DrawerOpenChangeReason::Swipe]);
            assert!(refused.take().is_empty());
        } else {
            assert_eq!(refused.take(), [DrawerDismissReason::Swipe]);
            assert!(proposed.take().is_empty());
        }
        configure(
            &mut view,
            DrawerOptions {
                open: Some(false),
                ..options
            },
        );
        assert!(!view.read(|view, _, _| view.drawer.api().is_open()));
    }
}
