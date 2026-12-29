#![allow(clippy::float_cmp)]
// Upstream `test/viewport.test.ts` drives jsdom's visual viewport, CSS variables,
// `env()` and shadow roots. What carries over is the keyboard logic, which a
// host feeds through `VisualViewport`:
// - "reports each change once", "writes nothing on a focus change that changes
//   nothing": `visual_viewport_reports_pan_occlusion_and_pinch_zoom_once`
// - "finds the keyboard when iOS zooms…", "a phone turned with the keyboard
//   open…", "a phone whose window shrinks with the keyboard…", "a touch laptop's
//   window made shorter…", "a desktop window made shorter…":
//   `keyboard_survives_zoom_layout_resize_and_rotation`
// - "keeps the keyboard while focus goes from one field to the next…":
//   `keyboard_focus_transitions_preserve_the_uncovered_measurement`
// - "reports the inset at Safari's page zoom…":
//   `visual_viewport_distinguishes_page_zoom_from_pinch_zoom`
// - "marks the keyboard open when iOS pans the page…":
//   `panned_keyboard_can_open_without_covering_the_layout`
// - "lifts a bar at the bottom by the whole keyboard, and an inline composer
//   only by what's covered", "doesn't measure on scroll while the keyboard is
//   closed": `keyboard_lift_remeasures_scrolled_bounds_only_while_keyboard_is_measured`
use super::*;
use gpui::{Context, Subscription};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn phone() -> VisualViewportSample {
    VisualViewportSample {
        visible: rect(0., 0., 400., 800.),
        layout_height: px(800.),
        scale: 1.,
        outer_height: px(900.),
        touch: true,
        fine_pointer: false,
        editing: false,
        safe_area: Edges::default(),
    }
}

#[test]
fn visual_viewport_reports_pan_occlusion_and_pinch_zoom_once() {
    let mut viewport = VisualViewport::default();
    let initial = phone();
    let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.visible(), initial.visible);
    assert_eq!(state.scale, 1.);
    assert_eq!(state.keyboard, px(0.));
    assert_eq!(state.keyboard_inset, px(0.));
    assert!(!state.keyboard_open());

    let panned = VisualViewportSample {
        visible: rect(0., 100., 400., 400.),
        editing: true,
        ..initial
    };
    let state = viewport.update(panned, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.visible(), panned.visible);
    assert_eq!(state.keyboard, px(400.));
    assert_eq!(state.keyboard_inset, px(300.));
    assert!(state.keyboard_open());
    assert_eq!(viewport.update(panned, ViewportEvent::Geometry), None);

    let zoomed = VisualViewportSample {
        visible: rect(0., 0., 400., 400.),
        scale: 2.,
        ..initial
    };
    let state = viewport.update(zoomed, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(0.));
    assert_eq!(state.scale, 2.);
}

#[test]
fn visual_viewport_rounds_host_safe_area_before_reporting_changes() {
    let mut viewport = VisualViewport::default();
    let mut sample = phone();
    sample.safe_area = Edges {
        top: px(47.5),
        right: px(0.25),
        bottom: px(33.75),
        left: px(1.49),
    };
    let state = viewport.update(sample, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.safe_area.top, px(48.));
    assert_eq!(state.safe_area.right, px(0.));
    assert_eq!(state.safe_area.bottom, px(34.));
    assert_eq!(state.safe_area.left, px(1.));
    assert_eq!(viewport.state(), Some(state));

    sample.safe_area.left = px(1.25);
    assert_eq!(viewport.update(sample, ViewportEvent::Geometry), None);
    sample.safe_area.left = px(1.5);
    let state = viewport.update(sample, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.safe_area.left, px(2.));
}

