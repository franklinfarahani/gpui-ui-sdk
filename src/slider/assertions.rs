use super::*;
use crate::kernel::define_primitive;
use gpui::accesskit::{Action, ActionData};
use gpui::{
    Context, KeyDownEvent, Keystroke, ParentElement, PlatformInput, Render, Styled, TestAppContext,
};
use std::cell::Cell;

struct SingleSlider(SliderOptions);

impl Render for SingleSlider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Slider::with_options(self.0.clone())
            .w(gpui::px(200.))
            .child(
                SliderControl::new().w_full().h_8().child(
                    SliderTrack::new()
                        .relative()
                        .size_full()
                        .child(SliderThumb::new().aria_label("Volume").size(gpui::px(16.))),
                ),
            )
            .child(SliderValue::new())
    }
}

#[gpui::test]
fn read_only_slider_consumes_arrows_and_refuses_accessible_adjustments(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let changes = Rc::new(Cell::new(0));
    let commits = Rc::new(Cell::new(0));
    let (_, cx) = cx.add_window_view(|_, _| {
        let changes = changes.clone();
        let commits = commits.clone();
        SingleSlider(SliderOptions {
            controller: Some(controller.clone()),
            default_value: Some(50.0.into()),
            read_only: true,
            required: true,
            on_value_change: Some(Rc::new(move |_, _| changes.set(changes.get() + 1))),
            on_value_commit: Some(Rc::new(move |_, _| commits.set(commits.get() + 1))),
            ..Default::default()
        })
    });
    crate::testing::settle(cx);
    cx.update(|window, app| {
        let instance = controller.0.instance().unwrap();
        let root = SliderRootPart::slot()
            .part(&PartContext {
                instance: instance.clone(),
                props: Rc::new(()),
                handle: instance.context.parts().first("root").unwrap(),
                around: Default::default(),
            })
            .unwrap();
        assert!(root.state().read_only && root.state().required);

        let thumb_context = PartContext {
            props: Rc::new(SliderThumbProps::default()),
            handle: instance.context.parts().get("thumb", "0").unwrap(),
            instance,
            around: Default::default(),
        };
        let slot = SliderThumbPart::slot();
        let thumb = slot.part(&thumb_context).unwrap();
        assert!(thumb.state().read_only && thumb.state().required);
        assert_eq!(
            thumb.attrs().description.as_deref(),
            Some("Read only. Required")
        );
        assert_eq!(thumb.attrs().numeric_range, Some((0., 100., Some(50.))));

        controller.focus(Some(0), window, app);
        assert!(thumb_context.handle.focus().is_focused(window));
        let key = PlatformInput::KeyDown(KeyDownEvent {
            keystroke: Keystroke::parse("right").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        assert!(window.dispatch_event(key, app).default_prevented);
        assert_eq!(controller.get_value(), Some(50.0.into()));

        let adjust = slot.adjust.unwrap();
        adjust(
            &thumb_context,
            Action::SetValue,
            Some(&ActionData::NumericValue(70.)),
            window,
            app,
        );
        assert_eq!(controller.get_value(), Some(50.0.into()));
        assert_eq!((changes.get(), commits.get()), (0, 0));
    });
}

#[gpui::test]
fn slider_snapping_to_the_same_position_emits_no_change(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let changes = Rc::new(Cell::new(0));
        let recorded = changes.clone();
        let instance = define_primitive::<SliderApi>().create(
            "range",
            SliderOptions {
                default_value: Some([20., 80.].into()),
                on_value_change: Some(Rc::new(move |_, _| recorded.set(recorded.get() + 1))),
                ..Default::default()
            },
        );
        assert!(!instance.adjust(0, 20.2, Reason::AccessibilityAdjust, None, cx));
        assert_eq!(instance.get_value(), [20., 80.].into());
        assert_eq!(changes.get(), 0);
    });
}

#[test]
fn slider_percent_rounds_to_four_decimal_places() {
    let options = SliderOptions {
        max: 1.,
        step: 0.01,
        ..Default::default()
    };
    assert_eq!(options.percent(1. / 3.), 33.3333);
}

struct LabeledSlider {
    controller: SliderController,
    value: SliderValues,
}

impl Render for LabeledSlider {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use crate::field::{Field, FieldLabel};
        Field::new().w(gpui::px(200.)).child(
            Slider::with_options(SliderOptions {
                controller: Some(self.controller.clone()),
                value: Some(self.value.clone()),
                ..Default::default()
            })
            .child(FieldLabel::new().h_8().child("Quiet hours"))
            .child(SliderControl::new().h_8().child(
                SliderTrack::new().relative().size_full().children(
                    self.value.as_ref().iter().enumerate().map(|(index, _)| {
                        SliderThumb::new()
                            .index(index)
                            .aria_label(if index == 0 { "From" } else { "Until" })
                            .size(gpui::px(16.))
                    }),
                ),
            )),
        )
    }
}

