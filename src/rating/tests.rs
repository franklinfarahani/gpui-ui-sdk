use super::*;
use crate::kernel::define_primitive;
use gpui::{Context, MouseMoveEvent, Render, TestAppContext, prelude::*, px};

struct View(RatingOptions);

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Rating::with_options(self.0.clone())
            .flex()
            .h(px(24.))
            .children((1..=self.0.max).map(|index| {
                RatingItem::new(index).flex().children(
                    rating_item_values(index, self.0.step)
                        .into_iter()
                        .map(|score| {
                            RatingRadio::new(score)
                                .id(format!("score-{score}"))
                                .w(px(22.))
                                .h(px(24.))
                                .child("★")
                        }),
                )
            }))
    }
}

#[test]
fn rating_subdivision_limit_keeps_every_four_decimal_score_distinct() {
    for step in [0.0001, 0.00001, f64::MIN_POSITIVE] {
        let scores = rating_item_values(2, step);
        assert_eq!(scores.len(), 10_000);
        assert_eq!(scores.first(), Some(&1.0001));
        assert_eq!(scores.last(), Some(&2.));
        assert!(scores.windows(2).all(|pair| pair[0] < pair[1]));
    }
    assert_eq!(rating_item_values(1, 0.), [1.]);
}

#[gpui::test]
fn rating_accepts_thirds_and_rejects_scores_between_its_radios(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mut options = RatingOptions {
            step: 1. / 3.,
            default_value: Some(Some(3.)),
            ..Default::default()
        };
        let make = define_primitive::<RatingApi>();
        let rating = make.create("r", options.clone());
        assert!(rating.set_value(Some(4.), Default::default(), cx));
        assert!(rating.set_value(Some(1. / 3.), Default::default(), cx));
        assert_eq!(rating.get_value(), Some(0.3333));
        assert!(rating.set_value(Some(2. / 3.), Default::default(), cx));
        assert_eq!(rating.get_value(), Some(0.6667));
        for (step, score) in [(1., 4.5), (0.5, 4.3), (1., -1.), (1., 6.), (1., f64::NAN)] {
            options.step = step;
            let rating = make.create("r", options.clone());
            assert!(!rating.set_value(Some(score), Default::default(), cx));
            assert_eq!(rating.get_value(), Some(3.));
        }
    });
}