#[test]
fn keyboard_survives_zoom_layout_resize_and_rotation() {
    let mut viewport = VisualViewport::default();
    let initial = phone();
    viewport.update(initial, ViewportEvent::Geometry);
    let zoomed = VisualViewportSample {
        visible: rect(0., 0., 400. / 1.15, 500. / 1.15),
        scale: 1.15,
        editing: true,
        ..initial
    };
    let state = viewport.update(zoomed, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(261.));
    assert_eq!(state.keyboard_inset, px(261.));

    let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(0.));
    let shrunk = VisualViewportSample {
        visible: rect(0., 0., 400., 500.),
        layout_height: px(500.),
        editing: true,
        outer_height: px(600.),
        ..initial
    };
    let state = viewport.update(shrunk, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(300.));
    assert_eq!(state.keyboard_inset, px(0.));

    let turned = VisualViewportSample {
        visible: rect(0., 0., 800., 150.),
        layout_height: px(400.),
        outer_height: px(450.),
        ..shrunk
    };
    let state = viewport.update(turned, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(250.));
    assert!(state.keyboard_open());

    for (touch, fine_pointer) in [(true, true), (false, true)] {
        let mut viewport = VisualViewport::default();
        viewport.update(
            VisualViewportSample {
                touch,
                fine_pointer,
                ..initial
            },
            ViewportEvent::Geometry,
        );
        let state = viewport
            .update(
                VisualViewportSample {
                    touch,
                    fine_pointer,
                    ..shrunk
                },
                ViewportEvent::Geometry,
            )
            .unwrap();
        assert_eq!(state.keyboard, px(0.));
        assert!(!state.keyboard_open());
        assert_eq!(state.visible().size.height, px(500.));
    }
}

#[test]
fn keyboard_focus_transitions_preserve_the_uncovered_measurement() {
    let mut viewport = VisualViewport::default();
    let initial = phone();
    viewport.update(initial, ViewportEvent::Geometry);
    let typing = VisualViewportSample {
        visible: rect(0., 0., 400., 500.),
        editing: true,
        ..initial
    };
    assert_eq!(
        viewport
            .update(typing, ViewportEvent::Geometry)
            .unwrap()
            .keyboard,
        px(300.)
    );
    assert_eq!(viewport.update(typing, ViewportEvent::Focus), None);
    assert!(viewport.state().unwrap().keyboard_open());

    let between = VisualViewportSample {
        editing: false,
        ..typing
    };
    let blurred = viewport.update(between, ViewportEvent::Focus).unwrap();
    assert_eq!(blurred.keyboard, px(0.));
    assert_eq!(blurred.keyboard_inset, px(300.));
    // A host binding that attaches during the focus transfer reads the
    // current state without replacing the uncovered measurement.
    assert_eq!(viewport.state(), Some(blurred));
    let refocused = viewport.update(typing, ViewportEvent::Focus).unwrap();
    assert_eq!(refocused.keyboard, px(300.));
    assert_eq!(refocused.keyboard_inset, px(300.));
    assert_eq!(viewport.state(), Some(refocused));
    let blurred = viewport.update(between, ViewportEvent::Focus).unwrap();
    assert!(blurred.keyboard_open());
    let uncovered = VisualViewportSample {
        visible: rect(0., 300., 400., 500.),
        ..between
    };
    assert!(
        !viewport
            .update(uncovered, ViewportEvent::Geometry)
            .unwrap()
            .keyboard_open()
    );
    viewport.update(initial, ViewportEvent::Geometry);
    let typing_again = VisualViewportSample {
        visible: rect(0., 0., 400., 450.),
        ..typing
    };
    assert_eq!(
        viewport
            .update(typing_again, ViewportEvent::Geometry)
            .unwrap()
            .keyboard,
        px(350.)
    );
}

#[test]
fn a_focus_change_on_closed_keyboard_does_not_publish_an_update() {
    let mut viewport = VisualViewport::default();
    let sample = phone();
    let initial = viewport.update(sample, ViewportEvent::Geometry).unwrap();
    let editing = VisualViewportSample {
        editing: true,
        ..sample
    };
    assert_eq!(viewport.update(editing, ViewportEvent::Focus), None);
    assert_eq!(viewport.update(sample, ViewportEvent::Focus), None);
    assert_eq!(viewport.state(), Some(initial));
    assert_eq!(initial.visible(), sample.visible);
    assert!(!initial.keyboard_open());
}

