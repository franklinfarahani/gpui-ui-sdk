use super::*;

mod upstream;

fn pages(
    items: &[(SharedString, f32, f32)],
    extent: f32,
    max: f32,
    options: &CarouselOptions,
) -> Vec<Page> {
    measured_pages(
        items,
        LoopView {
            extent,
            max,
            padding_start: 0.,
            align: options.align,
            per_page: options.slides_per_page,
            rtl: options.horizontal_rtl(),
        },
    )
}

#[gpui::test]
fn scroll_padding_offsets_mounted_pages_but_keeps_the_scroll_limits(cx: &mut TestAppContext) {
    struct Padded(CarouselController, f32);
    impl Render for Padded {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            Carousel::new(CarouselOptions {
                controller: Some(self.0.clone()),
                slides_per_page: CarouselSlidesPerPage::Fixed(1),
                ..Default::default()
            })
            .child(
                CarouselViewport::new()
                    .scroll_padding(px(self.1), px(self.1))
                    .w(px(300.))
                    .h(px(60.))
                    .child(
                        CarouselContent::new()
                            .flex()
                            .flex_none()
                            .w(px(800.))
                            .children(["one", "two", "three", "four"].map(|key| {
                                CarouselItem::new(key).w(px(200.)).flex_none().child(key)
                            })),
                    ),
            )
        }
    }
    let controller = create_carousel_controller();
    let (view, visual) = cx.add_window_view(|_, _| Padded(controller.clone(), 0.));
    let positions = || {
        controller
            .0
            .instance()
            .unwrap()
            .geometry
            .borrow()
            .pages
            .iter()
            .map(|p| p.1)
            .collect::<Vec<_>>()
    };
    visual.run_until_parked();
    assert_eq!(positions(), [0., 200., 400., 500.]);
    view.update(visual, |view, cx| {
        view.1 = 20.;
        cx.notify();
    });
    visual.run_until_parked();
    assert_eq!(positions(), [0., 180., 380., 500.]);
}

#[test]
fn auto_groups_measured_width_and_controls_align_pages() {
    let items = [
        ("a".into(), 0., 60.),
        ("b".into(), 70., 120.),
        ("c".into(), 130., 230.),
        ("d".into(), 240., 280.),
    ];
    let options = CarouselOptions {
        slides_per_page: CarouselSlidesPerPage::Auto,
        ..Default::default()
    };
    assert_eq!(
        pages(&items, 120., 160., &options),
        vec![(0..2, 0.), (2..3, 130.), (3..4, 160.)],
    );
    let options = CarouselOptions {
        slides_per_page: CarouselSlidesPerPage::Fixed(2),
        align: CarouselAlign::Center,
        ..Default::default()
    };
    assert_eq!(
        pages(&items, 180., 100., &options),
        vec![(0..2, 0.), (2..4, 100.)],
    );
}

#[test]
fn loop_cannot_go_back_until_the_first_measurement() {
    let state = CarouselApi::state(&CarouselOptions {
        r#loop: true,
        ..Default::default()
    });
    assert_eq!(state.page, 1);
    assert_eq!(state.page_count, None);
    assert!(state.root().can_next);
    assert!(!state.root().can_previous);
}

#[test]
fn grouped_carousel_wraps_only_with_multiple_pages() {
    let mut state = CarouselStore {
        page: 1,
        page_count: Some(2),
        looping: true,
        ..Default::default()
    };
    assert!(state.root().can_previous && state.root().can_next);
    state.looping = false;
    assert!(!state.root().can_previous);
    state.page_count = Some(1);
    assert!(!state.root().can_next);
}

use gpui::{Context, ParentElement, Render, Styled, TestAppContext, Window, div, px};

struct Gallery {
    controller: CarouselController,
    reasons: Rc<RefCell<Vec<CarouselPageChangeReason>>>,
    reject: bool,
    looping: bool,
    slides_per_page: CarouselSlidesPerPage,
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let reasons = self.reasons.clone();
        let reject = self.reject;
        Carousel::new(CarouselOptions {
            controller: Some(self.controller.clone()),
            slides_per_page: self.slides_per_page,
            orientation: CarouselOrientation::Vertical,
            r#loop: self.looping,
            on_page_change: Some(Rc::new(move |_, event| {
                reasons.borrow_mut().push(event.reason);
                if reject {
                    event.cancel();
                }
            })),
            ..Default::default()
        })
        .id("carousel-gallery")
        .child(
            CarouselViewport::new().w(px(120.)).h(px(100.)).child(
                CarouselContent::new()
                    .id("carousel-content")
                    .flex()
                    .flex_col()
                    .children(["First", "Second", "Third"].map(|name| {
                        CarouselItem::new(name)
                            .h(px(50.))
                            .flex_none()
                            .child(div().child(name))
                    })),
            ),
        )
        .child(CarouselPrevious::new().child("Previous"))
        .child(CarouselNext::new().child("Next"))
        .child(
            CarouselIndicatorGroup::new()
                .child(CarouselIndicator::new().page(1).child("Page 1"))
                .child(CarouselIndicator::new().page(2).child("Page 2")),
        )
    }
}

