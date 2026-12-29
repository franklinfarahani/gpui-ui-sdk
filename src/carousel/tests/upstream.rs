use super::*;

struct BareCarousel {
    controller: CarouselController,
    mounted: bool,
    reasons: Rc<RefCell<Vec<(usize, CarouselPageChangeReason)>>>,
}

impl Render for BareCarousel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        if self.mounted {
            let reasons = self.reasons.clone();
            div().child(
                Carousel::new(CarouselOptions {
                    controller: Some(self.controller.clone()),
                    r#loop: true,
                    on_page_change: Some(Rc::new(move |page, event| {
                        reasons.borrow_mut().push((page, event.reason));
                    })),
                    ..Default::default()
                })
                .id("bare-carousel"),
            )
        } else {
            div()
        }
    }
}

#[gpui::test]
fn carousel_controller_pages_before_geometry_and_notifies_across_attachments(
    cx: &mut TestAppContext,
) {
    let controller = create_carousel_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let listener_controller = controller.clone();
    let _subscription = controller.subscribe({
        let seen = seen.clone();
        move || {
            seen.borrow_mut().push((
                listener_controller.get_page(),
                listener_controller.can_next(),
            ));
        }
    });
    let (view, visual) = cx.add_window_view(|_, _| BareCarousel {
        controller: controller.clone(),
        mounted: true,
        reasons: reasons.clone(),
    });
    crate::testing::settle(visual);
    assert_eq!(seen.borrow().last(), Some(&(1, true)));
    assert_eq!(controller.get_page_count(), None);
    assert_eq!(controller.get_progress(), 0.);
    assert!(controller.can_next());
    assert!(!controller.can_previous());

    visual.update(|_, app| {
        assert!(controller.next(Default::default(), app));
        assert_eq!(controller.get_page(), 2);
        assert_eq!(seen.borrow().last(), Some(&(2, true)));
        assert!(controller.previous(
            CarouselPageOptions {
                reason: Some(CarouselPageChangeReason::PreviousPress),
                ..Default::default()
            },
            app,
        ));
        assert!(!controller.previous(Default::default(), app));
    });
    assert_eq!(
        reasons.borrow().as_slice(),
        [
            (2, CarouselPageChangeReason::Imperative),
            (1, CarouselPageChangeReason::PreviousPress),
        ]
    );
    let previous_notifications = seen.borrow().len();
    view.update(visual, |view, cx| {
        view.mounted = false;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(seen.borrow().len(), previous_notifications + 1);
    assert_eq!(seen.borrow().last(), Some(&(1, false)));
    visual.update(|_, app| assert!(!controller.next(Default::default(), app)));

    view.update(visual, |view, cx| {
        view.mounted = true;
        cx.notify();
    });
    crate::testing::settle(visual);
    assert_eq!(seen.borrow().last(), Some(&(1, true)));
    visual.update(|_, app| assert!(controller.next(Default::default(), app)));
    assert_eq!(seen.borrow().last(), Some(&(2, true)));
}

struct WheelCarousel {
    controller: CarouselController,
    orientation: CarouselOrientation,
}

impl Render for WheelCarousel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let content = CarouselContent::new().flex();
        Carousel::new(CarouselOptions {
            controller: Some(self.controller.clone()),
            orientation: self.orientation,
            ..Default::default()
        })
        .id("wheel-carousel")
        .child(
            CarouselViewport::new().size(px(100.)).child(
                if self.orientation == CarouselOrientation::Vertical {
                    content.flex_col().h(px(300.)).flex_none()
                } else {
                    content.flex_row().w(px(300.)).flex_none()
                }
                .children(["One", "Two", "Three"].map(|label| {
                    CarouselItem::new(label)
                        .size(px(100.))
                        .flex_none()
                        .child(label)
                })),
            ),
        )
    }
}

#[gpui::test]
fn carousel_wheel_catches_running_motion_only_on_matching_axis(cx: &mut TestAppContext) {
    for (orientation, delta, shift, caught) in [
        (CarouselOrientation::Horizontal, (20., 0.), false, true),
        (CarouselOrientation::Horizontal, (0., 20.), false, false),
        (CarouselOrientation::Horizontal, (0., 20.), true, true),
        (CarouselOrientation::Vertical, (0., 20.), true, false),
    ] {
        let controller = create_carousel_controller();
        let (_, visual) = cx.add_window_view(|_, cx| {
            cx.set_reduce_motion(false);
            WheelCarousel {
                controller: controller.clone(),
                orientation,
            }
        });
        crate::testing::settle(visual);
        let api = controller.0.instance().unwrap();
        visual.update(|window, app| {
            assert!(controller.next(Default::default(), app));
            assert!(api.motion.get().is_some());
            window.dispatch_event(
                gpui::PlatformInput::Scroll(gpui::ScrollEvent {
                    position: gpui::point(px(40.), px(40.)),
                    delta: gpui::ScrollDelta::Pixels(gpui::point(px(delta.0), px(delta.1))),
                    modifiers: gpui::Modifiers {
                        shift,
                        ..Default::default()
                    },
                    touch_phase: gpui::TouchPhase::Moved,
                    source: gpui::ScrollSource::Pointer,
                }),
                app,
            );
            assert_eq!(api.motion.get().is_none(), caught);
            // A test window has a frozen clock. Finish any uncaught spring
            // before parking the executor for the next axis.
            app.set_reduce_motion(true);
            assert!(controller.previous(Default::default(), app));
        });
    }
}

#[test]
fn carousel_auto_grouping_keeps_gaps_and_oversized_slides() {
    let options = CarouselOptions {
        slides_per_page: CarouselSlidesPerPage::Auto,
        ..Default::default()
    };
    let spaced = (0..7)
        .map(|i| {
            let start = i as f32 * 110.;
            (i.to_string().into(), start, start + 100.)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        pages(&spaced, 320., 440., &options),
        vec![(0..3, 0.), (3..6, 330.), (6..7, 440.)],
    );
    let oversized = [("large".into(), 0., 500.), ("small".into(), 500., 600.)];
    assert_eq!(
        pages(&oversized, 320., 280., &options),
        vec![(0..1, 0.), (1..2, 280.)],
    );
}