#[gpui::test]
fn rating_accepts_available_parts_and_previews_fill(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let rating = define_primitive::<RatingApi>().create(
            "r",
            RatingOptions {
                step: 0.5,
                ..Default::default()
            },
        );
        assert_eq!(rating_item_values(3, 1.), [3.]);
        assert_eq!(rating_item_values(3, 0.5), [2.5, 3.]);
        for (value, offset) in [(2.5, 0.), (3., 0.5)] {
            let radio = rating.state_for(&RatingRadioProps {
                value,
                disabled: false,
            });
            assert_eq!(radio.offset, offset);
            assert_eq!(radio.width, 0.5);
        }
        assert_eq!(rating.get_value(), None);
        assert!(rating.set_value(Some(2.5), Default::default(), cx));
        assert!(!rating.set_value(Some(2.25), Default::default(), cx));
        assert_eq!(rating.item_state(3).fill, 0.5);
        rating.highlighted.set(Some(4.));
        assert_eq!(rating.item_state(4).fill, 1.);
        assert_eq!(rating.get_value(), Some(2.5));
        assert!(rating.set_value(Some(0.), Default::default(), cx));
        assert!(rating.set_value(None, Default::default(), cx));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn pressing_the_selected_rating_only_clears_a_deselectable_score(cx: &mut TestAppContext) {
    for deselectable in [true, false] {
        let controller = create_rating_controller();
        let (_, visual) = cx.add_window_view(|_, _| {
            View(RatingOptions {
                controller: Some(controller.clone()),
                default_value: Some(Some(3.)),
                deselectable,
                ..Default::default()
            })
        });
        let position = controller
            .0
            .instance()
            .unwrap()
            .context
            .parts()
            .get("radio", "3")
            .unwrap()
            .bounds()
            .unwrap()
            .center();
        visual.simulate_click(position, gpui::Modifiers::default());
        assert_eq!(controller.get_value(), (!deselectable).then_some(3.));
    }
}

#[gpui::test]
fn half_star_radios_and_read_only_ratings_have_score_names(cx: &mut TestAppContext) {
    let (_, visual) = cx.add_window_view(|_, _| {
        View(RatingOptions {
            step: 0.5,
            default_value: Some(Some(2.5)),
            ..Default::default()
        })
    });
    visual.simulate_accessibility_activation();
    let tree = visual
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    assert!(
        tree.contains("1 star") && tree.contains("2.5 stars"),
        "{tree}"
    );
    assert_eq!(tree.matches("RadioButton").count(), 10);
    let (_, visual) = cx.add_window_view(|_, _| {
        View(RatingOptions {
            default_value: Some(Some(4.2)),
            read_only: true,
            ..Default::default()
        })
    });
    visual.simulate_accessibility_activation();
    let tree = visual
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    assert!(
        tree.contains("Image") && tree.contains("4.2 stars"),
        "{tree}"
    );
    assert!(!tree.contains("RadioButton"), "{tree}");
}

#[gpui::test]
#[cfg(debug_assertions)]
fn rating_hovers_without_selecting_and_can_disable_preview(cx: &mut TestAppContext) {
    for preview_on_hover in [true, false] {
        let controller = create_rating_controller();
        let (_, visual) = cx.add_window_view(|_, _| {
            View(RatingOptions {
                controller: Some(controller.clone()),
                default_value: Some(Some(1.)),
                preview_on_hover,
                ..Default::default()
            })
        });
        let position = controller
            .0
            .instance()
            .unwrap()
            .context
            .parts()
            .get("radio", "2")
            .unwrap()
            .bounds()
            .unwrap()
            .center();
        visual.simulate_event(MouseMoveEvent {
            position,
            pressed_button: None,
            modifiers: gpui::Modifiers::default(),
        });
        assert_eq!(controller.get_value(), Some(1.));
        assert_eq!(
            controller.0.instance().unwrap().item_state(2).fill,
            if preview_on_hover { 1. } else { 0. }
        );
        visual.simulate_event(MouseMoveEvent {
            position: gpui::point(px(200.), px(100.)),
            pressed_button: None,
            modifiers: gpui::Modifiers::default(),
        });
        assert_eq!(controller.0.instance().unwrap().highlighted.get(), None);
    }
}

#[gpui::test]
fn rating_arrow_navigation_stops_at_the_end_unless_looping(cx: &mut TestAppContext) {
    for (loop_option, rtl) in [None, Some(false), Some(true)]
        .into_iter()
        .flat_map(|option| [false, true].map(|rtl| (option, rtl)))
    {
        let enabled = loop_option.unwrap_or(false);
        let controller = create_rating_controller();
        let (_, visual) = cx.add_window_view(|_, _| {
            View(RatingOptions {
                controller: Some(controller.clone()),
                rtl,
                max: 3,
                default_value: Some(Some(3.)),
                r#loop: loop_option,
                ..Default::default()
            })
        });
        visual.update(|window, cx| controller.focus(window, cx));
        visual.simulate_keystrokes(if rtl { "left" } else { "right" });
        assert_eq!(controller.get_value(), Some(if enabled { 1. } else { 3. }));
        visual.simulate_keystrokes(if rtl { "right" } else { "left" });
        assert_eq!(controller.get_value(), Some(if enabled { 3. } else { 2. }));
    }
}

#[gpui::test]
fn rating_form_reset_restores_the_initial_score(cx: &mut TestAppContext) {
    use crate::form::{Form, FormController};
    struct FormView {
        rating: RatingController,
        form: FormController,
        submitted: Rc<RefCell<Option<SharedString>>>,
    }
    impl Render for FormView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(
                        data.get("score")
                            .and_then(crate::forms::FormValue::as_text)
                            .cloned(),
                    );
                })
                .child(
                    Rating::new()
                        .controller(&self.rating)
                        .default_value(2.5)
                        .step(0.5)
                        .name("score")
                        .child(RatingRadio::new(2.5).child("2.5"))
                        .child(RatingRadio::new(4.5).child("4.5")),
                )
        }
    }
    let controller = create_rating_controller();
    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(None));
    let (_, visual) = cx.add_window_view(|_, _| FormView {
        rating: controller.clone(),
        form: form.clone(),
        submitted: submitted.clone(),
    });
    visual.update(|window, cx| {
        let rating = controller.0.instance().unwrap();
        assert!(rating.form().is_some());
        assert!(!rating.set_value(Some(4.3), Default::default(), cx));
        assert!(rating.set_value(Some(4.5), Default::default(), cx));
        form.submit(window, cx);
        assert_eq!(submitted.borrow().as_deref(), Some("4.5"));
        form.reset(window, cx);
        assert_eq!(rating.get_value(), Some(2.5));
    });
}