#[gpui::test]
fn carousel_groups_slides_and_wraps_on_the_chosen_axis(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: true,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.simulate_accessibility_activation();
    visual.update(|window, app| {
        window.draw(app).clear(app);
        window.focus_next(app);
    });
    visual.simulate_keystrokes("right");
    assert_eq!(controller.get_page_count(), Some(2));
    assert_eq!(controller.get_page(), 1);
    visual.simulate_keystrokes("up");
    assert_eq!(controller.get_page(), 2);
    assert_eq!(
        reasons.borrow().as_slice(),
        [CarouselPageChangeReason::ListNavigation]
    );
    visual.simulate_keystrokes("down");
    assert_eq!(controller.get_page(), 1);
}

#[gpui::test]
fn carousel_controller_and_controls_report_matching_reasons(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.run_until_parked();
    visual.update(|_, app| {
        assert!(controller.play(CarouselPlayingOptions::default(), app));
        assert!(controller.next(CarouselPageOptions::default(), app));
    });
    assert_eq!(controller.get_page(), 2);
    assert!(controller.can_previous());
    assert!(!controller.can_next());
    assert!(controller.is_playing());
    visual.update(|window, app| {
        let api = controller.0.instance().unwrap();
        api.context.parts().all("previous")[0]
            .focus()
            .focus(window, app);
    });
    visual.simulate_keystrokes("enter");
    visual.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(controller.get_page(), 1);
    assert!(!controller.is_playing());
    assert_eq!(
        reasons.borrow().as_slice(),
        [
            CarouselPageChangeReason::Imperative,
            CarouselPageChangeReason::PreviousPress
        ]
    );
}

#[gpui::test]
fn indicators_expose_selected_tabs_and_follow_keyboard_focus(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: Rc::default(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.update(|window, app| window.draw(app).clear(app));
    visual.run_until_parked();
    assert_eq!(controller.get_page_count(), Some(2));
    visual.update(|window, app| {
        let api = controller.0.instance().unwrap();
        let handle = api.context.parts().get("indicator", "1").unwrap();
        handle.focus().focus(window, app);
        window.draw(app).clear(app);
        assert!(handle.focus().is_focused(window));
    });
    visual.simulate_keystrokes("right");
    assert_eq!(controller.get_page(), 2);
    visual.update(|window, _| {
        let api = controller.0.instance().unwrap();
        assert!(
            api.context
                .parts()
                .get("indicator", "2")
                .unwrap()
                .focus()
                .is_focused(window)
        );
    });
}

#[gpui::test]
fn navigation_guard_preserves_page(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: true,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.run_until_parked();
    visual.update(|_, app| assert!(!controller.set_page(2, CarouselPageOptions::default(), app)));
    assert_eq!(controller.get_page(), 1);
    assert_eq!(
        reasons.borrow().as_slice(),
        [CarouselPageChangeReason::Imperative]
    );
}

#[test]
fn wheel_catches_only_the_matching_carousel_axis() {
    let sideways = gpui::ScrollDelta::Lines(gpui::point(2., 0.));
    let vertical = gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(30.)));
    assert!(parts::wheel_matches(
        sideways,
        false,
        CarouselOrientation::Horizontal
    ));
    assert!(!parts::wheel_matches(
        vertical,
        false,
        CarouselOrientation::Horizontal
    ));
    assert!(parts::wheel_matches(
        vertical,
        true,
        CarouselOrientation::Horizontal
    ));
    assert!(!parts::wheel_matches(
        vertical,
        true,
        CarouselOrientation::Vertical
    ));
}

#[test]
fn rotation_resumes_after_a_pause_with_time_left() {
    let start = Instant::now();
    let interval = Duration::from_secs(5);
    let mut clock = RotationClock::default();
    let (stale, _) = clock.begin(start, interval).unwrap();
    clock.wait(start + Duration::from_secs(2));
    assert!(!clock.expire(stale));
    let (fresh, remaining) = clock
        .begin(start + Duration::from_secs(8), interval)
        .unwrap();
    assert_eq!(remaining, Duration::from_secs(3));
    assert!(clock.expire(fresh));
}