#[test]
fn a_fresh_host_measurement_clears_a_false_early_keyboard_inset() {
    let mut viewport = VisualViewport::default();
    let early = VisualViewportSample {
        visible: rect(0., 0., 400., 664.),
        layout_height: px(773.),
        outer_height: px(773.),
        ..phone()
    };
    let partial = viewport.update(early, ViewportEvent::Geometry).unwrap();
    assert_eq!(partial.keyboard, px(0.));
    assert_eq!(partial.keyboard_inset, px(109.));

    let settled = VisualViewportSample {
        layout_height: px(664.),
        ..early
    };
    let state = viewport.update(settled, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(0.));
    assert_eq!(state.keyboard_inset, px(0.));
    assert!(!state.keyboard_open());
    assert_eq!(viewport.state(), Some(state));
    assert_eq!(viewport.update(settled, ViewportEvent::Geometry), None);
}

#[test]
fn keyboard_lift_remeasures_scrolled_bounds_only_while_keyboard_is_measured() {
    let mut viewport = VisualViewport::default();
    let initial = phone();
    let closed = viewport.update(initial, ViewportEvent::Geometry).unwrap();
    assert_eq!(
        closed.keyboard_lift(px(800.), || panic!("measured while closed")),
        px(0.)
    );
    let samples = VisualViewportSample {
        visible: rect(0., 0., 400., 500.),
        editing: true,
        ..initial
    };
    let open = viewport.update(samples, ViewportEvent::Geometry).unwrap();
    assert_eq!(
        open.keyboard_lift(px(800.), || rect(0., 440., 400., 60.)),
        px(0.)
    );
    assert_eq!(
        open.keyboard_lift(px(800.), || rect(0., 540., 400., 60.)),
        px(-100.)
    );
    assert_eq!(
        open.keyboard_lift(px(800.), || rect(0., 740., 400., 60.)),
        px(-300.)
    );
    assert_eq!(
        open.keyboard_lift(px(800.), || rect(0., 900., 400., 60.)),
        px(0.)
    );

    let panned = VisualViewportSample {
        visible: rect(0., 100., 400., 500.),
        ..samples
    };
    let open = viewport.update(panned, ViewportEvent::Geometry).unwrap();
    assert_eq!(
        open.keyboard_lift(px(800.), || rect(0., 603., 400., 27.)),
        px(-30.)
    );
}

#[test]
fn visual_viewport_distinguishes_page_zoom_from_pinch_zoom() {
    let mut viewport = VisualViewport::default();
    let initial = VisualViewportSample {
        scale: 1.15,
        ..phone()
    };
    viewport.update(initial, ViewportEvent::Geometry);
    let short = VisualViewportSample {
        visible: rect(0., 0., 400., 500.),
        ..initial
    };
    let state = viewport.update(short, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard, px(0.));
    assert_eq!(state.keyboard_inset, px(300.));
    viewport.update(initial, ViewportEvent::Geometry);
    let state = viewport
        .update(
            VisualViewportSample {
                editing: true,
                ..short
            },
            ViewportEvent::Geometry,
        )
        .unwrap();
    assert_eq!(state.keyboard, px(300.));
    assert_eq!(state.keyboard_inset, px(300.));

    let mut viewport = VisualViewport::default();
    viewport.update(phone(), ViewportEvent::Geometry);
    let pinch = VisualViewportSample {
        visible: rect(0., 300., 200., 400.),
        scale: 2.,
        ..phone()
    };
    let state = viewport.update(pinch, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.visible(), pinch.visible);
    assert_eq!(state.keyboard_inset, px(0.));
}