#[gpui::test]
fn field_label_inside_slider_focuses_the_first_thumb_across_value_shapes(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let (view, cx) = cx.add_window_view(|_, _| LabeledSlider {
        controller: controller.clone(),
        value: [20., 80.].into(),
    });
    cx.simulate_accessibility_activation();
    for (value, names) in [
        (SliderValues::Range(vec![20., 80.]), &["From", "Until"][..]),
        (SliderValues::Single(30.), &["Quiet hours"][..]),
        (SliderValues::Range(vec![20., 80.]), &["From", "Until"][..]),
    ] {
        view.update(cx, |view, cx| {
            view.value = value.clone();
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some(value));
        cx.update(|window, app| window.blur(app));
        let position = cx.debug_bounds("field-label").unwrap().center();
        cx.simulate_mouse_down(position, gpui::MouseButton::Left, Default::default());
        cx.simulate_mouse_up(position, gpui::MouseButton::Left, Default::default());
        cx.update(|window, app| {
            let instance = controller.0.instance().unwrap();
            let first = instance.context.parts().get("thumb", "0").unwrap();
            assert!(first.focus().is_focused(window));
            window.draw(app).clear(app);
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap().values();
            let groups = nodes.clone().filter(|node| {
                node["aria"]["role"] == "Group" && node["aria"]["label"] == "Quiet hours"
            });
            assert_eq!(groups.count(), usize::from(names.len() > 1), "{tree}");
            let labels: Vec<_> = nodes
                .map(|node| &node["aria"])
                .filter(|aria| aria["role"] == "Slider")
                .map(|aria| aria["label"].as_str().unwrap())
                .collect();
            assert_eq!(labels.len(), names.len(), "{tree}");
            for name in names {
                assert!(labels.contains(name), "{tree}");
            }
        });
    }
}

#[gpui::test]
fn value_and_thumb_share_localized_step_precision(cx: &mut TestAppContext) {
    use crate::number::{NumberFormat, NumberFormatOptions, NumberStyle};
    use std::sync::LazyLock;

    static EUR: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
        style: NumberStyle::Currency("EUR".into()),
        ..Default::default()
    });
    static PERCENT: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
        style: NumberStyle::Percent,
        ..Default::default()
    });
    static INTEGERS: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
        maximum_fraction_digits: Some(0),
        ..Default::default()
    });
    let controller = create_slider_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        SingleSlider(SliderOptions {
            controller: Some(controller.clone()),
            ..Default::default()
        })
    });
    for (value, max, step, locale, format, text) in [
        (
            1500.,
            5000.,
            1.,
            "de-DE",
            Some(NumberFormat::Options(&EUR)),
            "1.500,00\u{a0}€",
        ),
        (0.0004, 0.01, 0.0001, "en-US", None, "0.0004"),
        (
            0.005,
            1.,
            0.001,
            "en-US",
            Some(NumberFormat::Options(&PERCENT)),
            "0.5%",
        ),
        (
            4.,
            100.,
            0.5,
            "en-US",
            Some(NumberFormat::Options(&INTEGERS)),
            "4",
        ),
    ] {
        view.update(cx, |view, cx| {
            view.0.value = Some(value.into());
            view.0.max = max;
            view.0.step = step;
            view.0.locale = Some(locale.into());
            view.0.format = format;
            cx.notify();
        });
        crate::testing::settle(cx);
        let instance = controller.0.instance().unwrap();
        let thumb = SliderThumbPart::slot()
            .part(&PartContext {
                props: Rc::new(SliderThumbProps::default()),
                handle: instance.context.parts().get("thumb", "0").unwrap(),
                instance: instance.clone(),
                around: Default::default(),
            })
            .unwrap();
        let value_part = SliderValuePart::slot()
            .part(&PartContext {
                props: Rc::new(()),
                handle: instance.context.parts().first("value").unwrap(),
                instance,
                around: Default::default(),
            })
            .unwrap();
        assert_eq!(thumb.attrs().value.as_deref(), Some(text));
        assert_eq!(value_part.state().text.as_ref(), text);
    }
}

#[gpui::test]
fn slider_keys_choose_native_steps_and_keep_vertical_right_increasing(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        SingleSlider(SliderOptions {
            controller: Some(controller.clone()),
            min: 20.,
            max: 100.,
            large_step: Some(10.),
            ..Default::default()
        })
    });
    use NumberOrientation::{Horizontal, Vertical};
    for (rtl, orientation, start, key, expected) in [
        (false, Horizontal, 50., "right", 51.),
        (false, Horizontal, 50., "up", 51.),
        (true, Horizontal, 50., "right", 49.),
        (true, Horizontal, 50., "up", 51.),
        (true, Vertical, 50., "right", 51.),
        (false, Horizontal, 50., "shift-left", 40.),
        (false, Horizontal, 95., "pageup", 100.),
        (false, Horizontal, 50., "home", 20.),
        (false, Horizontal, 50., "tab", 50.),
    ] {
        view.update(cx, |view, cx| {
            view.0.rtl = rtl;
            view.0.orientation = orientation;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, app| {
            controller.set_value(start, Default::default(), app);
            controller.focus(Some(0), window, app);
        });
        cx.simulate_keystrokes(key);
        assert_eq!(controller.get_value(), Some(expected.into()), "{key}");
    }
}