#[gpui::test]
fn carousel_unavailable_control_stays_in_tab_order(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: Rc::default(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.run_until_parked();
    assert!(!controller.can_previous());
    visual.update(|window, app| {
        window.focus_next(app);
        window.focus_next(app);
        let api = controller.0.instance().unwrap();
        assert!(
            api.context.parts().all("previous")[0]
                .focus()
                .is_focused(window)
        );
    });
    visual.simulate_keystrokes("enter");
    assert_eq!(controller.get_page(), 1);
}

#[gpui::test]
fn carousel_live_region_is_polite_only_outside_rotation(cx: &mut TestAppContext) {
    use gpui::accesskit::Live;
    let controller = create_carousel_controller();
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: Rc::default(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.run_until_parked();
    visual.simulate_accessibility_activation();
    let mut node = gpui::accesskit::Node::new(Role::Group);
    for (playing, expected) in [
        (false, Live::Polite),
        (true, Live::Off),
        (false, Live::Polite),
    ] {
        let tree = visual.update(|window, app| {
            let _ = controller.set_playing(playing, CarouselPlayingOptions::default(), app);
            window.draw(app).clear(app);
            window.debug_a11y_tree_json().unwrap()
        });
        assert!(tree.contains("carousel-content"));
        parts::content_live(&mut node, controller.is_playing());
        assert_eq!(node.live(), Some(expected));
    }
}

#[gpui::test]
fn carousel_rotation_waits_for_visible_window(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: true,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.update(|window, app| {
        window.activate_window();
        window.draw(app).clear(app);
    });
    visual.simulate_mouse_move(
        gpui::point(px(-1.), px(-1.)),
        None,
        gpui::Modifiers::default(),
    );
    visual.update(|window, app| {
        assert!(controller.play(CarouselPlayingOptions::default(), app));
        window.draw(app).clear(app);
    });
    visual.run_until_parked();
    visual.simulate_mouse_move(
        gpui::point(px(40.), px(40.)),
        None,
        gpui::Modifiers::default(),
    );
    visual.simulate_visibility_change(gpui::WindowVisibility::Hidden);
    visual.simulate_mouse_move(
        gpui::point(px(-1.), px(-1.)),
        None,
        gpui::Modifiers::default(),
    );
    visual.executor().advance_clock(Duration::from_secs(9));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 1);
    visual.simulate_visibility_change(gpui::WindowVisibility::Visible);
    visual.update(|window, _| window.activate_window());
    visual.simulate_mouse_move(
        gpui::point(px(-1.), px(-1.)),
        None,
        gpui::Modifiers::default(),
    );
    visual.update(|window, app| {
        window.draw(app).clear(app);
        let api = controller.0.instance().unwrap();
        assert!(
            api.clock.borrow().deadline.is_some(),
            "active={}, visible={}, paused={}, playing={}, bounds={:?}",
            window.is_window_active(),
            window.is_visible(),
            api.paused.get(),
            api.is_playing(),
            api.context
                .parts()
                .all("viewport")
                .first()
                .and_then(|part| part.bounds()),
        );
    });
    visual.run_until_parked();
    visual.executor().advance_clock(Duration::from_secs(6));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 2);
    assert_eq!(
        reasons.borrow().as_slice(),
        [CarouselPageChangeReason::Timeout]
    );
}

#[gpui::test]
fn vertical_wheel_scrolls_to_the_nearest_page_after_settling(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.update(|window, app| window.draw(app).clear(app));
    let wheel = gpui::ScrollEvent {
        position: gpui::point(px(40.), px(40.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-20.))),
        modifiers: gpui::Modifiers::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    };
    visual.simulate_event(wheel.clone());
    assert_eq!(controller.get_page(), 1);
    visual.executor().advance_clock(Duration::from_millis(60));
    visual.simulate_event(wheel);
    visual.executor().advance_clock(Duration::from_millis(119));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 1);
    visual.executor().advance_clock(Duration::from_millis(1));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 2);
    assert_eq!(
        reasons.borrow().as_slice(),
        [CarouselPageChangeReason::Scroll]
    );
}

#[gpui::test]
fn carousel_subscribe_guards_stop_api_and_controller_notifications(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let controller_heard = Rc::new(Cell::new(0));
    let controller_subscription = controller.subscribe({
        let heard = controller_heard.clone();
        move || heard.set(heard.get() + 1)
    });
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: Rc::default(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    crate::testing::settle(visual);
    assert!(controller_heard.get() > 0);
    let api = controller.0.instance().unwrap();
    let api_heard = Rc::new(Cell::new(0));
    let api_subscription = api.subscribe({
        let heard = api_heard.clone();
        move || heard.set(heard.get() + 1)
    });

    let before = controller_heard.get();
    visual.update(|_, cx| assert!(controller.set_page(2, Default::default(), cx)));
    assert!(controller_heard.get() > before);
    assert!(api_heard.get() > 0);
    let controller_count = controller_heard.get();
    let api_count = api_heard.get();
    drop(controller_subscription);

    visual.update(|_, cx| assert!(controller.set_page(1, Default::default(), cx)));
    assert_eq!(controller_heard.get(), controller_count);
    assert!(api_heard.get() > api_count);
    let api_count = api_heard.get();
    drop(api_subscription);
    visual.update(|_, cx| assert!(controller.set_page(2, Default::default(), cx)));
    assert_eq!(controller_heard.get(), controller_count);
    assert_eq!(api_heard.get(), api_count);
}

#[gpui::test]
fn carousel_wheel_momentum_keeps_rest_pending_until_the_latest_scroll(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.update(|window, app| window.draw(app).clear(app));
    let mut wheel = gpui::ScrollEvent {
        position: gpui::point(px(40.), px(40.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-15.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    };
    let api = controller.0.instance().unwrap();
    visual.simulate_event(wheel.clone());
    assert_eq!(api.position(), 15.);
    visual.executor().advance_clock(Duration::from_millis(100));
    visual.simulate_event(wheel.clone());
    assert_eq!(api.position(), 30.);
    wheel.delta = gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(0.)));
    wheel.touch_phase = gpui::TouchPhase::Ended;
    visual.simulate_event(wheel);
    visual.executor().advance_clock(Duration::from_millis(119));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 1);
    assert!(reasons.borrow().is_empty());
    visual.executor().advance_clock(Duration::from_millis(1));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 2);
    assert_eq!(api.position(), 50.);
    assert_eq!(&*reasons.borrow(), &[CarouselPageChangeReason::Scroll]);
}