#[test]
fn panned_keyboard_can_open_without_covering_the_layout() {
    let mut viewport = VisualViewport::default();
    let initial = VisualViewportSample {
        visible: rect(0., 0., 400., 664.),
        layout_height: px(664.),
        ..phone()
    };
    viewport.update(initial, ViewportEvent::Geometry);
    let panned = VisualViewportSample {
        visible: rect(0., 312., 400., 352.),
        layout_height: px(352.),
        editing: true,
        ..initial
    };
    let state = viewport.update(panned, ViewportEvent::Geometry).unwrap();
    assert_eq!(state.keyboard_inset, px(0.));
    assert!(state.keyboard_open());
    viewport.update(
        VisualViewportSample {
            editing: false,
            ..panned
        },
        ViewportEvent::Focus,
    );
    let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
    assert!(!state.keyboard_open());
}

#[gpui::test]
fn binds_native_viewport_until_subscription_drops(cx: &mut gpui::TestAppContext) {
    use gpui::{IntoElement, Render, div};
    use std::{cell::RefCell, rc::Rc};

    struct View(Option<Subscription>);

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    let updates = Rc::new(RefCell::new(Vec::new()));
    let samples = updates.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        View(Some(bind_viewport(window, cx, move |viewport, _, _| {
            samples.borrow_mut().push(viewport);
        })))
    });
    assert_eq!(updates.borrow().len(), 1);
    let resized = size(px(400.), px(300.));
    cx.simulate_resize(resized);
    cx.run_until_parked();
    assert_eq!(updates.borrow().len(), 2);
    assert_eq!(updates.borrow()[1].visible().size, resized);
    cx.simulate_resize(resized);
    cx.run_until_parked();
    assert_eq!(updates.borrow().len(), 2);
    view.update(cx, |view, _| drop(view.0.take()));
    cx.simulate_resize(size(px(500.), px(350.)));
    cx.run_until_parked();
    assert_eq!(updates.borrow().len(), 2);
}

struct Composer(ViewportState, std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>);

impl gpui::Render for Composer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui::{ParentElement, Styled, canvas, div};
        let seen = self.1.clone();
        div()
            .size_full()
            .child(div().absolute().top(px(740.)).w(px(400.)).h(px(60.)).child(
                bind_avoid_keyboard(
                    canvas(move |bounds, _, _| seen.set(bounds), |_, _, _, _| {}).size_full(),
                    self.0,
                ),
            ))
    }
}

#[gpui::test]
fn bind_avoid_keyboard_lifts_a_bar_at_the_bottom_by_what_the_keyboard_covers(
    cx: &mut gpui::TestAppContext,
) {
    let seen = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
    let mut viewport = VisualViewport::default();
    viewport.update(phone(), ViewportEvent::Geometry);
    let open = viewport
        .update(
            VisualViewportSample {
                visible: rect(0., 0., 400., 500.),
                editing: true,
                ..phone()
            },
            ViewportEvent::Geometry,
        )
        .unwrap();
    let closed = ViewportState {
        keyboard: px(0.),
        keyboard_inset: px(0.),
        ..open
    };
    let (view, cx) = cx.add_window_view(|_, _| Composer(closed, seen.clone()));
    cx.simulate_resize(size(px(400.), px(800.)));
    cx.run_until_parked();
    assert_eq!(seen.get().origin.y, px(740.));
    view.update(cx, |composer, cx| {
        composer.0 = open;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(seen.get().origin.y, px(740. - 300.));
}

#[test]
fn reports_whole_pixels_and_ignores_sub_pixel_jitter() {
    let mut viewport = VisualViewport::default();
    let state = viewport
        .update(
            VisualViewportSample {
                visible: rect(0.4, 100.6, 399.6, 400.3),
                ..phone()
            },
            ViewportEvent::Geometry,
        )
        .unwrap();
    assert_eq!(
        (
            state.width,
            state.height,
            state.offset_top,
            state.offset_left
        ),
        (px(400.), px(400.), px(101.), px(0.))
    );
    let jitter = viewport.update(
        VisualViewportSample {
            visible: rect(0.3, 100.7, 399.8, 400.1),
            ..phone()
        },
        ViewportEvent::Geometry,
    );
    assert_eq!(jitter, None);
}