#[gpui::test]
fn fractional_rating_radios_move_selection_with_keyboard(cx: &mut TestAppContext) {
    let controller = create_rating_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(RatingOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some(2.5)),
            step: 0.5,
            ..Default::default()
        })
    });
    assert_eq!(controller.0.instance().unwrap().item_state(3).fill, 0.5);
    visual.update(|window, cx| controller.focus(window, cx));
    visual.simulate_keystrokes("right");
    assert_eq!(controller.get_value(), Some(3.));
}

#[gpui::test]
fn field_disabled_rating_blocks_focus_and_change(cx: &mut TestAppContext) {
    let controller = create_rating_controller();
    let (_, visual) = cx.add_window_view(|_, _| {
        View(RatingOptions {
            controller: Some(controller.clone()),
            default_value: Some(Some(3.)),
            field_disabled: true,
            ..Default::default()
        })
    });
    visual.update(|window, cx| {
        let rating = controller.0.instance().unwrap();
        controller.focus(window, cx);
        assert!(!rating.is_focused(window, cx));
        assert!(rating.disabled());
        assert!(!controller.set_value(Some(4.), Default::default(), cx));
    });
}

#[gpui::test]
fn rating_remembers_the_last_delivered_reset_default(cx: &mut TestAppContext) {
    struct EmptyView;
    impl Render for EmptyView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            gpui::div()
        }
    }
    let (_, visual) = cx.add_window_view(|_, _| EmptyView);
    visual.update(|window, cx| {
        let requests = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sent = requests.clone();
        let controlled = crate::kernel::define_primitive::<RatingApi>().create(
            "controlled-reset",
            RatingOptions {
                value: Some(Some(2.)),
                default_value: Some(None),
                on_value_change: Some(Rc::new(move |value, _| sent.borrow_mut().push(*value))),
                ..Default::default()
            },
        );
        Control::reset(controlled.as_ref(), window, cx);
        assert_eq!(*requests.borrow(), [None]);
        let instance = crate::kernel::define_primitive::<RatingApi>().create(
            "reset-check",
            RatingOptions {
                default_value: Some(Some(2.)),
                ..Default::default()
            },
        );
        instance.set_options(RatingOptions {
            default_value: Some(Some(4.)),
            ..Default::default()
        });
        instance.set_options(RatingOptions::default());
        Control::reset(instance.as_ref(), window, cx);
        assert_eq!(instance.get_value(), Some(4.));
        instance.set_options(RatingOptions {
            default_value: Some(None),
            ..Default::default()
        });
        instance.set_options(RatingOptions::default());
        Control::reset(instance.as_ref(), window, cx);
        assert_eq!(instance.get_value(), None);
    });
}