#[gpui::test]
fn carousel_wheel_at_the_edge_catches_the_spring_then_rests(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(false);
        Gallery {
            controller: controller.clone(),
            reasons: reasons.clone(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    visual.update(|window, app| window.draw(app).clear(app));
    let wheel = gpui::ScrollEvent {
        position: gpui::point(px(40.), px(40.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(20.))),
        modifiers: Default::default(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    };
    let api = controller.0.instance().unwrap();
    visual.update(|window, cx| {
        assert!(controller.set_page(2, Default::default(), cx));
        assert!(api.motion.get().is_some());
        assert_eq!(api.position(), 0.);
        reasons.borrow_mut().clear();
        window.dispatch_event(gpui::PlatformInput::Scroll(wheel), cx);
    });
    assert!(api.motion.get().is_none());
    assert_eq!(api.position(), 0.);
    visual.executor().advance_clock(Duration::from_millis(119));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 2);
    assert!(reasons.borrow().is_empty());
    visual.executor().advance_clock(Duration::from_millis(1));
    visual.run_until_parked();
    assert_eq!(controller.get_page(), 1);
    assert_eq!(api.position(), 0.);
    assert!(api.motion.get().is_none());
    assert_eq!(&*reasons.borrow(), &[CarouselPageChangeReason::Scroll]);
}

fn row(count: usize, width: f32) -> Vec<(SharedString, f32, f32)> {
    (0..count)
        .map(|i| {
            (
                i.to_string().into(),
                i as f32 * width,
                (i + 1) as f32 * width,
            )
        })
        .collect()
}

#[test]
fn positions_group_slides_at_reachable_offsets() {
    let options = CarouselOptions::default();
    let narrow = pages(&row(5, 300.), 300., 1200., &options);
    assert_eq!(
        narrow,
        vec![
            (0..1, 0.),
            (1..2, 300.),
            (2..3, 600.),
            (3..4, 900.),
            (4..5, 1200.)
        ]
    );
    let wide = pages(&row(5, 100.), 300., 200., &options);
    assert_eq!(wide, vec![(0..1, 0.), (1..2, 100.), (2..5, 200.)]);
    let options = CarouselOptions {
        slides_per_page: CarouselSlidesPerPage::Fixed(3),
        ..options
    };
    assert_eq!(
        pages(&row(6, 100.), 300., 300., &options),
        vec![(0..3, 0.), (3..6, 300.)]
    );
}

#[test]
fn center_and_end_align_against_the_measured_viewport() {
    let centered = CarouselOptions {
        align: CarouselAlign::Center,
        ..Default::default()
    };
    let end = CarouselOptions {
        align: CarouselAlign::End,
        ..Default::default()
    };
    assert_eq!(
        pages(&row(5, 200.), 300., 700., &centered),
        vec![
            (0..1, 0.),
            (1..2, 150.),
            (2..3, 350.),
            (3..4, 550.),
            (4..5, 700.)
        ],
    );
    assert_eq!(
        pages(&row(4, 100.), 250., 150., &end),
        vec![(0..2, 0.), (2..3, 50.), (3..4, 150.)],
    );
}

#[test]
fn nearest_page_uses_the_first_tie_and_handles_no_pages() {
    let offsets = pages(&row(3, 300.), 300., 600., &CarouselOptions::default());
    assert_eq!(nearest_page(&offsets, 140.), Some(1));
    assert_eq!(nearest_page(&offsets, 150.), Some(1));
    assert_eq!(nearest_page(&offsets, 160.), Some(2));
    assert_eq!(nearest_page(&offsets, 900.), Some(3));
    assert_eq!(nearest_page(&[], 10.), None);
}

#[test]
fn item_visibility_requires_half_of_the_smaller_extent() {
    assert!(!slide_in_view(300., 600., 0., 300.));
    assert!(!slide_in_view(300., 600., 140., 300.));
    assert!(slide_in_view(300., 600., 150., 300.));
    assert!(slide_in_view(0., 1000., 500., 300.));
    assert!(slide_in_view(0., 1000., 850., 300.));
    assert!(!slide_in_view(0., 1000., 860., 300.));
}

#[gpui::test]
fn changing_slides_per_page_rebuilds_native_snap_targets(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let (view, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        Gallery {
            controller: controller.clone(),
            reasons: Rc::default(),
            reject: false,
            looping: false,
            slides_per_page: CarouselSlidesPerPage::Fixed(2),
        }
    });
    let width_of_first_page = || {
        let api = controller.0.instance().unwrap();
        api.geometry.borrow().pages[0].0.len()
    };
    visual.update(|window, app| window.draw(app).clear(app));
    visual.run_until_parked();
    assert_eq!(width_of_first_page(), 2);
    view.update(visual, |view, cx| {
        view.slides_per_page = CarouselSlidesPerPage::Fixed(1);
        cx.notify();
    });
    visual.update(|window, app| window.draw(app).clear(app));
    visual.run_until_parked();
    assert_eq!(width_of_first_page(), 1);
}

fn loop_view(extent: f32, max: f32) -> LoopView {
    LoopView {
        padding_start: 0.,
        extent,
        max,
        align: CarouselAlign::Start,
        per_page: CarouselSlidesPerPage::Fixed(1),
        rtl: false,
    }
}

#[test]
fn loop_track_reads_rotations_and_rejects_a_layout_that_did_not_rotate() {
    let mut slides = measured_slides(&row(5, 300.));
    for (index, slide) in slides.iter_mut().enumerate() {
        slide.start += 10. * index as f32;
    }
    let track = Track::measure(&slides, 0).unwrap();
    let rotated = track.place(3);
    assert_eq!(
        rotated.iter().map(|slide| slide.start).collect::<Vec<_>>(),
        [620., 930., 1240., 0., 310.]
    );
    assert_eq!(Track::measure(&rotated, 3), Some(track));
    assert!(Track::measure(&slides, 3).is_none());
    assert!(Track::measure(&slides[..1], 0).is_none());
}

#[test]
fn loop_pages_keep_original_order_after_rotation() {
    let track = Track::measure(&measured_slides(&row(5, 300.)), 0).unwrap();
    assert_eq!(
        track.pages(loop_view(300., 1200.), 3),
        vec![
            (0..1, 600.),
            (1..2, 900.),
            (2..3, 1200.),
            (3..4, 0.),
            (4..5, 300.)
        ],
    );
}

#[test]
fn loop_rotates_at_rest_or_to_keep_the_next_slide_ahead() {
    let track = Track::measure(&measured_slides(&row(5, 300.)), 0).unwrap();
    let view = loop_view(300., 1200.);
    assert_eq!(track.rotate(view, 0., 0, None, false), Some((3, 600.)));
    assert_eq!(track.rotate(view, 600., 3, None, false), Some((3, 0.)));
    assert_eq!(
        track.rotate(view, 1200., 0, Some((0, 1.)), true),
        Some((2, -600.))
    );
    assert_eq!(
        track.rotate(view, 600., 0, Some((3, 1.)), true),
        Some((0, 0.))
    );
}

#[test]
fn seamless_loop_requires_one_page_of_scroll_room_on_each_side() {
    let three = Track::measure(&measured_slides(&row(3, 300.)), 0).unwrap();
    let two = Track::measure(&measured_slides(&row(2, 300.)), 0).unwrap();
    let five = Track::measure(&measured_slides(&row(5, 100.)), 0).unwrap();
    assert!(three.fits(loop_view(300., 600.)));
    assert!(!two.fits(loop_view(300., 300.)));
    assert!(five.fits(loop_view(300., 200.)));
    let small = Track::measure(&measured_slides(&row(2, 100.)), 0).unwrap();
    assert_eq!(
        small.rotate(loop_view(300., 0.), 0., 0, Some((1, -1.)), false),
        None
    );
}

#[test]
fn rotation_ticks_each_interval_and_restarts_for_a_new_page() {
    let start = Instant::now();
    let interval = Duration::from_secs(1);
    let mut clock = RotationClock::default();
    let (first, _) = clock.begin(start, interval).unwrap();
    let (second, _) = {
        assert!(clock.expire(first));
        clock.begin(start + interval, interval).unwrap()
    };
    assert!(clock.expire(second));
    let (old, _) = clock.begin(start + 2 * interval, interval).unwrap();
    clock.reset();
    let new_page = start + Duration::from_millis(2900);
    let (new, delay) = clock.begin(new_page, interval).unwrap();
    assert_eq!(delay, interval);
    assert!(!clock.expire(old));
    assert_eq!(clock.deadline, Some(new_page + interval));
    assert!(clock.expire(new));
}

struct LoopGallery(CarouselController);
impl Render for LoopGallery {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        Carousel::new(CarouselOptions {
            controller: Some(self.0.clone()),
            orientation: CarouselOrientation::Vertical,
            r#loop: true,
            ..Default::default()
        })
        .id("carousel-loop-gallery")
        .child(
            CarouselViewport::new().w(px(140.)).h(px(50.)).child(
                CarouselContent::new().flex().flex_col().children(
                    ["One", "Two", "Three", "Four", "Five"]
                        .map(|name| CarouselItem::new(name).h(px(50.)).flex_none().child(name)),
                ),
            ),
        )
    }
}

