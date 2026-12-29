use super::*;
use gpui::{Context, Modifiers, Render, TestAppContext, div, prelude::*, px};

struct Fixture {
    tooltip: Tooltip,
    trigger: FocusHandle,
    content: FocusHandle,
    mode: Option<TooltipType>,
    shortcut: Option<SharedString>,
    name: Option<&'static str>,
    toggleable: bool,
    close_on_press: bool,
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        self.tooltip.configure(
            TooltipOptions {
                r#type: self.mode,
                shortcut: self.shortcut.clone(),
                toggleable: self.toggleable,
                close_on_press: self.close_on_press,
                ..Default::default()
            },
            window,
            cx,
        );
        let trigger = TooltipTrigger::bind(
            Some(&self.tooltip),
            "help".into(),
            self.trigger.clone(),
            None,
            TooltipTriggerProps {
                text: Some("Help".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("help")
                    .role(gpui::Role::Button)
                    .when_some(self.name, |button, name| button.aria_label(name))
                    .debug_selector(|| "help-trigger".to_owned())
                    .h(px(35.))
                    .w(px(85.))
            },
        );
        let content = TooltipContent::bind(
            &self.tooltip,
            self.content.clone(),
            TooltipContentProps::default(),
            window,
            cx,
            |_| div().h(px(25.)).w(px(85.)).child("Help"),
        );
        div().pt_8().child(trigger).children(content)
    }
}

#[gpui::test]
fn a_toggleable_tooltip_opens_and_closes_on_press(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        tooltip: Tooltip::new(Default::default(), window, cx),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        mode: None,
        shortcut: Some("ctrl+h".into()),
        name: Some("Open support"),
        toggleable: true,
        close_on_press: true,
    });
    let trigger = cx.debug_bounds("help-trigger").unwrap().center();
    cx.simulate_click(trigger, Modifiers::default());
    view.read_with(cx, |view, _| assert!(view.tooltip.api().is_open()));
    cx.simulate_click(trigger, Modifiers::default());
    view.read_with(cx, |view, _| assert!(!view.tooltip.api().is_open()));
}

#[gpui::test]
fn a_closed_tooltip_exposes_its_text_without_owning_expansion(cx: &mut TestAppContext) {
    for (mode, name) in [
        (None, None),
        (None, Some("Open support")),
        (Some(TooltipType::Label), Some("Open support")),
        (Some(TooltipType::Description), Some("Open support")),
    ] {
        let (_, cx) = cx.add_window_view(|window, cx| Fixture {
            tooltip: Tooltip::new(Default::default(), window, cx),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            mode,
            shortcut: Some("ctrl+h".into()),
            name,
            toggleable: false,
            close_on_press: true,
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let button = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|row| row["aria"]["role"] == "Button")
                .unwrap();
            let aria = &button["aria"];
            assert!(aria["expanded"].is_null());
            assert_eq!(aria["keyboard_shortcut"], "Control+H");
            if mode == Some(TooltipType::Label) || name.is_none() {
                assert_eq!(aria["label"], "Help");
                assert!(aria["description"].is_null());
            } else {
                assert_eq!(aria["label"], "Open support");
                assert_eq!(aria["description"], "Help");
            }
        });
    }
}

