//! Regression tests for bugs found in mounted components.

use gpui::{
    AppContext, Bounds, Focusable, KeyUpEvent, Keystroke, TestAppContext, VisualContext, point, px,
    size,
};
use gpui_ui_sdk::{
    ChoiceGroup, ChoiceStyle,
    forms::{Field, Form, FormValue},
    image::{CropImageOptions, ImageCrop, ImageSource, crop_image},
    layout::{Point, ResizeBox, ResizeHandle, ResizeLimits, create_resize},
    motion::{Presence, PresenceMotion, PresencePhase, animate_in},
    multiline::{Textarea, TextareaOptions},
    navigation::Item,
    number::StepRange,
    numeric::{RangeSlider, RangeSliderCommitted, RangeSliderOptions},
    text::PasswordInput,
    timeline::{Span, SpanTrack, SpansOptions, create_spans},
};
use std::{cell::Cell, rc::Rc, time::Duration};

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
fn west_resize_preserves_opposite_edge_and_minimum_on_commit() {
    let bounds = ResizeBox {
        x: 3.,
        y: 0.,
        width: 50.,
        height: 23.,
    };
    let mut resize = create_resize([("item".into(), bounds)]);
    assert!(resize.begin("item", ResizeHandle::West, Point { x: 0., y: 0. }));
    assert!(resize.pointer_move(
        Point { x: 49., y: 0. },
        1.,
        false,
        ResizeLimits {
            min: Point { x: 12., y: 10. },
            ..Default::default()
        },
        |_| {}
    ));
    resize.commit(10.).unwrap();
    let committed = resize.boxes()["item"];
    assert_eq!(
        (
            committed.width,
            committed.x + committed.width,
            committed.height
        ),
        (12., 53., 23.)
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
    assert!(spans.span_pointer_down(&tracks, "a", None, point(px(20.), px(10.))));
    span.data = "before threshold";
    spans.set_value(vec![span.clone()]);
    assert!(spans.pointer_move(&tracks, point(px(20.), px(20.))));
    assert_eq!(spans.spans()[0].data, "before threshold");
    span.data = "updated";
    spans.set_value(vec![span]);
    assert_eq!(spans.spans()[0].data, "updated");
    spans.pointer_move(&tracks, point(px(20.), px(25.)));
    assert!(spans.pointer_up());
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
    let (input, cx) = cx.add_window_view(|window, cx| {
        PasswordInput::new("Passphrase", window, cx).with_default_value("initial")
    });
    let field = cx.new(|cx| Field::new("pass", "Passphrase", input.clone(), cx));
    let mut form = Form::new();
    form.register(field);
    cx.focus(&input);
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("space");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("space").unwrap(),
    });
    cx.update(|window, cx| {
        assert!(input.read(cx).is_revealed());
        assert!(!input.read(cx).focus_handle(cx).is_focused(window));
        input.update(cx, |field, cx| field.set_value("changed", cx));
        assert_eq!(
            form.submit(window, cx).unwrap()[0].1,
            FormValue::Text("changed".into())
        );
        assert!(!input.read(cx).is_revealed());
        form.reset(cx);
        assert_eq!(input.read(cx).value(), "initial");
    });
}

#[gpui::test]
fn tabs_discard_unactivated_focus_on_blur(cx: &mut TestAppContext) {
    let (tabs, cx) = cx.add_window_view(|_, cx| {
        ChoiceGroup::new(
            "Pages",
            ["Notes", "Files"].map(Item::new).into(),
            ChoiceStyle::Tabs,
            0,
            cx,
        )
        .manual(true)
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.focus(&tabs);
    cx.simulate_keystrokes("right");
    tabs.read_with(cx, |tabs, _| assert_eq!(tabs.focused_index(), Some(1)));
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    cx.focus(&tabs);
    cx.simulate_keystrokes("enter");
    tabs.read_with(cx, |tabs, _| assert_eq!(tabs.selected(), Some(0)));
}

#[gpui::test]
fn range_slider_preserves_gaps_and_commits_once_per_gesture(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        RangeSlider::new(
            "Cost",
            StepRange {
                min: 0.,
                max: 100.,
                step: 1.,
            },
            [50., 51.],
            RangeSliderOptions {
                minimum_gap: 4.1,
                ..Default::default()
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
        cx.subscribe(&view, move |_, _: &RangeSliderCommitted, _| {
            target.set(target.get() + 1)
        })
        .detach();
        assert_eq!(view.read(cx).values(), [46., 51.]);
    });
    cx.focus(&view);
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
        Calendar, CalendarOptions,
        agent::Control,
        calendar::{DateBounds, Selection},
        forms::FormControl,
        time::{Date, Month},
    };
    use serde_json::json;
    let day = |n| Date::from_calendar_date(2026, Month::October, n).unwrap();
    let (calendar, cx) = cx.add_window_view(|_, cx| {
        let mut calendar = Calendar::new(
            day(16),
            Selection::Multiple(Default::default()),
            DateBounds::default(),
            cx,
        );
        calendar.set_options(
            CalendarOptions {
                unavailable: Some(Box::new(|date| date.day() == 17)),
                ..Default::default()
            },
            cx,
        );
        calendar.set_required(true, cx);
        calendar
    });
    cx.focus(&calendar);
    cx.simulate_keystrokes("space left space");
    calendar.update(cx, |calendar, cx| {
        assert_eq!(
            calendar.inspect().value,
            json!(["2026-10-15", "2026-10-16"])
        );
        assert_eq!(calendar.form_values().len(), 2);
        assert!(
            calendar
                .apply("setValue", &[json!(["2026-10-17"])], cx)
                .is_err()
        );
        assert_eq!(calendar.form_values().len(), 2);
    });
    cx.simulate_keystrokes("space");
    calendar.update(cx, |calendar, cx| {
        assert_eq!(calendar.inspect().value, json!(["2026-10-16"]));
        calendar.reset(cx);
        assert!(!calendar.violations().is_empty());
    });
}

#[gpui::test]
fn checkbox_group_tabs_past_disabled_options_and_toggles_once(cx: &mut TestAppContext) {
    use gpui_ui_sdk::forms::{CheckboxGroup, CheckboxOption};
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut skipped = CheckboxOption::new("b", "B");
        skipped.disabled = true;
        CheckboxGroup::new(
            "Letters",
            vec![
                CheckboxOption::new("a", "A"),
                skipped,
                CheckboxOption::new("c", "C"),
            ],
            Default::default(),
            cx,
        )
    });
    cx.focus(&view);
    for _ in 0..2 {
        cx.simulate_keystrokes("space");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        cx.update(|window, cx| window.focus_next(cx));
    }
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.value()
                .iter()
                .map(|s| s.as_ref())
                .collect::<Vec<&str>>(),
            ["a", "c"]
        )
    });
}