#[gpui::test]
fn native_loop_keeps_the_active_slide_in_view_when_rotating(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        LoopGallery(controller.clone())
    });
    visual.update(|window, app| window.draw(app).clear(app));
    visual.run_until_parked();
    assert_eq!(controller.get_page_count(), Some(5));
    let assert_slide_at_top = |visual: &mut gpui::VisualTestContext, key| {
        visual.update(|window, app| {
            window.draw(app).clear(app);
            let api = controller.0.instance().unwrap();
            assert_ne!(api.rotation.get(), 0);
            let parts = api.context.parts();
            let viewport = parts.all("viewport")[0].bounds().unwrap();
            let item = parts.get("item", key).unwrap().bounds().unwrap();
            assert_eq!(item.origin.y, viewport.origin.y);
        });
    };
    assert_slide_at_top(visual, "One");
    assert_eq!(controller.get_progress(), 0.);
    visual.update(|_, app| assert!(controller.previous(CarouselPageOptions::default(), app)));
    assert_eq!(controller.get_page(), 5);
    assert_slide_at_top(visual, "Five");
    assert_eq!(controller.get_progress(), 4. / 5.);
}

#[test]
fn swipe_release_projects_velocity_in_physical_order_and_coasts_in_free_mode() {
    let pages = vec![(0..1, 100.), (1..2, 200.), (2..3, 0.)];
    assert_eq!(
        release_target(&pages, 10., 200., 0., false, false),
        Some((3, 0.))
    );
    assert_eq!(
        release_target(&pages, 10., 200., 2., false, false),
        Some((1, 100.))
    );
    assert_eq!(
        release_target(&pages, 10., 200., 2., true, false),
        Some((2, 200.))
    );
    assert_eq!(
        release_target(&pages, 195., 200., -1., false, false),
        Some((1, 100.))
    );
    let (page, offset) = release_target(&pages, 0., 200., 0.25, false, true).unwrap();
    assert_eq!(page, 1);
    assert!((offset - 124.75).abs() < 0.01);
}