#[gpui::test]
fn controlled_escape_rolls_back_and_swallows_the_release(cx: &mut TestAppContext) {
    use gpui::{InteractiveElement, MouseButton, StatefulInteractiveElement, div, point, px};
    struct Owner(SliderOptions, Rc<Cell<usize>>);
    impl Render for Owner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.1.clone();
            div()
                .id("surrounding")
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                .child(
                    Slider::with_options(self.0.clone()).w(px(200.)).child(
                        SliderControl::new().w_full().h_8().child(
                            SliderTrack::new()
                                .relative()
                                .size_full()
                                .child(SliderThumb::new().aria_label("Volume").size_4()),
                        ),
                    ),
                )
        }
    }
    let controller = create_slider_controller();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let clicks = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view(|_, _| {
        let changes = changes.clone();
        Owner(
            SliderOptions {
                value: Some(50.0.into()),
                controller: Some(controller.clone()),
                on_value_change: Some(Rc::new(move |v, d| {
                    changes.borrow_mut().push((v.clone(), d.reason, d.thumb))
                })),
                on_value_commit: Some(Rc::new(|_, _| panic!("Escape committed a drag"))),
                ..Default::default()
            },
            clicks.clone(),
        )
    });
    crate::testing::settle(cx);
    let at = |x| point(px(x), px(16.));
    cx.simulate_mouse_down(at(100.), MouseButton::Left, Default::default());
    cx.simulate_mouse_move(at(140.), MouseButton::Left, Default::default());
    cx.update(|w, app| w.simulate_next_frame(app));
    for expected in [70., 50.] {
        let proposal = changes.borrow_mut().pop().unwrap();
        assert_eq!(proposal, (expected.into(), Reason::Drag, Some(0)));
        view.update(cx, |view, cx| {
            view.0.value = Some(proposal.0);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some(expected.into()));
        if expected == 70. {
            cx.simulate_keystrokes("escape");
        }
    }
    cx.simulate_mouse_up(at(140.), MouseButton::Left, Default::default());
    assert_eq!(clicks.get(), 0);
    assert!(changes.borrow().is_empty());
}

#[gpui::test]
fn slider_controlled_reset_requires_a_default_and_waits_for_the_owner(cx: &mut TestAppContext) {
    let controller = create_slider_controller();
    let requests = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|_, _| {
        let requests = requests.clone();
        SingleSlider(SliderOptions {
            controller: Some(controller.clone()),
            value: Some(30.0.into()),
            on_value_change: Some(Rc::new(move |v, d| {
                requests.borrow_mut().push((v.clone(), d.reason, d.thumb))
            })),
            ..Default::default()
        })
    });
    for default in [None, Some(60.), Some(70.)] {
        view.update(cx, |view, cx| {
            view.0.default_value = default.map(Into::into);
            cx.notify();
        });
        crate::testing::settle(cx);
        let p = controller.0.instance().unwrap();
        cx.update(|w, app| p.reset(w, app));
        assert_eq!(
            requests.take(),
            default
                .map(|value| (value.into(), Reason::Reset, None))
                .into_iter()
                .collect::<Vec<_>>()
        );
        assert_eq!(controller.get_value(), Some(30.0.into()));
    }
}

#[gpui::test]
fn slider_live_bounds_match_a_fresh_mount_and_submitted_text(cx: &mut TestAppContext) {
    let c = create_slider_controller();
    let (view, cx) = cx.add_window_view(|_, _| {
        SingleSlider(SliderOptions {
            default_value: Some(80.0.into()),
            controller: Some(c.clone()),
            name: Some("volume".into()),
            locale: Some("en-US".into()),
            ..Default::default()
        })
    });
    crate::testing::settle(cx);
    assert_eq!(c.get_value(), Some(80.0.into()));
    view.update(cx, |v, cx| {
        v.0.max = 50.;
        cx.notify();
    });
    crate::testing::settle(cx);
    let p = c.0.instance().unwrap();
    let mut options = (*p.options()).clone();
    options.controller = None;
    let fresh = define_primitive::<SliderApi>().create("fresh", options);
    assert_eq!(p.get(), fresh.get());
    let mut data = FormData::default();
    p.entries(&mut data);
    assert_eq!(
        data.get("volume").unwrap().as_text().unwrap().as_ref(),
        "50"
    );
    let part = SliderThumbPart::slot()
        .part(&PartContext {
            props: Rc::new(SliderThumbProps::default()),
            handle: p.context.parts().get("thumb", "0").unwrap(),
            instance: p,
            around: Default::default(),
        })
        .unwrap();
    assert_eq!(part.attrs().value.as_deref(), Some("50"));
    assert_eq!(part.attrs().numeric_range, Some((0., 50., Some(50.))));
}
