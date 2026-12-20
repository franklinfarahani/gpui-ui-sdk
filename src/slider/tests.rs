use super::*;
use crate::kernel::define_primitive;
use gpui::{
    Context, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext, point, px,
};
#[test]
fn neighboring_bounds_limit_keyboard_and_are_accessible() {
    let o = SliderOptions {
        min_steps_between_thumbs: 5.,
        ..Default::default()
    };
    assert_eq!(o.bounds(&[20., 80.], 0), (0., 75.));
    assert_eq!(o.bounds(&[20., 80.], 1), (25., 100.));
    let mut v = SliderValues::from([20., 80.]);
    v.move_thumb(0, 90., &o);
    assert_eq!(v.as_ref(), [75., 80.]);
    assert_eq!(o.bounds(&[0., 0.], 0), (0., 0.));
    assert_eq!(o.bounds(&[100., 100., 100.], 2), (100., 100.));
    assert_eq!(SliderValues::from([0., 0.]).snapped(&o).as_ref(), [0., 5.]);
    assert_eq!(o.percent(50.), 50.);
    assert_eq!(SliderOptions { max: 200., ..o }.percent(25.), 12.5);
}
#[test]
fn thumb_accessible_value_text_preserves_small_steps_and_locale() {
    let mut o = SliderOptions {
        step: 0.001,
        locale: Some("de-DE".into()),
        ..Default::default()
    };
    assert_eq!(o.format(0.001), "0,001");
    o.locale = Some("en-US".into());
    assert_eq!(o.format(0.001), "0.001");
    o.format = Some(number::NumberFormat::Custom(&|n| format!("{n} kg")));
    assert_eq!(o.format(20.), "20 kg");
}
#[gpui::test]
fn range_controller_normalizes_values_and_honors_locks(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut o = SliderOptions {
            step: 5.,
            default_value: Some([20., 80.].into()),
            name: Some("price".into()),
            ..Default::default()
        };
        let p = define_primitive::<SliderApi>().create("s", o.clone());
        let mut data = FormData::default();
        p.entries(&mut data);
        assert_eq!(data.get("price").unwrap().as_ref(), "20/80");
        assert!(p.set_value([123., 12.], Default::default(), cx));
        assert_eq!(p.get_value().as_ref(), [10., 100.]);
        assert!(!p.set_value([10., 100.], Default::default(), cx));
        o.max = 60.;
        o.min = 30.;
        p.set_options(o.clone());
        assert_eq!(p.get_value().as_ref(), [30., 60.]);
        o.max = f64::NAN;
        p.set_options(o.clone());
        assert_eq!(p.get_value().as_ref(), [30., 60.]);
        o.max = 100.;
        o.disabled = true;
        p.set_options(o.clone());
        assert!(!p.set_value([35., 55.], Default::default(), cx));
        o.disabled = false;
        o.read_only = true;
        p.set_options(o);
        assert!(!p.set_value([35., 55.], Default::default(), cx));
    });
}
#[gpui::test]
fn controlled_preview_veto_and_signed_zero(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut o = SliderOptions {
            min: -1.,
            value: Some(0.0.into()),
            on_value_change: Some(Rc::new(|v, d| {
                assert!(matches!(v, SliderValues::Single(7.)));
                assert_eq!(d.reason, Reason::Imperative);
                assert_eq!(d.thumb, None);
                d.cancel();
            })),
            ..Default::default()
        };
        let p = define_primitive::<SliderApi>().create("s", o.clone());
        assert!(!p.set_value(7., Default::default(), cx));
        assert_eq!(p.get_value(), 0.0.into());
        o.value = Some((-0.0).into());
        assert!(p.preview(&o, false).is_some());
        assert!(p.preview(&p.context.options(), false).is_none());
        p.set_options(o);
        assert!(p.get_value().as_ref()[0].is_sign_negative());
    });
}
struct View(SliderOptions);
impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Slider::with_options(self.0.clone())
            .w(gpui::px(200.))
            .child(
                SliderControl::new().w_full().h_8().child(
                    SliderTrack::new()
                        .relative()
                        .size_full()
                        .children((0..2).map(|i| {
                            SliderThumb::new()
                                .index(i)
                                .size(px(16.))
                                .aria_label(if i == 0 { "Low" } else { "High" })
                        })),
                ),
            )
            .child(SliderValue::new())
    }
}
#[gpui::test]
fn press_resolves_distance_and_stacks(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let c = controller.clone();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let heard = commits.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        View(SliderOptions {
            controller: Some(c),
            default_value: Some([50., 50.].into()),
            on_value_commit: Some(Rc::new(move |v, d| {
                heard.borrow_mut().push((v.clone(), d.thumb, d.reason))
            })),
            ..Default::default()
        })
    });
    cx.run_until_parked();
    let track = cx.debug_bounds("slider-track").unwrap();
    let at = |f| point(track.left() + track.size.width * f, track.center().y);
    cx.simulate_mouse_down(at(0.5), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.75), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(0.75), MouseButton::Left, Modifiers::default());
    assert_eq!(
        *commits.borrow(),
        [([50., 75.].into(), Some(1), Reason::Drag)]
    );
    cx.simulate_mouse_down(at(0.2), MouseButton::Left, Modifiers::default());
    assert_eq!(controller.get_value().unwrap().as_ref(), [20., 75.]);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(at(0.2), MouseButton::Left, Modifiers::default());
    assert_eq!(controller.get_value().unwrap().as_ref(), [50., 75.]);
    assert_eq!(commits.borrow().len(), 1);
}
#[gpui::test]
fn edge_alignment_and_keyboard_follow_measured_thumb_bounds(cx: &mut TestAppContext) {
    let c = create_slider_controller();
    let ctrl = c.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        View(SliderOptions {
            controller: Some(ctrl),
            default_value: Some([0., 100.].into()),
            min_steps_between_thumbs: 5.,
            thumb_alignment: ThumbAlignment::Edge,
            ..Default::default()
        })
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let track = cx.debug_bounds("slider-track").unwrap();
    let p = c.0.instance().unwrap();
    let thumb = |i| p.context.parts().get("thumb", i).unwrap().bounds().unwrap();
    assert_eq!(thumb("0").left(), track.left());
    assert_eq!(thumb("1").right(), track.right());
    cx.update(|w, cx| c.focus(Some(0), w, cx));
    cx.simulate_keystrokes("end");
    assert_eq!(c.get_value().unwrap().as_ref(), [95., 100.]);
    let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
    assert!(
        tree.contains("Low") && tree.contains("High") && tree.contains("95"),
        "{tree}"
    );
}