struct FocusSlides {
    carousel: CarouselController,
    width: f32,
    clicks: Rc<Cell<usize>>,
    buttons: [gpui::FocusHandle; 2],
}

impl Render for FocusSlides {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement, StatefulInteractiveElement};
        Carousel::new(CarouselOptions {
            controller: Some(self.carousel.clone()),
            ..Default::default()
        })
        .child(
            CarouselViewport::new().w(px(self.width)).h(px(60.)).child(
                CarouselContent::new()
                    .flex()
                    .flex_none()
                    .w(px(200.))
                    .children(
                        ["one", "two"]
                            .into_iter()
                            .zip(&self.buttons)
                            .map(|(key, focus)| {
                                let clicks = self.clicks.clone();
                                CarouselItem::new(key).w(px(100.)).flex_none().child(
                                    div()
                                        .id(key)
                                        .track_focus(focus)
                                        .role(Role::Button)
                                        .size_full()
                                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                                        .child(key),
                                )
                            }),
                    ),
            ),
        )
    }
}

#[gpui::test]
fn keyboard_paging_skips_clipped_slides_and_hands_off_focus(cx: &mut TestAppContext) {
    let carousel = create_carousel_controller();
    let (view, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        FocusSlides {
            carousel: carousel.clone(),
            width: 100.,
            clicks: Rc::default(),
            buttons: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        }
    });
    visual.run_until_parked();
    visual.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(carousel.get_page_count(), Some(2));
        let buttons = view.read(cx).buttons.clone();
        buttons[0].focus(window, cx);
        window.focus_next(cx);
        assert!(!buttons[1].is_focused(window));
        buttons[0].focus(window, cx);
    });
    visual.simulate_keystrokes("shift-right");
    assert_eq!(carousel.get_page(), 1);
    visual.simulate_keystrokes("right");
    assert_eq!(carousel.get_page(), 2);
    visual.update(|window, _| {
        let api = carousel.0.instance().unwrap();
        assert!(
            api.context
                .parts()
                .get("item", "two")
                .unwrap()
                .focus()
                .is_focused(window)
        );
    });
}

#[gpui::test]
fn carousel_viewport_yields_its_tab_stop_to_a_visible_enabled_button(cx: &mut TestAppContext) {
    use crate::button::Button;
    use gpui::{FocusHandle, InteractiveElement};

    struct TabStops {
        carousel: CarouselController,
        before: FocusHandle,
        after: FocusHandle,
        button_disabled: Option<bool>,
        width: f32,
    }

    impl Render for TabStops {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            div()
                .child(
                    div()
                        .id("before-slides")
                        .track_focus(&self.before)
                        .size(px(10.)),
                )
                .child(
                    Carousel::new(CarouselOptions {
                        controller: Some(self.carousel.clone()),
                        slides_per_page: CarouselSlidesPerPage::Fixed(1),
                        ..Default::default()
                    })
                    .child(
                        CarouselViewport::new().w(px(self.width)).h(px(60.)).child(
                            CarouselContent::new()
                                .flex()
                                .flex_none()
                                .w(px(200.))
                                .child(
                                    CarouselItem::new("current")
                                        .w(px(100.))
                                        .flex_none()
                                        .children(self.button_disabled.map(|disabled| {
                                            Button::new()
                                                .disabled(disabled)
                                                .focusable_when_disabled(false)
                                                .aria_label("Slide action")
                                                .child("Slide action")
                                        })),
                                )
                                .child(
                                    CarouselItem::new("clipped").w(px(100.)).flex_none().child(
                                        Button::new()
                                            .aria_label("Clipped action")
                                            .child("Clipped action"),
                                    ),
                                ),
                        ),
                    ),
                )
                .child(
                    div()
                        .id("after-slides")
                        .track_focus(&self.after)
                        .size(px(10.)),
                )
        }
    }

    let mut page = crate::testing::mount(cx, |_, cx| {
        cx.set_reduce_motion(true);
        TabStops {
            carousel: create_carousel_controller(),
            before: cx.focus_handle().tab_stop(true),
            after: cx.focus_handle().tab_stop(true),
            button_disabled: None,
            width: 100.,
        }
    });
    let root = page.root().clone();
    let before = page.read(|view, _, _| view.before.clone());
    let stop = |page: &mut crate::testing::Mounted<TabStops>| {
        let owned = page.read(|view, window, _| {
            if view.after.is_focused(window) {
                return Some("after");
            }
            let carousel = view.carousel.0.instance().unwrap();
            let viewport = carousel.context.parts().get("viewport", "").unwrap();
            viewport.focus().is_focused(window).then_some("viewport")
        });
        if let Some(owned) = owned {
            return owned.to_owned();
        }
        let tree = page.accessibility_tree().unwrap();
        let focused = tree["gpui_focus"]
            .as_str()
            .expect("Tab kept a native focus stop");
        tree["nodes"][focused]["aria"]["label"]
            .as_str()
            .unwrap_or("unnamed stop")
            .to_owned()
    };

    for width in [100., 125.] {
        for (disabled, expected) in [
            (None, "viewport"),
            (Some(true), "viewport"),
            (Some(false), "Slide action"),
            (Some(true), "viewport"),
            (None, "viewport"),
        ] {
            root.update(page.context(), |view, cx| {
                view.width = width;
                view.button_disabled = disabled;
                cx.notify();
            });
            page.settle();
            page.context().update(|window, cx| before.focus(window, cx));
            page.keys("tab");
            assert_eq!(stop(&mut page), expected, "button disabled: {disabled:?}");
            page.keys("tab");
            assert_eq!(stop(&mut page), "after", "button disabled: {disabled:?}");
            page.keys("shift-tab");
            assert_eq!(stop(&mut page), expected, "button disabled: {disabled:?}");
        }
    }
}

