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
        assert_eq!(
            data.get("price")
                .and_then(crate::forms::FormValue::as_text)
                .unwrap()
                .as_ref(),
            "20/80"
        );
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
                        .child(SliderIndicator::new())
                        .children(
                            (0..self
                                .0
                                .default_value
                                .as_ref()
                                .map_or(2, |v| v.as_ref().len()))
                                .map(|i| {
                                    SliderThumb::new()
                                        .index(i)
                                        .size(px(16.))
                                        .aria_label(if i == 0 { "Low" } else { "High" })
                                }),
                        ),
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
    let (view, cx) = cx.add_window_view(move |_, _| {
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
    cx.simulate_mouse_down(at(0.45), MouseButton::Left, Modifiers::default());
    assert_eq!(c.get_value().unwrap().as_ref(), [10., 30., 45., 70.]);
    for (f, value) in [(0.48, 48.), (0.9, 65.)] {
        cx.simulate_mouse_move(at(f), MouseButton::Left, Modifiers::default());
        cx.update(|w, app| w.simulate_next_frame(app));
        assert_eq!(c.get_value().unwrap().as_ref(), [10., 30., value, 70.]);
    }
    cx.simulate_mouse_up(at(0.9), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(at(0.1), MouseButton::Left, Default::default());
    cx.simulate_mouse_move(at(0.15), MouseButton::Left, Default::default());
    cx.simulate_mouse_up(at(0.15), MouseButton::Left, Default::default());
    cx.update(|w, app| c.focus(Some(3), w, app));
    cx.simulate_keystrokes("right");
    assert_eq!(c.get_value().unwrap().as_ref(), [15., 30., 65., 71.]);
    cx.simulate_keystrokes("end");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("end").unwrap(),
    });
    assert_eq!(c.get_value().unwrap().as_ref(), [15., 30., 65., 100.]);
    cx.update(|window, app| {
        let instance = c.0.instance().unwrap();
        let context = PartContext {
            props: Rc::new(SliderThumbProps { index: 1 }),
            handle: instance.context.parts().get("thumb", "1").unwrap(),
            instance,
            around: Default::default(),
        };
        SliderThumbPart::slot().adjust.unwrap()(
            &context,
            gpui::accesskit::Action::SetValue,
            Some(&gpui::accesskit::ActionData::NumericValue(25.)),
            window,
            app,
        );
        assert_eq!(c.get_value(), Some([15., 25., 65., 100.].into()));
        assert!(c.set_value([5., 40., 60., 95.], Default::default(), app));
    });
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
    for options in [
        SliderOptions {
            max: 80.,
            ..Default::default()
        },
        SliderOptions {
            step: 5.,
            ..Default::default()
        },
        SliderOptions {
            min_steps_between_thumbs: 0.,
            ..Default::default()
        },
        SliderOptions {
            locale: Some("ar-EG".into()),
            ..Default::default()
        },
        SliderOptions {
            orientation: NumberOrientation::Vertical,
            ..Default::default()
        },
    ] {
        view.update(cx, |v, cx| {
            v.0 = SliderOptions {
                controller: Some(c.clone()),
                default_value: Some([10., 30., 50., 70.].into()),
                ..options
            };
            cx.notify();
        });
        crate::testing::settle(cx);
        let instance = c.0.instance().unwrap();
        let o = instance.options();
        let mut fresh = (*o).clone();
        fresh.controller = None;
        fresh.value = Some([5., 40., 60.].into());
        let other = define_primitive::<SliderApi>().create("fresh", fresh);
        assert_eq!(instance.get(), other.get());
        let part = SliderThumbPart::slot()
            .part(&PartContext {
                props: Rc::new(SliderThumbProps { index: 1 }),
                handle: instance.context.parts().get("thumb", "1").unwrap(),
                instance,
                around: Default::default(),
            })
            .unwrap();
        assert_eq!(part.state().orientation, o.orientation);
        assert_eq!(part.attrs().value.as_deref(), Some(o.format(40.).as_str()));
        let gap = o.min_steps_between_thumbs * o.step;
        assert_eq!(
            part.attrs().numeric_range,
            Some((5. + gap, 60. - gap, Some(40.)))
        );
    }
    cx.update(|w, app| c.0.instance().unwrap().reset(w, app));
    assert_eq!(c.get_value(), Some([10., 30., 50., 70.].into()));
    view.update(cx, |v, cx| {
        v.0.disabled = true;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|_, app| assert!(!c.set_value([5., 40., 60.], Default::default(), app)));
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
                let unchanged = p.subscribe(|| panic!("a dropped preview notified the owner"));
                p.set_options(options.clone());
                drop(unchanged);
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
fn escape_restores_range_and_consumes_the_rest_of_the_drag(cx: &mut TestAppContext) {
    let log = Rc::new(GestureLog::default());
    let (_, cx) = log.mount(cx);
    let at = |x| point(px(x), px(16.));
    cx.simulate_mouse_down(at(20.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(60.), MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_ne!(log.controller.get_value().unwrap().as_ref(), [0., 100.]);
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_move(at(80.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(80.), MouseButton::Left, Modifiers::default());
    assert_eq!(log.controller.get_value().unwrap().as_ref(), [0., 100.]);
    assert!(log.commits.borrow().is_empty());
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
    let (view, cx) = log.mount(cx);
    view.update(cx, |view, cx| {
        let commit = view.0.on_value_commit.take().unwrap();
        view.0.on_value_commit = Some(Rc::new(move |value, details| {
            assert_eq!(details.source, ChangeSource::Touch);
            assert!(
                matches!(&details.event, Some(InputEvent::TouchDrag(t)) if t.phase == Cancelled)
            );
            commit(value, details);
        }));
        cx.notify();
    });
    crate::testing::settle(cx);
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
        let text = data
            .get("price")
            .and_then(crate::forms::FormValue::as_text)
            .unwrap();
        assert_eq!(text.as_ref(), "20/80");
        assert_eq!(number::parse_range(text.as_ref()), Some(vec![20., 80.]));
        assert!(number::parse_range("20/x").is_none());
        assert_eq!(number::parse_range("42"), Some(vec![42.]));
    });
}

#[gpui::test]
fn form_data_matches_the_browser_number_string_for_either_value_shape(cx: &mut TestAppContext) {
    cx.update(|_| {
        for (value, expected) in [
            (SliderValues::Single(-0.), "0"),
            (SliderValues::Range(vec![-0., 1e-7, 1e21]), "0/1e-7/1e+21"),
        ] {
            let slider = define_primitive::<SliderApi>().create(
                "number",
                SliderOptions {
                    min: -1.,
                    max: 1e21,
                    step: 1e-7,
                    value: Some(value),
                    name: Some("number".into()),
                    ..Default::default()
                },
            );
            let mut data = FormData::default();
            slider.entries(&mut data);
            let text = data
                .get("number")
                .and_then(crate::forms::FormValue::as_text)
                .unwrap();
            assert_eq!(text.as_ref(), expected);
        }
    });
}

#[gpui::test]
fn mounted_slider_guards_parts_and_agent_when_disabled(app: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use gpui::{AppContext as _, Entity, Focusable as _, div};
    use serde_json::json;
    use std::cell::Cell;

    struct Volume {
        slider: Entity<SliderBinding>,
        disabled: Rc<Cell<(bool, bool)>>,
    }

    impl Render for Volume {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            FieldSet::new()
                .disabled(self.disabled.get().1)
                .child(self.slider.clone())
        }
    }

    let disabled = Rc::new(Cell::new((false, false)));
    let changes = Rc::new(Cell::new(0));
    let commits = Rc::new(Cell::new(0));
    let slider = app.new(|cx| {
        let disabled = disabled.clone();
        let changes = changes.clone();
        let commits = commits.clone();
        SliderBinding::new(
            "Volume",
            SliderOptions {
                default_value: Some(10.0.into()),
                // The composed root overrides this default on each render.
                disabled: true,
                ..Default::default()
            },
            move |slider| {
                let (direct, inherited) = disabled.get();
                let disabled = direct || inherited;
                let changes = changes.clone();
                let commits = commits.clone();
                slider
                    .disabled(direct)
                    .on_value_change(move |_, _| changes.set(changes.get() + 1))
                    .on_value_commit(move |_, _| commits.set(commits.get() + 1))
                    .child(
                        SliderControl::new()
                            .render(move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                assert_eq!(props.attrs_mut().disabled, disabled);
                                props.apply(div().w(px(200.)).h(px(32.)))
                            })
                            .child(
                                SliderTrack::new()
                                    .render(move |mut props, state, _, _| {
                                        assert_eq!(state.disabled, disabled);
                                        assert_eq!(props.attrs_mut().disabled, disabled);
                                        props.apply(div().relative().size_full())
                                    })
                                    .child(SliderIndicator::new().render(
                                        move |mut props, state, _, _| {
                                            assert_eq!(state.disabled, disabled);
                                            assert_eq!(props.attrs_mut().disabled, disabled);
                                            props.apply(div())
                                        },
                                    ))
                                    .child(SliderThumb::new().aria_label("Volume").render(
                                        move |mut props, state, _, _| {
                                            assert_eq!(state.disabled, disabled);
                                            assert_eq!(props.attrs_mut().disabled, disabled);
                                            props.apply(div().size(px(16.)))
                                        },
                                    )),
                            ),
                    )
            },
            cx,
        )
    });
    let (view, cx) = app.add_window_view(|_, _| Volume {
        slider: slider.clone(),
        disabled: disabled.clone(),
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&slider, Access::Interactive, cx);
        agent
    });

    for (direct, inherited) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        let locked = direct || inherited;
        disabled.set((direct, inherited));
        view.update(cx, |_, cx| cx.notify());
        slider.update(cx, |_, cx| cx.notify());
        crate::testing::settle(cx);
        let before = (changes.get(), commits.get());
        let value = |cx: &gpui::VisualTestContext| {
            slider.read_with(cx, |slider, _| slider.get_value().clone())
        };
        assert_eq!(value(cx), 10.0.into());

        cx.update(|window, cx| window.blur(cx));
        cx.simulate_click(point(px(100.), px(16.)), Modifiers::default());
        crate::testing::settle(cx);
        assert_eq!(value(cx), if locked { 10. } else { 50. }.into());
        cx.update(|window, cx| {
            let thumb = slider.read(cx).focus_handle(cx);
            assert_eq!(thumb.is_focused(window), !locked);
            // A disabled slider must ignore a key even if focus is assigned programmatically.
            thumb.focus(window, cx);
        });
        cx.simulate_keystrokes("right");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("right").unwrap(),
        });
        crate::testing::settle(cx);
        let expected = if locked { 10. } else { 51. };
        assert_eq!(value(cx), expected.into());
        let input_events = 2 * usize::from(!locked);
        assert_eq!(
            (changes.get(), commits.get()),
            (before.0 + input_events, before.1 + input_events)
        );

        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let state = &snapshot[0].state;
            assert_eq!(state.properties.get("disabled"), Some(&json!(locked)));
            assert_eq!(state.actions.is_empty(), locked);
            assert_eq!(state.value, json!(expected));
            let result = agent.act(
                &[AgentStep {
                    r#ref: snapshot[0].id.clone(),
                    action: "setValue".into(),
                    args: vec![json!(if locked { 25. } else { 10. })],
                }],
                cx,
            );
            assert_eq!(result.is_err(), locked, "{result:?}");
            assert_eq!(agent.snapshot(cx)[0].state.value, json!(10.));
        });
        assert_eq!(value(cx), 10.0.into());
        assert_eq!(changes.get(), before.0 + 3 * usize::from(!locked));
        // Pinned agent.test.ts:3481 commits an applied setValue once. A
        // direct or inherited lock still blocks both change and commit.
        assert_eq!(
            commits.get(),
            before.1 + input_events + usize::from(!locked)
        );
    }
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