#[gpui::test]
fn thumb_ranges_follow_live_neighbors_and_the_number_of_values(cx: &mut TestAppContext) {
    let c = create_slider_controller();
    let ctrl = c.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        View(SliderOptions {
            controller: Some(ctrl),
            default_value: Some([10., 30., 50., 70.].into()),
            min_steps_between_thumbs: 5.,
            ..Default::default()
        })
    });
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let track = cx.debug_bounds("slider-track").unwrap();
    let at = |x| point(track.left() + track.size.width * x, track.center().y);
    cx.simulate_mouse_down(at(0.3), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.6), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(0.6), MouseButton::Left, Modifiers::default());
    assert_eq!(c.get_value().unwrap().as_ref(), [10., 45., 50., 70.]);
    cx.update(|w, app| c.focus(Some(0), w, app));
    cx.simulate_keystrokes("end");
    assert_eq!(c.get_value().unwrap().as_ref(), [40., 45., 50., 70.]);
    for v in [vec![5., 40., 60., 80., 95.], vec![5., 40., 60.]] {
        cx.update(|_, app| assert!(c.set_value(v.clone(), Default::default(), app)));
        cx.run_until_parked();
        assert_eq!(c.get_value().unwrap().as_ref(), v);
        let tree = cx.update(|w, app| {
            w.draw(app).clear(app);
            w.debug_a11y_tree_json().unwrap()
        });
        assert!(tree.contains("35") && tree.contains("55"), "{tree}");
    }
}

#[gpui::test]
fn dropped_slider_previews_preserve_shape_and_signed_zero_text(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for (original, other) in [
            (SliderValues::Single(0.), SliderValues::Single(-0.)),
            ([0., 1.].into(), [-0., 1.].into()),
        ] {
            let mut options = SliderOptions {
                value: Some(original.clone()),
                min: -1.,
                max: 1.,
                locale: Some("en-US".into()),
                ..Default::default()
            };
            let p = define_primitive::<SliderApi>().create("signed", options.clone());
            for next in [other, original] {
                let mut proposed = options.clone();
                proposed.value = Some(next.clone());
                assert!(p.preview(&proposed, false).is_some());
                assert!(p.preview(&options, false).is_none());
                p.set_options(proposed.clone());
                options = proposed;
                let v = p.get_value();
                assert_eq!(v, next);
                assert_eq!(
                    options.format(v.as_ref()[0]),
                    if next.as_ref()[0].is_sign_negative() {
                        "-0"
                    } else {
                        "0"
                    }
                );
            }
        }
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        let p = define_primitive::<SliderApi>().create(
            "number",
            SliderOptions {
                default_value: Some(5.0.into()),
                on_value_change: Some(Rc::new(move |v, d| {
                    log.borrow_mut().push((v.clone(), d.reason))
                })),
                ..Default::default()
            },
        );
        assert!(p.set_value(7., Default::default(), cx));
        assert_eq!(
            *events.borrow(),
            [(SliderValues::Single(7.), Reason::Imperative)]
        );
    });
}