#[gpui::test]
fn pressing_a_peeking_slide_pages_without_activating_its_button(cx: &mut TestAppContext) {
    let carousel = create_carousel_controller();
    let clicks = Rc::new(Cell::new(0));
    let (_, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        FocusSlides {
            carousel: carousel.clone(),
            width: 125.,
            clicks: clicks.clone(),
            buttons: [
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            ],
        }
    });
    visual.run_until_parked();
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_click(gpui::point(px(110.), px(8.)), Default::default());
    assert_eq!(clicks.get(), 0);
    assert_eq!(carousel.get_page(), 2);
    visual.update(|w, cx| w.draw(cx).clear(cx));
    visual.simulate_click(gpui::point(px(110.), px(8.)), Default::default());
    assert_eq!(clicks.get(), 1);
}

#[test]
fn horizontal_rtl_groups_from_the_right_even_with_an_incomplete_page() {
    let view = LoopView {
        extent: 200.,
        per_page: CarouselSlidesPerPage::Fixed(2),
        rtl: true,
        ..loop_view(200., 300.)
    };
    let items: Vec<_> = (0..5)
        .map(|index| {
            let start = index as f32 * 100.;
            (SharedString::from(index.to_string()), start, start + 100.)
        })
        .collect();
    assert_eq!(
        physical_groups(&measured_slides(&items), view),
        vec![0..1, 1..3, 3..5]
    );
}

struct LiveCarousel(CarouselOptions, usize);

impl Render for LiveCarousel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        Carousel::new(self.0.clone()).child(
            CarouselViewport::new().size(px(100.)).child(
                CarouselContent::new()
                    .flex()
                    .flex_none()
                    .w(px(100. * self.1 as f32))
                    .children((0..self.1).map(|i| {
                        CarouselItem::new(i.to_string())
                            .size(px(100.))
                            .child(i.to_string())
                    })),
            ),
        )
    }
}

