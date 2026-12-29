//! Regression tests for bugs found in mounted components.

use gpui::{
    AppContext, Bounds, KeyUpEvent, Keystroke, TestAppContext, VisualContext, point, px, size,
};
use gpui_ui_sdk::{
    agent::{Observation, RequestedChange},
    direct_manipulation::Point,
    direct_manipulation::{Pointer, ResizeBox, ResizeHandle, ResizeOptions, create_resize},
    direct_manipulation::{Span, SpanTrack, SpansOptions, create_spans},
    forms::FormValue,
    image::{CropImageOptions, ImageCrop, ImageSource, crop_image},
    input::editor::{Textarea, TextareaOptions},
    motion::{Presence, PresenceMotion, PresencePhase, animate_in},
    slider::{SliderBinding, SliderControl, SliderOptions, SliderThumb},
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[gpui::test]
fn autocomplete_can_cancel_just_the_surrounding_form(cx: &mut TestAppContext) {
    use gpui::{Context, Entity, ParentElement, Render, Window};
    use gpui_ui_sdk::{
        autocomplete::{Autocomplete, AutocompleteOptions},
        form::Form,
        kernel::InputEvent,
        lists::ListItem,
    };
    use std::cell::RefCell;

    type Log = Rc<RefCell<Vec<String>>>;
    struct Search(Entity<Autocomplete>, Log);
    impl Render for Search {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            let log = self.1.clone();
            Form::new()
                .on_submit(move |data, _, _| {
                    let text = data.get("city").unwrap();
                    log.borrow_mut().push(format!("form {text}"));
                })
                .child(self.0.clone())
        }
    }

    let log = Log::default();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let output = log.clone();
        let field = cx.new(|cx| {
            Autocomplete::new(
                AutocompleteOptions {
                    name: Some("city".into()),
                    items: Rc::from([ListItem::new("yvr", "Vancouver").into()]),
                    auto_highlight: true,
                    submit_on_select: true,
                    on_submit: Some(Rc::new(move |text, details| {
                        assert!(matches!(details.event, Some(InputEvent::Key(ref e)) if e.keystroke.key == "enter"));
                        let mut events = output.borrow_mut();
                        events.push(format!("search {text}"));
                        if events.len() <= 2 {
                            details.prevent_default();
                        }
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        Search(field, log.clone())
    });
    view.update_in(cx, |view, window, cx| {
        view.0.update(cx, |field, cx| field.focus(window, cx))
    });
    cx.simulate_keystrokes("v a enter");
    cx.simulate_keystrokes("ctrl-a z z enter");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        *log.borrow(),
        ["search Vancouver", "search zz", "search zz", "form zz"]
    );
}

#[test]
fn crop_rejects_oversized_resize_buffers() {
    let source = image::DynamicImage::new_rgba8(1, 1);
    let options = CropImageOptions {
        width: Some(f64::from(u32::MAX)),
        height: Some(f64::from(u32::MAX)),
        ..Default::default()
    };
    assert!(
        crop_image(
            ImageSource::Decoded(&source),
            ImageCrop {
                width: 1.,
                height: 1.,
                ..Default::default()
            },
            options
        )
        .is_err()
    );
}

#[test]
fn west_resize_preserves_anchor_in_preview_then_rounds_the_whole_box() {
    let bounds = ResizeBox {
        x: 3.,
        y: 0.,
        width: 50.,
        height: 23.,
    };
    let mut resize = create_resize(ResizeOptions {
        boxes: [("item".into(), bounds)].into(),
        step: Some(Rc::new(|| 10.)),
        min: Some(Rc::new(|_| Some(Point { x: 12., y: 10. }))),
        ..Default::default()
    });
    assert!(resize.pointerdown(
        "item",
        ResizeHandle::W,
        Pointer::mouse(Point::default(), Default::default())
    ));
    assert!(resize.drag(Pointer::mouse(Point { x: 49., y: 0. }, Default::default())));
    let preview = resize.r#box("item").unwrap();
    assert_eq!(
        (preview.width, preview.x + preview.width, preview.height),
        (12., 53., 23.)
    );
    resize
        .finish_drag(Pointer::mouse(Point { x: 49., y: 0. }, Default::default()))
        .unwrap();
    let committed = resize.boxes()["item"];
    assert_eq!(
        (
            committed.width,
            committed.x + committed.width,
            committed.height
        ),
        (10., 50., 20.)
    );
}

#[test]
fn span_drag_keeps_the_latest_owner_data() {
    let mut span = Span {
        id: "a".into(),
        track: "week".into(),
        start: 5.,
        end: 18.,
        data: "old",
    };
    let tracks = [SpanTrack {
        id: "week".into(),
        bounds: Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.))),
    }];
    let mut spans = create_spans(vec![span.clone()], SpansOptions::default());
    assert!(spans.span_pointerdown(&tracks, "a", None, point(px(20.), px(10.))));
    span.data = "before threshold";
    spans.set_value(vec![span.clone()]);
    assert!(spans.pointer_move(&tracks, point(px(20.), px(20.)), None));
    assert_eq!(spans.spans()[0].data, "before threshold");
    span.data = "updated";
    spans.set_value(vec![span]);
    assert_eq!(spans.spans()[0].data, "updated");
    spans.pointer_move(&tracks, point(px(20.), px(25.)), None);
    assert!(spans.pointer_up(None));
    assert_eq!(spans.spans()[0].data, "updated");
}

#[gpui::test]
fn placeholder_never_becomes_a_document_offset(cx: &mut TestAppContext) {
    let (area, cx) = cx.add_window_view(|_, cx| {
        Textarea::new(
            TextareaOptions {
                placeholder: "Write a note…".into(),
                ..Default::default()
            },
            cx,
        )
    });
    cx.focus(&area);
    cx.simulate_keystrokes("end");
    cx.simulate_input("A");
    area.read_with(cx, |a, _| assert_eq!(a.value(), "A"));
}

#[gpui::test]
fn password_keyboard_reveal_submit_and_reset(cx: &mut TestAppContext) {
    use gpui::{ParentElement, Styled};
    use gpui_ui_sdk::{
        form::{Form, FormController},
        password_input::*,
    };
    use std::cell::RefCell;

    struct Page {
        input: PasswordInputController,
        form: FormController,
        submitted: Rc<RefCell<Option<FormValue>>>,
    }
    impl gpui::Render for Page {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let submitted = self.submitted.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |data, _, _| {
                    submitted.replace(data.get("pass").cloned());
                })
                .child(
                    PasswordInput::new()
                        .with_options(PasswordInputOptions {
                            default_value: Some("initial".into()),
                            name: Some("pass".into()),
                            ..Default::default()
                        })
                        .controller(&self.input)
                        .child(PasswordInputControl::new().w(px(150.)).h(px(26.)))
                        .child(PasswordInputToggle::new().size(px(26.)).child("Reveal")),
                )
        }
    }
    let input = create_password_input_controller();
    let form = FormController::new();
    let submitted = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|_, _| Page {
        input: input.clone(),
        form: form.clone(),
        submitted: submitted.clone(),
    });
    cx.update(|window, cx| {
        input.focus(window, cx);
        window.focus_next(cx);
    });
    cx.simulate_keystrokes("space");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.update(|window, cx| {
        assert!(input.is_visible());
        let toggle = window.focused(cx).unwrap();
        input.focus(window, cx);
        assert!(!toggle.is_focused(window));
        assert!(input.set_value("changed", Default::default(), window, cx));
        form.submit(window, cx);
        assert_eq!(*submitted.borrow(), Some(FormValue::Text("changed".into())));
        assert!(!input.is_visible());
        form.reset(window, cx);
        assert_eq!(input.get_value().as_ref(), "initial");
    });
}