#[derive(Default)]
struct GestureLog {
    commits: RefCell<Vec<SliderValues>>,
    controller: SliderController,
}
impl GestureLog {
    fn mount<'a>(
        self: &Rc<Self>,
        cx: &'a mut TestAppContext,
    ) -> (gpui::Entity<View>, &'a mut gpui::VisualTestContext) {
        let log = self.clone();
        let controller = self.controller.clone();
        cx.add_window_view(move |_, _| {
            View(SliderOptions {
                controller: Some(controller),
                default_value: Some([0., 100.].into()),
                on_value_commit: Some(Rc::new(move |v, _| {
                    log.commits.borrow_mut().push(v.clone())
                })),
                ..Default::default()
            })
        })
    }
}

#[gpui::test]
fn replacement_slider_press_commits_each_pointer_session_once(cx: &mut TestAppContext) {
    let log = Rc::new(GestureLog::default());
    let (_, cx) = log.mount(cx);
    let at = |x| point(px(x), px(16.));
    cx.simulate_mouse_down(at(20.), MouseButton::Left, Modifiers::default());
    assert!(log.commits.borrow().is_empty());
    cx.simulate_mouse_down(at(160.), MouseButton::Left, Modifiers::default());
    assert_eq!(*log.commits.borrow(), [[10., 100.].into()]);
    cx.simulate_mouse_up(at(160.), MouseButton::Left, Modifiers::default());
    assert_eq!(
        *log.commits.borrow(),
        [[10., 100.].into(), [10., 80.].into()]
    );
}