#[gpui::test]
fn resize_offers_a_cancelable_change_and_disabled_forgets_geometry(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let options = CarouselOptions {
        controller: Some(controller.clone()),
        default_page: 5,
        on_page_change: Some(Rc::new({
            let reasons = reasons.clone();
            move |page, details| {
                reasons.borrow_mut().push((page, details.reason));
                details.cancel();
            }
        })),
        ..Default::default()
    };
    let (view, visual) = cx.add_window_view(|_, _| LiveCarousel(options, 4));
    crate::testing::settle(visual);
    assert_eq!(controller.get_page(), 4);
    assert!(reasons.borrow().is_empty());
    view.update(visual, |view, cx| {
        view.1 = 3;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(
        reasons.borrow().as_slice(),
        [(3, CarouselPageChangeReason::ContentResize)]
    );
    assert_eq!(controller.get_page(), 4);
    view.update(visual, |view, cx| {
        view.0.disabled = true;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(controller.get_page_count(), None);
    assert_eq!(controller.get_progress(), 0.);
    assert!(controller.can_next());
    view.update(visual, |view, cx| {
        view.0.disabled = false;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(controller.get_page_count(), Some(3));
    assert_eq!(controller.get_page(), 3);
    assert_eq!(controller.get_progress(), 1.);
    assert_eq!(reasons.borrow().len(), 1);
    view.update(visual, |view, cx| {
        view.1 = 0;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(controller.get_page_count(), None);
}

#[gpui::test]
fn user_paging_stops_playback_before_a_canceled_or_same_page_request(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let events = Rc::new(RefCell::new(Vec::new()));
    let options = CarouselOptions {
        controller: Some(controller.clone()),
        on_playing_change: Some(Rc::new({
            let events = events.clone();
            move |playing, details| {
                if !playing {
                    assert_eq!(details.reason, CarouselPlayingChangeReason::NextPress);
                    events.borrow_mut().push("stop");
                }
            }
        })),
        on_page_change: Some(Rc::new({
            let events = events.clone();
            move |_, details| {
                events.borrow_mut().push("page");
                details.cancel();
            }
        })),
        ..Default::default()
    };
    let (_, visual) = cx.add_window_view(|_, _| LiveCarousel(options, 3));
    crate::testing::settle(visual);
    for same_page in [false, true] {
        visual.update(|_, cx| {
            assert!(controller.play(Default::default(), cx));
            let request = CarouselPageOptions {
                reason: Some(CarouselPageChangeReason::NextPress),
                event: None,
            };
            if same_page {
                assert!(!controller.set_page(1, request, cx));
            } else {
                assert!(!controller.next(request, cx));
            }
        });
        assert!(!controller.is_playing());
        assert_eq!(controller.get_page(), 1);
    }
    assert_eq!(*events.borrow(), ["stop", "page", "stop"]);
}

#[gpui::test]
fn wheel_moves_only_the_enabled_axis_and_reports_one_rest(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let rests = Rc::new(RefCell::new(Vec::new()));
    let options = CarouselOptions {
        controller: Some(controller.clone()),
        on_page_change_complete: Some(Rc::new({
            let rests = rests.clone();
            move |page| rests.borrow_mut().push(page)
        })),
        on_page_change: Some(Rc::new(|_, details| {
            assert!(matches!(details.event, Some(InputEvent::Scroll(_))));
        })),
        ..Default::default()
    };
    let (view, visual) = cx.add_window_view(|_, cx| {
        cx.set_reduce_motion(true);
        LiveCarousel(options, 4)
    });
    crate::testing::settle(visual);
    let wheel = |shift| gpui::ScrollEvent {
        position: gpui::point(px(40.), px(40.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-80.))),
        modifiers: gpui::Modifiers {
            shift,
            ..Default::default()
        },
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    };
    visual.simulate_event(wheel(false));
    assert_eq!(controller.get_progress(), 0.);
    visual.simulate_event(wheel(true));
    assert!((controller.get_progress() - 80. / 300.).abs() < 0.001);
    visual.executor().advance_clock(Duration::from_millis(120));
    crate::testing::settle(visual);
    assert_eq!(controller.get_page(), 2);
    assert_eq!(rests.borrow().as_slice(), [2]);
    view.update(visual, |view, cx| {
        view.0.drag = false;
        cx.notify();
    });
    crate::testing::settle(visual);
    visual.simulate_event(wheel(true));
    visual.executor().advance_clock(Duration::from_millis(120));
    crate::testing::settle(visual);
    assert_eq!(controller.get_progress(), 1. / 3.);
    assert_eq!(rests.borrow().as_slice(), [2]);
}

#[gpui::test]
fn reverse_entry_skips_a_raw_gpui_control_inside_a_peek(cx: &mut TestAppContext) {
    use gpui::InteractiveElement;
    struct Outside {
        buttons: [gpui::FocusHandle; 2],
        after: gpui::FocusHandle,
    }
    impl Render for Outside {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let buttons = self.buttons.clone();
            div()
                .child(Carousel::new(CarouselOptions::default()).child(
                    CarouselViewport::new().w(px(125.)).h(px(60.)).child(
                        CarouselContent::new().w(px(200.)).flex_none().children(
                            buttons.into_iter().enumerate().map(|(i, focus)| {
                                CarouselItem::new(i.to_string())
                                    .size(px(100.))
                                    .child(div().id(i).track_focus(&focus).size_full())
                            }),
                        ),
                    ),
                ))
                .child(div().id("after").track_focus(&self.after).size(px(10.)))
        }
    }
    let mut page = crate::testing::mount(cx, |_, cx| Outside {
        buttons: [
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
        ],
        after: cx.focus_handle().tab_stop(true),
    });
    let after = page.read(|view, _, _| view.after.clone());
    page.context().update(|window, cx| {
        window.activate_window();
        after.focus(window, cx);
    });
    page.settle();
    page.keys("shift-tab");
    page.settle();
    assert!(page.read(|view, window, _| view.buttons[0].is_focused(window)));
}

#[gpui::test]
fn swipe_forwards_the_release_and_updates_subscribers_at_rest(cx: &mut TestAppContext) {
    let controller = create_carousel_controller();
    let released = Rc::new(Cell::new(false));
    let options = CarouselOptions {
        controller: Some(controller.clone()),
        on_page_change: Some(Rc::new({
            let released = released.clone();
            move |_, details| {
                assert_eq!(details.reason, CarouselPageChangeReason::Swipe);
                assert!(matches!(details.event, Some(InputEvent::MouseUp(_))));
                released.set(true);
            }
        })),
        ..Default::default()
    };
    let mut page = crate::testing::mount(cx, |_, cx| {
        cx.set_reduce_motion(true);
        LiveCarousel(options, 4)
    });
    let last = Rc::new(Cell::new(0.));
    let _listener = controller.subscribe({
        let controller = controller.clone();
        let last = last.clone();
        move || last.set(controller.get_progress())
    });
    page.drag(
        gpui::point(px(90.), px(40.)),
        gpui::point(px(10.), px(40.)),
        Default::default(),
    );
    page.settle();
    assert!(released.get());
    assert_eq!(controller.get_page(), 2);
    assert_eq!(last.get(), 1. / 3.);
}