#[gpui::test]
fn tabs_discard_unactivated_focus_on_blur(cx: &mut TestAppContext) {
    use gpui_ui_sdk::tabs::*;
    struct Pages(TabsController);
    impl gpui::Render for Pages {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement;
            Tabs::with_options(TabsOptions {
                controller: Some(self.0.clone()),
                activation: TabsActivation::Manual,
                ..Default::default()
            })
            .child(TabsList::with_props(()).children(["Notes", "Files"].map(
                |value| {
                    TabsTab::with_props(TabsTabProps {
                        value: value.into(),
                        disabled: false,
                    })
                    .child(value)
                },
            )))
        }
    }
    let tabs = create_tabs_controller();
    let (_page, cx) = cx.add_window_view(|_, _| Pages(tabs.clone()));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.update(|window, cx| tabs.focus(window, cx));
    cx.simulate_keystrokes("right");
    assert_eq!(
        cx.update(|window, _| tabs.focused_value(window)).as_deref(),
        Some("Files")
    );
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    cx.update(|window, cx| tabs.focus(window, cx));
    cx.simulate_keystrokes("enter");
    assert_eq!(tabs.get_value().as_deref(), Some("Notes"));
}

#[gpui::test]
fn range_slider_preserves_gaps_and_commits_once_per_gesture(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        use gpui::ParentElement;
        SliderBinding::new(
            "Cost",
            SliderOptions {
                default_value: Some([46., 51.].into()),
                min_steps_between_thumbs: 5.,
                ..Default::default()
            },
            |s| {
                s.child(
                    SliderControl::new()
                        .child(SliderThumb::new())
                        .child(SliderThumb::new().index(1)),
                )
            },
            cx,
        )
    });
    use gpui_ui_sdk::agent::{Access, Agent};
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&view, Access::Interactive, cx);
        agent
    });
    let commits = Rc::new(Cell::new(0));
    let target = commits.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &RequestedChange, _| {
            if event.mode != Some(Observation::Committed) {
                return;
            }
            target.set(target.get() + 1)
        })
        .detach();
        assert_eq!(view.read(cx).get_value().as_ref(), [46., 51.]);
    });
    cx.focus(&view);
    cx.simulate_keystrokes("end");
    assert_eq!(
        view.read_with(cx, |v, _| v.get_value().clone()).as_ref(),
        [46., 51.]
    );
    cx.simulate_keystrokes("left left");
    assert_eq!(commits.get(), 0);
    agent.read_with(cx, |a, _| assert_eq!(a.history().1, 0));
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("left").unwrap(),
    });
    assert_eq!(commits.get(), 1);
    agent.read_with(cx, |a, _| assert_eq!(a.history().1, 1));
}