#[gpui::test]
fn making_a_range_read_only_commits_and_stops_the_drag(cx: &mut TestAppContext) {
    let log = Rc::new(GestureLog::default());
    let (view, cx) = log.mount(cx);
    cx.simulate_mouse_down(
        point(px(20.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.update(|w, app| {
        view.update(app, |v, cx| {
            v.0.read_only = true;
            cx.notify();
        });
        w.draw(app).clear(app);
    });
    cx.simulate_mouse_move(
        point(px(50.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(px(50.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(*log.commits.borrow(), [[10., 100.].into()]);
    assert_eq!(log.controller.get_value(), Some([10., 100.].into()));
}

#[gpui::test]
fn removing_the_slider_mid_drag_discards_its_commit(cx: &mut TestAppContext) {
    struct Empty;
    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
        }
    }
    let log = Rc::new(GestureLog::default());
    let (view, cx) = log.mount(cx);
    cx.simulate_mouse_down(
        point(px(20.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(log.controller.get_value(), Some([10., 100.].into()));
    drop(view);
    cx.update(|w, app| {
        w.replace_root(app, |_, _| Empty);
        w.simulate_next_frame(app);
    });
    cx.simulate_mouse_up(
        point(px(60.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(log.commits.borrow().is_empty());
}

#[gpui::test]
fn slider_touch_ignores_a_second_finger_and_commits_on_cancel(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchId, TouchPhase::*};
    let log = Rc::new(GestureLog::default());
    let (_, cx) = log.mount(cx);
    for (id, phase, x) in [
        (1, Started, 20.),
        (2, Started, 160.),
        (2, Moved, 180.),
        (2, Ended, 180.),
        (1, Moved, 80.),
        (1, Cancelled, 80.),
    ] {
        cx.simulate_event(TouchEvent {
            id: TouchId(id),
            phase,
            position: point(px(x), px(16.)),
            ..Default::default()
        });
    }
    assert_eq!(*log.commits.borrow(), [[40., 100.].into()]);
}

#[gpui::test]
fn slider_validates_agent_values_and_restores_thumbs_on_the_current_grid(cx: &mut TestAppContext) {
    use crate::agent::Control as _;
    use gpui::AppContext;
    use serde_json::json;
    let binding = cx.new(|cx| {
        SliderBinding::new(
            "price",
            SliderOptions {
                step: 5.,
                default_value: Some([10., 20.].into()),
                ..Default::default()
            },
            |s| s,
            cx,
        )
    });
    binding.update(cx, |slider, cx| {
        for bad in [json!([10]), json!([10, 120]), json!(3), json!(["0", 1])] {
            assert!(slider.apply("setValue", &[bad], cx).is_err());
        }
        slider.apply("setValue", &[json!([81, 12])], cx).unwrap();
        assert_eq!(slider.get_value().as_ref(), [10., 80.]);
    });
}

#[gpui::test]
fn interrupted_range_drag_commits_before_starting_a_replacement(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let c = controller.clone();
    let count = Rc::new(std::cell::Cell::new(0));
    let calls = count.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        let ctrl = c.clone();
        View(SliderOptions {
            controller: Some(c),
            default_value: Some([0., 100.].into()),
            on_value_commit: Some(Rc::new(move |_, _| {
                calls.set(calls.get() + 1);
                let p = ctrl.0.instance().unwrap();
                let mut options = (*p.options()).clone();
                options.disabled = true;
                p.set_options(options);
            })),
            ..Default::default()
        })
    });
    for x in [20., 160.] {
        cx.simulate_mouse_down(
            point(px(x), px(16.)),
            MouseButton::Left,
            Modifiers::default(),
        );
    }
    cx.simulate_mouse_up(
        point(px(160.), px(16.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(count.get(), 1);
    assert_eq!(controller.get_value(), Some([10., 100.].into()));
}

#[gpui::test]
fn submitted_range_restores_on_the_slider_grid(cx: &mut TestAppContext) {
    cx.update(|app| {
        let p = define_primitive::<SliderApi>().create(
            "price",
            SliderOptions {
                default_value: Some([0., 100.].into()),
                name: Some("price".into()),
                step: 5.,
                ..Default::default()
            },
        );
        assert!(p.set_value(
            number::parse_range("19/82").unwrap(),
            Default::default(),
            app
        ));
        let mut data = FormData::default();
        p.entries(&mut data);
        let text = data.get("price").unwrap();
        assert_eq!(text.as_ref(), "20/80");
        assert_eq!(number::parse_range(text.as_ref()), Some(vec![20., 80.]));
        assert!(number::parse_range("20/x").is_none());
        assert_eq!(number::parse_range("42"), Some(vec![42.]));
    });
}

#[gpui::test]
fn locking_a_mounted_slider_finishes_agent_history(cx: &mut TestAppContext) {
    use crate::agent::{Access, Agent, Control as _};
    use gpui::AppContext as _;
    let locked = Rc::new(std::cell::Cell::new(false));
    let read_only = locked.clone();
    let (slider, cx) = cx.add_window_view(|_, cx| {
        SliderBinding::new(
            "Price",
            SliderOptions {
                default_value: Some([0., 100.].into()),
                ..Default::default()
            },
            move |slider| {
                slider.read_only(read_only.get()).child(
                    SliderControl::new()
                        .relative()
                        .w(px(200.))
                        .h(px(32.))
                        .child(
                            SliderTrack::new()
                                .relative()
                                .size_full()
                                .child(SliderThumb::new().size(px(10.)))
                                .child(SliderThumb::new().index(1).size(px(10.))),
                        ),
                )
            },
            cx,
        )
    });
    let agent = cx.update(|_, cx| {
        cx.new(|cx| {
            let mut agent = Agent::new(8);
            agent.track(&slider, Access::Interactive, cx);
            agent
        })
    });
    let at = point(px(40.), px(16.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    assert!(slider.read_with(cx, |slider, _| slider.inspect().editing));
    cx.update(|window, app| {
        locked.set(true);
        slider.update(app, |_, cx| cx.notify());
        window.draw(app).clear(app);
    });
    cx.run_until_parked();
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert!(!slider.read_with(cx, |slider, _| slider.inspect().editing));
    assert_eq!(agent.read_with(cx, |agent, _| agent.history().1), 1);

    cx.update(|window, app| {
        locked.set(false);
        slider.update(app, |_, cx| cx.notify());
        window.draw(app).clear(app);
        agent.update(app, |agent, cx| agent.seek(0, cx).unwrap());
    });
    assert_eq!(
        slider.read_with(cx, |slider, _| slider.get_value().clone()),
        [0., 100.].into()
    );
}