#[gpui::test]
fn closed_tooltip_formats_a_late_shortcut_for_apple(cx: &mut TestAppContext) {
    use crate::platform::{ShortcutPlatform, set_platform};

    cx.update(|cx| set_platform(cx, ShortcutPlatform::Apple));
    let mut shortcuts = Vec::new();
    for initial in [None, Some("mod+s")] {
        let (view, cx) = cx.add_window_view(|window, cx| Fixture {
            tooltip: Tooltip::new(Default::default(), window, cx),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            mode: None,
            shortcut: initial.map(Into::into),
            name: Some("Save"),
            toggleable: false,
            close_on_press: true,
        });
        cx.simulate_accessibility_activation();
        let read = |cx: &mut gpui::VisualTestContext| {
            crate::testing::settle(cx);
            view.read_with(cx, |view, _| {
                let api = view.tooltip.api();
                assert!(!api.is_open());
                assert!(!api.link.current().unwrap().state().mounted);
            });
            cx.update(|window, _| {
                let tree: serde_json::Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                let trigger = tree["nodes"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find(|node| {
                        node["aria"]["role"] == "Button" && node["aria"]["label"] == "Save"
                    })
                    .unwrap();
                trigger["aria"]["keyboard_shortcut"].clone()
            })
        };
        if initial.is_none() {
            assert!(read(cx).is_null());
            view.update(cx, |view, cx| {
                view.shortcut = Some("mod+s".into());
                cx.notify();
            });
        }
        shortcuts.push(read(cx));
    }
    assert_eq!(shortcuts[0], shortcuts[1]);
    assert_eq!(shortcuts[0], "Meta+S");
}

struct TooltipPair {
    tip: Tooltip<&'static str>,
    buttons: [FocusHandle; 2],
    content: FocusHandle,
}

impl Render for TooltipPair {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let triggers = [("Mon", "tooltip-mon"), ("Tue", "tooltip-tue")]
            .into_iter()
            .zip(self.buttons.iter().cloned())
            .map(|((payload, id), focus)| {
                TooltipTrigger::bind(
                    Some(&self.tip),
                    id.into(),
                    focus,
                    None,
                    TooltipTriggerProps {
                        payload: Some(payload),
                        text: Some("Day".into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                    |_| {
                        div()
                            .id(id)
                            .role(gpui::Role::Button)
                            .aria_label(payload)
                            .debug_selector(move || id.into())
                            .w(px(72.))
                            .h(px(30.))
                    },
                )
            })
            .collect::<Vec<_>>();
        let content = TooltipContent::bind(
            &self.tip,
            self.content.clone(),
            TooltipContentProps::default(),
            window,
            cx,
            |state| div().child(state.payload.unwrap_or("Day")),
        );
        div().flex().gap_2().children(triggers).children(content)
    }
}

#[gpui::test]
fn tooltip_description_follows_its_active_trigger_even_after_visual_close(cx: &mut TestAppContext) {
    let controller = create_tooltip_controller();
    let (_, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(Duration::ZERO),
                controller: Some(controller.clone()),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    let check = |cx: &mut gpui::VisualTestContext, expected: &str| {
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            for name in ["Mon", "Tue"] {
                let button = tree["nodes"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find(|node| node["aria"]["role"] == "Button" && node["aria"]["label"] == name)
                    .unwrap();
                let description = button["aria"]["description"].as_str();
                assert_eq!(description, (name == expected).then_some("Day"), "{tree}");
            }
        });
    };
    check(cx, "Mon");
    let button = cx.debug_bounds("tooltip-tue").unwrap().center();
    cx.simulate_mouse_move(button, None, Modifiers::default());
    crate::testing::settle(cx);
    assert!(controller.is_open());
    check(cx, "Tue");
    cx.update(|window, cx| assert!(controller.close(Default::default(), None, window, cx)));
    crate::testing::settle(cx);
    assert!(!controller.is_open());
    check(cx, "Tue");
}

fn pair(
    options: TooltipOptions<&'static str>,
    window: &mut Window,
    cx: &mut Context<TooltipPair>,
) -> TooltipPair {
    TooltipPair {
        tip: Tooltip::new(options, window, cx),
        buttons: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        content: cx.focus_handle(),
    }
}

#[gpui::test]
fn authored_tooltip_transition_delays_completion_and_retains_the_exit(cx: &mut TestAppContext) {
    let duration = Duration::from_millis(150);
    let completed = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                transition_duration: duration,
                on_open_change_complete: Some(Rc::new({
                    let completed = completed.clone();
                    move |open| completed.borrow_mut().push(open)
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    cx.update(|window, cx| assert!(api.set_open(true, Default::default(), window, cx)));
    crate::testing::settle(cx);
    assert!(api.is_open());
    assert!(completed.borrow().is_empty());
    cx.executor().advance_clock(duration);
    crate::testing::settle(cx);
    assert_eq!(*completed.borrow(), [true]);
    cx.update(|window, cx| assert!(api.close(Default::default(), None, window, cx)));
    assert!(api.link.current().unwrap().state().mounted);
    assert_eq!(*completed.borrow(), [true]);
    cx.executor().advance_clock(duration);
    crate::testing::settle(cx);
    assert!(!api.link.current().unwrap().state().mounted);
    assert_eq!(*completed.borrow(), [true, false]);
}

#[gpui::test]
fn tooltip_opens_on_keyboard_focus_and_escape_dismisses(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(Duration::ZERO),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.tip.api().is_open()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.tip.api().is_open()));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn disabled_toggleable_tooltip_blocks_opening_but_allows_a_closing_press(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                toggleable: true,
                disabled: true,
                delay: Some(Duration::ZERO),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let point = cx.debug_bounds("tooltip-mon").unwrap().center();
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    cx.simulate_click(point, Modifiers::default());
    crate::testing::settle(cx);
    assert!(!api.is_open());
    cx.update(|window, cx| drop(api.open(Default::default(), window, cx)));
    crate::testing::settle(cx);
    assert!(api.is_open());
    cx.simulate_click(point, Modifiers::default());
    crate::testing::settle(cx);
    assert!(!api.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn disabled_tooltip_can_open_by_controller(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                disabled: true,
                delay: Some(Duration::ZERO),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let button = cx.debug_bounds("tooltip-mon").unwrap().center();
    cx.simulate_mouse_move(button, None, Modifiers::default());
    cx.run_until_parked();
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    assert!(!api.is_open());
    cx.update(|window, cx| {
        drop(api.open(crate::popups::PopupOpenOptions::default(), window, cx));
        assert!(api.is_open());
        assert!(api.close(Default::default(), None, window, cx));
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_trigger_payload_arrives_before_the_open_event(cx: &mut TestAppContext) {
    let controller = create_tooltip_controller();
    let events = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(Duration::ZERO),
                controller: Some(controller.clone()),
                on_open_change: Some(Rc::new({
                    let events = Rc::downgrade(&events);
                    let controller = controller.clone();
                    move |open, _| {
                        events
                            .upgrade()
                            .unwrap()
                            .borrow_mut()
                            .push((open, controller.get_payload()))
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let button = cx.debug_bounds("tooltip-mon").unwrap().center();
    cx.simulate_mouse_move(button, None, Modifiers::default());
    cx.run_until_parked();
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some("Mon"));
    assert_eq!(*events.borrow(), [(true, Some("Mon"))]);
    cx.update(|window, cx| {
        controller.close(Default::default(), None, window, cx);
    });
    assert_eq!(events.borrow().last(), Some(&(false, Some("Mon"))));
}

#[gpui::test]
fn tooltip_reopening_with_equal_payload_emits_once(cx: &mut TestAppContext) {
    let events = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                on_payload_change: Some(Rc::new({
                    let events = events.clone();
                    move |payload, details| {
                        events.borrow_mut().push((payload.copied(), details.reason))
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    cx.update(|window, cx| {
        for _ in 0..2 {
            drop(api.open(
                crate::popups::PopupOpenOptions {
                    payload: Some("Mon"),
                    ..Default::default()
                },
                window,
                cx,
            ));
            api.close(Default::default(), None, window, cx);
        }
    });
    assert_eq!(
        *events.borrow(),
        [(Some("Mon"), TooltipPayloadChangeReason::Imperative)]
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_payload_veto_keeps_value_but_changes_trigger(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(Duration::ZERO),
                close_delay: Some(Duration::ZERO),
                on_payload_change: Some(Rc::new(|payload, details| {
                    if payload == Some(&"Tue") {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    for id in ["tooltip-mon", "tooltip-tue"] {
        let position = cx.debug_bounds(id).unwrap().center();
        cx.simulate_mouse_move(position, None, Modifiers::default());
        cx.run_until_parked();
        assert!(api.is_open());
        assert_eq!(api.get_payload(), Some("Mon"));
        assert_eq!(
            api.link.current().unwrap().state().trigger.as_deref(),
            Some(id)
        );
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_trigger_takes_over_a_controller_anchor(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(Duration::from_millis(500)),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    cx.simulate_mouse_move(gpui::point(px(420.), px(290.)), None, Modifiers::default());
    crate::testing::settle(cx);
    assert!(!api.is_open());
    cx.update(|window, cx| {
        let anchor = crate::platform::VirtualAnchor::Point(gpui::point(px(310.), px(160.)));
        drop(api.open(
            crate::popups::PopupOpenOptions {
                anchor: Some(anchor.into()),
                payload: Some("Controller"),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    crate::testing::settle(cx);
    let geometry = api.link.current().unwrap().geometry().unwrap();
    assert_eq!(geometry.anchor, gpui::size(px(0.), px(0.)));
    assert_eq!(geometry.side, crate::platform::PhysicalSide::Top);
    assert_eq!(geometry.align, crate::platform::Align::Center);
    let first = cx.debug_bounds("tooltip-mon").unwrap();
    assert_eq!(
        api.link.current().unwrap().state().trigger.as_deref(),
        Some("tooltip-mon")
    );
    cx.simulate_mouse_move(first.center(), None, Modifiers::default());
    crate::testing::settle(cx);
    assert_eq!(api.get_payload(), Some("Controller"));
    assert_eq!(
        api.link.current().unwrap().geometry().unwrap().anchor,
        gpui::size(px(0.), px(0.))
    );

    let second = cx.debug_bounds("tooltip-tue").unwrap();
    cx.simulate_mouse_move(second.center(), None, Modifiers::default());
    crate::testing::settle(cx);
    assert_eq!(
        api.link.current().unwrap().state().trigger.as_deref(),
        Some("tooltip-tue")
    );
    assert_eq!(api.get_payload(), Some("Tue"));
    assert_eq!(
        api.link.current().unwrap().geometry().unwrap().anchor,
        second.size
    );
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_leave_cancels_pending_open_and_disabling_open_tooltip_allows_leave(
    cx: &mut TestAppContext,
) {
    let clock = cx.background_executor.clone();
    let delay = Duration::from_millis(100);
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(delay),
                close_delay: Some(Duration::ZERO),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    let button = cx.debug_bounds("tooltip-mon").unwrap().center();
    let outside = gpui::point(px(350.), px(120.));
    cx.simulate_mouse_move(button, None, Modifiers::default());
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    clock.advance_clock(delay);
    cx.run_until_parked();
    assert!(!api.is_open());
    cx.simulate_mouse_move(button, None, Modifiers::default());
    clock.advance_clock(delay);
    cx.run_until_parked();
    assert!(api.is_open());
    view.update_in(cx, |view, window, cx| {
        view.tip.configure(
            TooltipOptions {
                disabled: true,
                close_delay: Some(Duration::ZERO),
                ..Default::default()
            },
            window,
            cx,
        );
    });
    assert!(api.is_open());
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    cx.run_until_parked();
    assert!(!api.is_open());
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_hover_delay_cancels_on_leave_and_ignores_touch_tap(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (view, cx) = cx.add_window_view(|window, cx| pair(Default::default(), window, cx));
    let api = view.read_with(cx, |view, _| view.tip.api().clone());
    let button = cx.debug_bounds("tooltip-mon").unwrap().center();
    let outside = gpui::point(px(350.), px(120.));
    cx.simulate_mouse_move(button, None, Modifiers::default());
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!api.is_open());
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            position: button,
            phase,
            ..Default::default()
        });
    }
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(!api.is_open());
}

#[cfg(debug_assertions)]
struct NestedTips {
    tips: [Tooltip; 3],
    triggers: [FocusHandle; 3],
    contents: [FocusHandle; 3],
    middle: bool,
}

#[cfg(debug_assertions)]
impl Render for NestedTips {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut trigger = None;
        let mut contents = Vec::new();
        for (index, (id, size, padding)) in [
            ("tooltip-inner", 25., 0.),
            ("tooltip-middle", 130., 24.),
            ("tooltip-outer", 200., 12.),
        ]
        .into_iter()
        .enumerate()
        {
            if index == 1 && !self.middle {
                continue;
            }
            let inner = trigger.take();
            trigger = Some(TooltipTrigger::bind(
                Some(&self.tips[index]),
                id.into(),
                self.triggers[index].clone(),
                None,
                TooltipTriggerProps {
                    text: Some(id.into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| {
                    div()
                        .id(id)
                        .size(px(size))
                        .p(px(padding))
                        .debug_selector(move || id.into())
                        .children(inner)
                },
            ));
            contents.extend(TooltipContent::bind(
                &self.tips[index],
                self.contents[index].clone(),
                TooltipContentProps::default(),
                window,
                cx,
                move |_| div().h(px(24.)).child(id),
            ));
        }
        div().children(trigger).children(contents)
    }
}

#[cfg(debug_assertions)]
fn nested_options() -> TooltipOptions {
    TooltipOptions {
        delay: Some(Duration::ZERO),
        close_delay: Some(Duration::ZERO),
        ..Default::default()
    }
}

#[cfg(debug_assertions)]
fn nested(window: &mut Window, cx: &mut Context<NestedTips>) -> NestedTips {
    NestedTips {
        tips: std::array::from_fn(|_| Tooltip::new(nested_options(), window, cx)),
        triggers: std::array::from_fn(|_| cx.focus_handle()),
        contents: std::array::from_fn(|_| cx.focus_handle()),
        middle: true,
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn three_nested_tooltips_resume_in_order_or_skip_inactive_triggers(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(nested);
    let points = ["tooltip-inner", "tooltip-middle", "tooltip-outer"].map(|id| {
        let bounds = cx.debug_bounds(id).unwrap();
        gpui::point(bounds.right() - px(4.), bounds.bottom() - px(4.))
    });
    for index in [2, 1, 0, 1, 2, 1, 0, 2] {
        cx.simulate_mouse_move(points[index], None, Modifiers::default());
        cx.run_until_parked();
        let open = view.read_with(cx, |view, _| {
            std::array::from_fn(|i| view.tips[i].api().is_open())
        });
        assert_eq!(open, std::array::from_fn::<_, 3, _>(|i| i == index));
    }
    for index in [1, 0] {
        cx.simulate_mouse_move(points[index], None, Modifiers::default());
        cx.run_until_parked();
    }
    view.update_in(cx, |view, window, cx| {
        view.tips[2].configure(
            TooltipOptions {
                disabled: true,
                ..nested_options()
            },
            window,
            cx,
        )
    });
    cx.simulate_mouse_move(points[2], None, Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(!view.tips[2].api().is_open());
        assert!(!view.tips[0].api().is_open());
    });
}

#[gpui::test]
#[cfg(debug_assertions)]
fn nested_tooltip_restores_outer_on_leave_but_not_escape(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| NestedTips {
        middle: false,
        ..nested(window, cx)
    });
    let outer = cx.debug_bounds("tooltip-outer").unwrap().center() + gpui::point(px(80.), px(80.));
    let inner = cx.debug_bounds("tooltip-inner").unwrap().center();
    for (position, index) in [(outer, 2), (inner, 0), (outer, 2), (inner, 0)] {
        cx.simulate_mouse_move(position, None, Modifiers::default());
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.tips[index].api().is_open()));
    }
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.tips[0].api().is_open()));
    cx.simulate_mouse_move(outer, None, Modifiers::default());
    cx.run_until_parked();
    assert!(!view.read_with(cx, |view, _| view.tips[2].api().is_open()));
    cx.simulate_mouse_move(gpui::point(px(350.), px(200.)), None, Modifiers::default());
    cx.simulate_mouse_move(outer, None, Modifiers::default());
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.tips[2].api().is_open()));
}

#[gpui::test]
#[cfg(debug_assertions)]
fn tooltip_disabled_during_hover_delay_stays_closed_until_a_fresh_hover(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let delay = Duration::from_millis(200);
    let (view, cx) = cx.add_window_view(|window, cx| {
        pair(
            TooltipOptions {
                delay: Some(delay),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let tip = view.read_with(cx, |view, _| view.tip.api().clone());
    let trigger = cx.debug_bounds("tooltip-mon").unwrap().center();
    let outside = gpui::point(px(350.), px(120.));
    cx.simulate_mouse_move(trigger, None, Modifiers::default());
    clock.advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(!tip.is_open());
    view.update_in(cx, |view, window, cx| {
        view.tip.configure(
            TooltipOptions {
                disabled: true,
                delay: Some(delay),
                ..Default::default()
            },
            window,
            cx,
        );
    });
    clock.advance_clock(delay);
    cx.run_until_parked();
    assert!(!tip.is_open());

    view.update_in(cx, |view, window, cx| {
        view.tip.configure(
            TooltipOptions {
                delay: Some(delay),
                ..Default::default()
            },
            window,
            cx,
        );
    });
    cx.run_until_parked();
    assert!(!tip.is_open());
    cx.simulate_mouse_move(outside, None, Modifiers::default());
    cx.simulate_mouse_move(trigger, None, Modifiers::default());
    clock.advance_clock(delay);
    cx.run_until_parked();
    assert!(tip.is_open());
}