#[gpui::test]
fn immediate_completion_can_read_the_presence_entity(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, cx| Textarea::new(Default::default(), cx));
    let presence = cx.new(|_| Presence::new(false));
    let done = Rc::new(Cell::new(false));
    let observed = done.clone();
    let reader = presence.clone();
    cx.update(|window, cx| {
        animate_in(
            &presence,
            PresenceMotion {
                duration: Duration::ZERO,
                ..Default::default()
            },
            Some(Box::new(move |_, cx| {
                observed.set(reader.read(cx).phase() == PresencePhase::Shown);
            })),
            window,
            cx,
        )
    });
    cx.run_until_parked();
    assert!(done.get());
}

#[gpui::test]
fn multiple_calendar_toggles_in_sorted_order_and_validates_agent_writes(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        agent::Control,
        calendar::{CalendarApi, CalendarMode, CalendarOptions, DateMatcher},
        kernel::define_primitive,
        time::{Date, Month},
    };
    use serde_json::json;
    let calendar = cx.new(|_| {
        define_primitive::<CalendarApi>().create(
            "calendar",
            CalendarOptions {
                mode: CalendarMode::Multiple,
                default_month: Some("2026-10".into()),
                unavailable: Rc::new(vec![DateMatcher::Date(
                    Date::from_calendar_date(2026, Month::October, 17).unwrap(),
                )]),
                ..Default::default()
            },
        )
    });
    calendar.update(cx, |calendar, cx| {
        calendar
            .apply("setValue", &[json!(["2026-10-16", "2026-10-15"])], cx)
            .unwrap();
        assert_eq!(
            calendar.inspect().value,
            json!(["2026-10-15", "2026-10-16"])
        );
        assert!(
            calendar
                .apply("setValue", &[json!(["2026-10-17"])], cx)
                .is_err()
        );
        assert_eq!(
            calendar.inspect().value,
            json!(["2026-10-15", "2026-10-16"])
        );
        calendar
            .apply("setValue", &[json!(["2026-10-16"])], cx)
            .unwrap();
        assert_eq!(calendar.inspect().value, json!(["2026-10-16"]));
    });
}

#[gpui::test]
fn checkbox_group_tabs_past_disabled_options_and_toggles_once(cx: &mut TestAppContext) {
    use gpui::ParentElement;
    use gpui_ui_sdk::checkbox::{
        Checkbox, CheckboxGroup, CheckboxGroupController, create_checkbox_group_controller,
    };

    struct GroupView(CheckboxGroupController);

    impl gpui::Render for GroupView {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            CheckboxGroup::new()
                .controller(&self.0)
                .child(Checkbox::new().value("a").aria_label("A"))
                .child(Checkbox::new().value("b").aria_label("B").disabled(true))
                .child(Checkbox::new().value("c").aria_label("C"))
        }
    }

    let group = create_checkbox_group_controller();
    let (_, cx) = cx.add_window_view(|_, _| GroupView(group.clone()));
    cx.run_until_parked();
    cx.update(|window, cx| group.focus(window, cx));
    for _ in 0..2 {
        cx.simulate_keystrokes("space");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        cx.update(|window, cx| window.focus_next(cx));
    }
    assert_eq!(
        group
            .get_value()
            .iter()
            .map(|s| s.as_ref())
            .collect::<Vec<&str>>(),
        ["a", "c"]
    );
}