#[cfg(debug_assertions)]
#[gpui::test]
fn development_reports_the_drag_commit_with_its_source(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let slider = define_primitive::<SliderApi>().create("s1", SliderOptions::default());
        let edit = Edit {start:slider.get_value(),index:Some(0),reason:Reason::Drag,event:None};
        assert!(slider.adjust(0,60.,Reason::Drag,None,cx));
        slider.commit(edit,cx);
        let events = crate::kernel::dev::events::take("slider");
        let commits = events.into_iter().filter(|e| e["type"]=="commit").collect::<Vec<_>>();
        assert_eq!(commits, [serde_json::json!({"type":"commit","id":"s1","component":"slider","key":"value","value":60.0,"reason":"drag","source":"programmatic"})]);
    });
}

#[gpui::test]
fn range_thumb_keeps_identity_when_dragging_toward_its_neighbor_and_vetoed(
    cx: &mut TestAppContext,
) {
    let controller = create_slider_controller();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let commits = Rc::new(RefCell::new(Vec::new()));
    let (recorded, committed) = (proposals.clone(), commits.clone());
    let (view, cx) = cx.add_window_view(|_, _| {
        View(SliderOptions {
            controller: Some(controller.clone()),
            value: Some([25., 65.].into()),
            on_value_change: Some(Rc::new(move |value, details| {
                recorded
                    .borrow_mut()
                    .push((value.clone(), details.thumb, details.reason));
                if value.as_ref()[0] == 65. {
                    details.cancel();
                }
            })),
            on_value_commit: Some(Rc::new(move |value, details| {
                committed
                    .borrow_mut()
                    .push((value.clone(), details.thumb, details.reason));
            })),
            ..Default::default()
        })
    });
    crate::testing::settle(cx);
    let track = cx.debug_bounds("slider-track").unwrap();
    let at = |fraction| point(track.left() + track.size.width * fraction, track.center().y);
    let thumb = controller
        .0
        .instance()
        .unwrap()
        .context
        .parts()
        .get("thumb", "0")
        .unwrap();
    let start = thumb.bounds().unwrap().center();

    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.9), MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(
        proposals.borrow().as_slice(),
        [([65., 65.].into(), Some(0), Reason::Drag)]
    );
    assert_eq!(controller.get_value().unwrap().as_ref(), [25., 65.]);
    cx.update(|window, _| assert!(thumb.focus().is_focused(window)));

    cx.simulate_mouse_move(at(0.5), MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    let (value, index, reason) = proposals.borrow().last().unwrap().clone();
    assert_eq!((index, reason), (Some(0), Reason::Drag));
    assert!(value.as_ref()[0] > 25. && value.as_ref()[0] < 65.);
    assert_eq!(value.as_ref()[1], 65.);
    assert!(commits.borrow().is_empty());
    view.update(cx, |view, cx| {
        view.0.value = Some(value.clone());
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_mouse_up(at(0.5), MouseButton::Left, Modifiers::default());
    assert_eq!(
        commits.borrow().as_slice(),
        [(value, Some(0), Reason::Drag)]
    );
    cx.update(|window, _| assert!(thumb.focus().is_focused(window)));
}

#[gpui::test]
fn slider_control_touch_tap_moves_and_commits_the_nearest_thumb(cx: &mut TestAppContext) {
    let log = Rc::new(GestureLog::default());
    let (_, cx) = log.mount(cx);
    crate::testing::settle(cx);
    let track = cx.debug_bounds("slider-track").unwrap();
    let position = point(track.left() + track.size.width * 0.25, track.center().y);
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    }
    assert_eq!(log.controller.get_value().unwrap().as_ref(), [25., 100.]);
    assert_eq!(log.commits.borrow().as_slice(), [[25., 100.].into()]);
}

#[gpui::test]
fn release_identifies_the_final_event_after_a_coalesced_move(cx: &mut TestAppContext) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let changes = log.clone();
    let commits = log.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        View(SliderOptions {
            default_value: Some([0., 100.].into()),
            on_value_change: Some(Rc::new(move |_, d| {
                changes.borrow_mut().push(d.event.clone())
            })),
            on_value_commit: Some(Rc::new(move |_, d| {
                commits.borrow_mut().push(d.event.clone())
            })),
            ..Default::default()
        })
    });
    let at = |x| point(px(x), px(16.));
    cx.simulate_mouse_down(at(20.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(60.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(70.), MouseButton::Left, Modifiers::default());
    assert!(
        matches!(&log.borrow()[..], [Some(InputEvent::MouseDown(_)), Some(InputEvent::MouseMove(m)), Some(InputEvent::MouseUp(u))] if m.position == at(60.) && u.position == at(70.)),
        "{log:?}"
    );
}

#[gpui::test]
fn overlapping_thumbs_keep_the_last_adjusted_thumb_on_top(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let c = controller.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        View(SliderOptions {
            controller: Some(c),
            default_value: Some([48., 52.].into()),
            ..Default::default()
        })
    });
    cx.update(|w, app| controller.focus(Some(0), w, app));
    cx.simulate_keystrokes("right");
    crate::testing::settle(cx);
    let track = cx.debug_bounds("slider-track").unwrap();
    cx.simulate_mouse_down(track.center(), MouseButton::Left, Modifiers::default());
    let p = controller.0.instance().unwrap();
    cx.update(|w, _| {
        assert!(
            p.context
                .parts()
                .get("thumb", "0")
                .unwrap()
                .focus()
                .is_focused(w)
        )
    });
    cx.simulate_mouse_move(
        track.center() - point(px(20.), px(0.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        track.center() - point(px(20.), px(0.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert_eq!(controller.get_value(), Some([39., 52.].into()));
}

#[gpui::test]
fn agent_uses_live_grid_and_commits_only_applied_values(cx: &mut TestAppContext) {
    use crate::agent::Control as _;
    use serde_json::json;
    let commits = Rc::new(RefCell::new(Vec::new()));
    let log = commits.clone();
    let controlled = Rc::new(std::cell::Cell::new(false));
    let owner = controlled.clone();
    let controller = create_slider_controller();
    let mounted = controller.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        SliderBinding::new(
            "Price",
            SliderOptions {
                default_value: Some(10.0.into()),
                controller: Some(mounted),
                on_value_commit: Some(Rc::new(move |value, details| {
                    log.borrow_mut()
                        .push((value.clone(), details.source, details.thumb))
                })),
                ..Default::default()
            },
            move |s| {
                let s = if owner.get() { s.value(20.) } else { s };
                s.max(40.).step(5.).child(
                    SliderControl::new()
                        .h_8()
                        .child(SliderThumb::new().size_4()),
                )
            },
            cx,
        )
    });
    crate::testing::settle(cx);
    view.update(cx, |slider, cx| {
        assert_eq!(slider.inspect().actions, ["setValue"]);
        assert!(slider.apply("setValue", &[json!(75)], cx).is_err());
        crate::kernel::with_source(ChangeSource::Agent, || {
            slider.apply("setValue", &[json!(12.5)], cx)
        })
        .unwrap();
        assert_eq!(slider.get_value().as_ref(), [15.]);
        slider.set_value(25., cx);
    });
    assert_eq!(
        *commits.borrow(),
        [(15.0.into(), ChangeSource::Agent, None)]
    );
    assert_eq!(controller.get_value(), Some(25.0.into()));
    cx.update(|_, app| assert!(controller.set_value(31., Default::default(), app)));
    assert_eq!(
        view.read_with(cx, |view, _| view.inspect().value),
        json!(30.)
    );
    controlled.set(true);
    view.update(cx, |_, cx| cx.notify());
    crate::testing::settle(cx);
    view.update(cx, |slider, cx| {
        assert_eq!(slider.inspect().value, json!(20.));
        crate::kernel::with_source(ChangeSource::Agent, || {
            slider.apply("setValue", &[json!(30)], cx)
        })
        .unwrap();
        assert_eq!(slider.get_value().as_ref(), [20.]);
        assert_eq!(slider.inspect().value, json!(20.));
    });
    assert_eq!(commits.borrow().len(), 1);
}

#[gpui::test]
fn centered_indicator_and_thumb_ranges_follow_controller_and_accessible_writes(
    cx: &mut TestAppContext,
) {
    use gpui::accesskit::{Action, ActionData};
    let c = create_slider_controller();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| {
        let log = commits.clone();
        let proposals = changes.clone();
        View(SliderOptions {
            default_value: Some([20., 80.].into()),
            controller: Some(c.clone()),
            on_value_change: Some(Rc::new(move |v, d| {
                proposals.borrow_mut().push((v.clone(), d.reason, d.thumb));
                if v.as_ref()[1] == 92. {
                    d.cancel();
                }
            })),
            on_value_commit: Some(Rc::new(move |v, d| {
                log.borrow_mut()
                    .push((v.clone(), d.reason, d.source, d.thumb))
            })),
            ..Default::default()
        })
    });
    crate::testing::settle(cx);
    let track = cx.debug_bounds("slider-track").unwrap();
    let indicator = cx.debug_bounds("slider-indicator").unwrap();
    let instance = c.0.instance().unwrap();
    let low = instance.context.parts().get("thumb", "0").unwrap();
    assert_eq!(
        low.bounds().unwrap().center().x,
        track.left() + track.size.width * 0.2
    );
    assert_eq!(indicator.left(), low.bounds().unwrap().center().x);
    assert_eq!(indicator.size.width, px(120.));
    let context = PartContext {
        props: Rc::new(SliderThumbProps { index: 1 }),
        handle: instance.context.parts().get("thumb", "1").unwrap(),
        instance,
        around: Default::default(),
    };
    let slot = SliderThumbPart::slot();
    assert_eq!(
        slot.part(&context).unwrap().attrs().numeric_range,
        Some((20., 100., Some(80.)))
    );
    cx.update(|w, app| {
        assert!(c.set_value([90.4, 120.], Default::default(), app));
        assert_eq!(
            changes.take(),
            [([90., 100.].into(), Reason::Imperative, None)]
        );
        assert!(commits.borrow().is_empty());
        let mut adjust = |action, data: Option<ActionData>| {
            slot.adjust.unwrap()(&context, action, data.as_ref(), w, app)
        };
        adjust(Action::SetValue, Some(ActionData::NumericValue(70.)));
        adjust(Action::Increment, None);
        adjust(Action::Increment, None);
        adjust(Action::SetValue, Some(ActionData::NumericValue(f64::NAN)));
        adjust(Action::Decrement, None);
        adjust(Action::SetValue, Some(ActionData::Value(" 95 ".into())));
    });
    assert_eq!(c.get_value(), Some([90., 95.].into()));
    assert_eq!(
        *commits.borrow(),
        [90., 91., 90., 95.].map(|n| (
            [90., n].into(),
            Reason::AccessibilityAdjust,
            ChangeSource::Virtual,
            Some(1)
        ))
    );
    assert_eq!(changes.borrow().len(), 5);
}

#[test]
fn slider_uses_the_shared_fifteen_digit_step_count_at_half_steps() {
    let o = SliderOptions::default();
    assert_eq!(
        SliderValues::Single(0.4999999999999996).snapped(&o),
        1.0.into()
    );
    assert_eq!(
        SliderValues::Single(0.499999999999999).snapped(&o),
        0.0.into()
    );
}
