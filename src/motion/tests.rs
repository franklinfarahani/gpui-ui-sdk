use super::*;
use crate::direct_manipulation::*;
use gpui::{
    App, AppContext, Context, Entity, Focusable, InputEvent, InteractiveElement, IntoElement,
    Modifiers, MouseButton, ParentElement, Render, Styled, Subscription, TestAppContext,
    TouchEvent, TouchId, TouchPhase, Window, div, point, prelude::FluentBuilder, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

struct PressView {
    binding: Entity<PressBinding>,
    _observe: Subscription,
}

impl Render for PressView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().child(PressBinding::element(
            &self.binding,
            "press",
            div().w(px(120.0)).h(px(50.0)).child("Press"),
            cx,
        ))
    }
}

#[gpui::test]
fn hold_allows_short_click_and_filters_held_and_canceled_releases(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let hold = log.clone();
    let clicks = log.clone();
    let ends = log.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                on_hold: Some(Rc::new(move |_, _, _, _| {
                    hold.borrow_mut().push("hold");
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    ends.borrow_mut()
                        .push(if end.canceled { "cancel" } else { "end" });
                })),
                on_click: Some(Rc::new(move |_, _| clicks.borrow_mut().push("click"))),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let center = point(px(20.0), px(20.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(center, None, mods);
    cx.simulate_mouse_down(center, MouseButton::Left, mods);
    cx.simulate_mouse_up(center, MouseButton::Left, mods);
    assert_eq!(*log.borrow(), ["end", "click"]);

    cx.simulate_mouse_down(center, MouseButton::Left, mods);
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(499));
    while clock.tick() {}
    assert_eq!(*log.borrow(), ["end", "click"]);
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    assert_eq!(*log.borrow(), ["end", "click", "hold"]);
    cx.simulate_mouse_up(center, MouseButton::Left, mods);
    assert_eq!(*log.borrow(), ["end", "click", "hold", "end"]);

    cx.simulate_mouse_down(center, MouseButton::Left, mods);
    cx.simulate_mouse_move(point(px(150.0), px(20.0)), MouseButton::Left, mods);
    cx.simulate_mouse_up(center, MouseButton::Left, mods);
    assert_eq!(*log.borrow(), ["end", "click", "hold", "end", "cancel"]);
}

#[gpui::test]
fn empty_hold_keys_leave_keyboard_events_to_the_parent(cx: &mut TestAppContext) {
    let keys = Rc::new(RefCell::new(Vec::new()));
    let received = keys.clone();
    let (parent, cx) = cx.add_window_view(move |window, cx| {
        struct Parent {
            press: Entity<PressBinding>,
            keys: Rc<RefCell<Vec<String>>>,
        }

        impl Render for Parent {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, _| {
                        assert!(!window.default_prevented());
                        this.keys.borrow_mut().push(event.keystroke.key.clone());
                    }))
                    .child(PressBinding::element(
                        &self.press,
                        "press",
                        div().child("Press"),
                        cx,
                    ))
            }
        }

        let press = bind_hold(
            BindHoldOptions {
                keys: Vec::new(),
                on_click: Some(Rc::new(|_, _| panic!("empty keys activated the hold"))),
                ..Default::default()
            },
            window,
            cx,
        );
        Parent {
            press,
            keys: received,
        }
    });
    cx.update(|window, cx| {
        parent
            .read(cx)
            .press
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.simulate_keystrokes("space enter");
    assert_eq!(*keys.borrow(), ["space", "enter"]);
}

#[gpui::test]
fn repeat_pauses_outside_and_stops_when_callback_refuses(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let counts = steps.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, _, _| {
                    let count = details.count;

                    counts.borrow_mut().push(count);
                    count < 2
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let inside = point(px(20.0), px(20.0));
    let outside = point(px(20.0), px(70.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    assert_eq!(*steps.borrow(), [1]);
    cx.simulate_mouse_move(outside, MouseButton::Left, mods);
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(400));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1]);
    cx.simulate_mouse_move(inside, MouseButton::Left, mods);
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2]);
    clock.advance_clock(Duration::from_millis(180));
    while clock.tick() {}
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    assert_eq!(*steps.borrow(), [1, 2]);
}

struct SwipeView {
    group: Entity<SwipeActions>,
    row: SwipeRow,
    _observe: Subscription,
}

impl Render for SwipeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = self.row.start.buttons[0].clone();
        div().w(px(240.0)).child(SwipeActions::bind_row(
            &self.group,
            "row",
            self.row.clone(),
            div().h(px(50.0)).child("Content"),
            |_, active| {
                div()
                    .id("action")
                    .track_focus(&button)
                    .tab_stop(active)
                    .child("Action")
                    .into_any_element()
            },
            cx,
        ))
    }
}

#[gpui::test]
fn swipe_reveals_actions_and_escape_returns_focus(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let group = create_swipe_actions(SwipeActionsOptions::default(), window, cx);
        let observe = cx.observe(&group, |_, _, cx| cx.notify());
        let row = SwipeRow {
            key: "row".into(),
            rtl: false,
            focus: cx.focus_handle(),
            start: SwipeStrip {
                width: px(80.0),
                buttons: vec![cx.focus_handle()],
            },
            end: Default::default(),
        };
        SwipeView {
            group,
            row,
            _observe: observe,
        }
    });
    let mods = Modifiers::default();
    let start = point(px(20.0), px(20.0));
    let end = point(px(70.0), px(20.0));
    cx.simulate_mouse_move(start, None, mods);
    cx.simulate_mouse_down(start, MouseButton::Left, mods);
    cx.simulate_mouse_move(end, MouseButton::Left, mods);
    cx.simulate_mouse_up(end, MouseButton::Left, mods);
    cx.update(|window, cx| {
        let view = view.read(cx);
        assert_eq!(
            view.group.read(cx).open().map(|open| open.side),
            Some(SwipeSide::Start)
        );
        view.row.focus.clone().focus(window, cx);
    });
    cx.simulate_keystrokes("escape right");
    cx.update(|window, cx| assert!(view.read(cx).row.start.buttons[0].is_focused(window)));
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        let view = view.read(cx);
        assert!(view.group.read(cx).open().is_none());
        assert!(view.row.focus.is_focused(window));
    });
}

struct PanelView {
    panel: Entity<PanelBinding>,
    _observe: Subscription,
}

impl Render for PanelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(
            self.panel
                .read(cx)
                .element("panel", div().h(px(80.0)).child("Panel"), cx),
        )
    }
}

#[gpui::test]
fn panel_reverses_live_exit_and_only_finishes_current_transition(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let settled = log.clone();
    let exited = log.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let panel = bind_panel(
            true,
            PanelOptions {
                on_settled: Some(Rc::new(move |open, _, _| settled.borrow_mut().push(open))),
                on_exited: Some(Rc::new(move |_, _| exited.borrow_mut().push(false))),
                ..Default::default()
            },
            cx,
        );
        let observe = cx.observe(&panel, |_, _, cx| cx.notify());
        PanelView {
            panel,
            _observe: observe,
        }
    });
    let phase = |cx: &App| view.read(cx).panel.read(cx).phase(cx);
    let change = |open, window: &mut Window, cx: &mut App| {
        view.read(cx).panel.clone().update(cx, |panel, cx| {
            panel.set_open(open, PanelOpening::Animate, window, cx);
        });
    };
    assert!(log.borrow().is_empty());
    cx.update(|window, cx| change(false, window, cx));
    cx.update(|_, cx| assert_eq!(phase(cx), PresencePhase::Exiting));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(80));
    while clock.tick() {}
    cx.update(|window, cx| change(true, window, cx));
    cx.update(|_, cx| assert_eq!(phase(cx), PresencePhase::Entering));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(180));
    while clock.tick() {}
    cx.update(|_, cx| assert_eq!(phase(cx), PresencePhase::Shown));
    assert_eq!(*log.borrow(), [true]);
}

#[gpui::test]
fn panel_instant_close_settles_and_animated_exit_completes_once(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let settled = log.clone();
    let exited = log.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let panel = bind_panel(
            true,
            PanelOptions {
                on_settled: Some(Rc::new(move |open, _, _| {
                    settled
                        .borrow_mut()
                        .push(if open { "opened" } else { "closed" });
                })),
                on_exited: Some(Rc::new(move |_, _| exited.borrow_mut().push("exited"))),
                ..Default::default()
            },
            cx,
        );
        let observe = cx.observe(&panel, |_, _, cx| cx.notify());
        PanelView {
            panel,
            _observe: observe,
        }
    });
    crate::testing::settle(cx);
    let panel = view.read_with(cx, |view, _| view.panel.clone());
    let change = |open, how, window: &mut Window, cx: &mut App| {
        panel.update(cx, |panel, cx| panel.set_open(open, how, window, cx));
    };
    cx.update(|window, cx| {
        assert_eq!(panel.read(cx).size().unwrap().height, px(80.));
        assert!(log.borrow().is_empty());
        change(false, PanelOpening::Instant, window, cx);
        assert_eq!(panel.read(cx).phase(cx), PresencePhase::Hidden);
    });
    assert_eq!(*log.borrow(), ["closed"]);
    cx.update(|window, cx| change(true, PanelOpening::Instant, window, cx));
    cx.update(|window, cx| change(false, PanelOpening::Animate, window, cx));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(179));
    while clock.tick() {}
    cx.update(|_, cx| {
        let panel = panel.read(cx);
        assert!(panel.is_exiting(cx));
        assert!(panel.element("panel", div(), cx).is_some());
    });
    assert_eq!(*log.borrow(), ["closed", "opened"]);
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    cx.update(|_, cx| {
        let panel = panel.read(cx);
        assert_eq!(panel.phase(cx), PresencePhase::Hidden);
        assert!(panel.element("panel", div(), cx).is_none());
    });
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*log.borrow(), ["closed", "opened", "exited", "closed"]);
}

#[gpui::test]
fn initially_hidden_panel_opens_and_closes_in_one_update(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (_, cx) = cx.add_window_view(move |_, _| EmptyView);
    let settled = Rc::new(RefCell::new(Vec::new()));
    let captured = settled.clone();
    let panel = cx.update(|window, cx| {
        let panel = bind_panel(
            false,
            PanelOptions {
                on_settled: Some(Rc::new(move |open, _, _| captured.borrow_mut().push(open))),
                ..Default::default()
            },
            cx,
        );
        panel.update(cx, |panel, cx| {
            assert!(panel.element("panel", div(), cx).is_none());
            panel.set_open(true, PanelOpening::Animate, window, cx);
            assert!(panel.element("panel", div(), cx).is_some());
            panel.set_open(false, PanelOpening::Animate, window, cx);
            assert!(panel.element("panel", div(), cx).is_none());
        });
        panel
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    cx.update(|_, cx| assert_eq!(panel.read(cx).phase(cx), PresencePhase::Hidden));
    assert_eq!(*settled.borrow(), [false]);
}

#[gpui::test]
fn panel_reversal_uses_updated_duration_for_only_the_remaining_distance(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    let completions = Rc::new(RefCell::new(Vec::new()));
    let captured = completions.clone();
    let panel = cx.update(|window, cx| {
        let panel = bind_panel(
            false,
            PanelOptions {
                motion: PresenceMotion {
                    duration: Duration::from_millis(200),
                    easing: |t| t,
                },
                on_settled: Some(Rc::new(move |open, _, _| captured.borrow_mut().push(open))),
                ..Default::default()
            },
            cx,
        );
        panel.update(cx, |panel, cx| {
            panel.set_open(true, PanelOpening::Animate, window, cx);
        });
        panel
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(100));
    while clock.tick() {}
    cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_motion(PresenceMotion {
                duration: Duration::from_millis(100),
                easing: |t| t,
            });
            panel.set_open(false, PanelOpening::Animate, window, cx);
        });
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(49));
    while clock.tick() {}
    cx.update(|_, cx| assert!(panel.read(cx).is_exiting(cx)));
    assert!(completions.borrow().is_empty());
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    cx.update(|_, cx| assert_eq!(panel.read(cx).phase(cx), PresencePhase::Hidden));
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*completions.borrow(), [false]);
}

#[gpui::test]
fn a_reduced_motion_panel_can_reopen_from_its_exit_callback(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    let panel_slot = Rc::new(RefCell::new(None::<gpui::WeakEntity<PanelBinding>>));
    let reopening = panel_slot.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let exited = log.clone();
    let settled = log.clone();
    let panel = cx.update(|window, cx| {
        let panel = bind_panel(
            true,
            PanelOptions {
                on_exited: Some(Rc::new(move |window, cx| {
                    exited.borrow_mut().push("exited");
                    reopening
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .update(cx, |panel, cx| {
                            panel.set_open(true, PanelOpening::Animate, window, cx);
                        })
                        .unwrap();
                })),
                on_settled: Some(Rc::new(move |open, _, _| {
                    settled
                        .borrow_mut()
                        .push(if open { "opened" } else { "closed" });
                })),
                ..Default::default()
            },
            cx,
        );
        *panel_slot.borrow_mut() = Some(panel.downgrade());
        panel.update(cx, |panel, cx| {
            panel.set_open(false, PanelOpening::Animate, window, cx);
            assert_eq!(panel.phase(cx), PresencePhase::Hidden);
        });
        panel
    });
    crate::testing::settle(cx);
    cx.update(|_, cx| assert_eq!(panel.read(cx).phase(cx), PresencePhase::Shown));
    assert_eq!(*log.borrow(), ["exited", "opened"]);
}

#[gpui::test]
fn immediate_exit_only_completes_if_it_is_still_current(cx: &mut TestAppContext) {
    let completions = Rc::new(RefCell::new(Vec::new()));
    let log = completions.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let panel = bind_panel(
            true,
            PanelOptions {
                on_settled: Some(Rc::new(move |open, _, _| log.borrow_mut().push(open))),
                ..Default::default()
            },
            cx,
        );
        let observe = cx.observe(&panel, |_, _, cx| cx.notify());
        PanelView {
            panel,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        let panel = view.read(cx).panel.clone();
        panel.update(cx, |panel, cx| {
            panel.set_open(false, PanelOpening::Instant, window, cx);
            panel.set_open(true, PanelOpening::Instant, window, cx);
        });
    });
    assert_eq!(*completions.borrow(), [true]);
    cx.update(|window, cx| {
        let panel = view.read(cx).panel.clone();
        panel.update(cx, |panel, cx| {
            panel.set_open(false, PanelOpening::Instant, window, cx);
            assert_eq!(panel.phase(cx), PresencePhase::Hidden);
        });
    });
    assert_eq!(*completions.borrow(), [true, false]);
}

fn touch(id: u64, phase: TouchPhase, x: f32, y: f32, window: &mut Window, cx: &mut App) {
    window.dispatch_event(
        TouchEvent {
            id: TouchId(id),
            phase,
            position: point(px(x), px(y)),
            ..Default::default()
        }
        .to_platform_input(),
        cx,
    );
}

fn swipe_view(cx: &mut TestAppContext) -> (Entity<SwipeView>, &mut gpui::VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let group = create_swipe_actions(SwipeActionsOptions::default(), window, cx);
        let observe = cx.observe(&group, |_, _, cx| cx.notify());
        SwipeView {
            group,
            row: SwipeRow {
                key: "row".into(),
                rtl: false,
                focus: cx.focus_handle(),
                start: SwipeStrip {
                    width: px(80.0),
                    buttons: vec![cx.focus_handle()],
                },
                end: Default::default(),
            },
            _observe: observe,
        }
    })
}

#[gpui::test]
fn touch_swipe_release_uses_recent_movement_and_the_reveal_threshold(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (view, cx) = swipe_view(cx);

    for (id, wait, opened) in [(1, 60, false), (2, 20, true)] {
        cx.update(|window, cx| {
            touch(id, TouchPhase::Started, 20.0, 20.0, window, cx);
            touch(id, TouchPhase::Moved, 40.0, 20.0, window, cx);
            let view = view.read(cx);
            assert_eq!(view.group.read(cx).offset(&view.row), 20.0, "touch {id}");
        });
        clock.advance_clock(Duration::from_millis(10));
        cx.update(|window, cx| {
            touch(id, TouchPhase::Moved, 50.0, 20.0, window, cx);
            let view = view.read(cx);
            assert_eq!(view.group.read(cx).offset(&view.row), 30.0);
        });
        clock.advance_clock(Duration::from_millis(wait));
        cx.update(|window, cx| {
            touch(id, TouchPhase::Ended, 50.0, 20.0, window, cx);
            let view = view.read(cx);
            let group = view.group.read(cx);
            assert!(group.draft().is_none());
            assert_eq!(
                group.open().map(|open| open.side),
                opened.then_some(SwipeSide::Start)
            );
            assert_eq!(group.offset(&view.row), if opened { 80.0 } else { 0.0 });
        });
    }

    cx.update(|window, cx| {
        touch(3, TouchPhase::Started, 200.0, 20.0, window, cx);
        touch(3, TouchPhase::Moved, 188.0, 20.0, window, cx);
        let view = view.read(cx);
        assert_eq!(view.group.read(cx).offset(&view.row), 68.0);
    });
    clock.advance_clock(Duration::from_millis(10));
    cx.update(|window, cx| {
        touch(3, TouchPhase::Moved, 178.0, 20.0, window, cx);
        let view = view.read(cx);
        assert_eq!(view.group.read(cx).offset(&view.row), 58.0);
    });
    clock.advance_clock(Duration::from_millis(20));
    cx.update(|window, cx| {
        touch(3, TouchPhase::Ended, 178.0, 20.0, window, cx);
        let view = view.read(cx);
        let group = view.group.read(cx);
        assert!(group.draft().is_none());
        assert!(group.open().is_none());
        assert_eq!(group.offset(&view.row), 0.0);
    });
}

#[gpui::test]
fn an_unmounted_swipe_clears_the_owners_draft_and_ignores_later_input(cx: &mut TestAppContext) {
    let drafts = Rc::new(RefCell::new(Vec::new()));
    let log = drafts.clone();
    let (view, cx) = cx.add_window_view(|window, cx| {
        let group = create_swipe_actions(
            SwipeActionsOptions {
                draft: Some(record_draft::<SwipeDraft>(move |draft| {
                    log.borrow_mut().push(draft.cloned())
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&group, |_, _, cx| cx.notify());
        SwipeView {
            group,
            row: SwipeRow {
                key: "row".into(),
                rtl: false,
                focus: cx.focus_handle(),
                start: SwipeStrip {
                    width: px(80.),
                    buttons: vec![cx.focus_handle()],
                },
                end: Default::default(),
            },
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        touch(1, TouchPhase::Started, 20., 20., window, cx);
        touch(1, TouchPhase::Moved, 60., 20., window, cx);
        let mut other = view.read(cx).row.clone();
        other.key = "other".into();
        view.read(cx).group.clone().update(cx, |group, cx| {
            group.pointerdown(
                &other,
                240.,
                &crate::kernel::InputEvent::Scroll(gpui::ScrollEvent {
                    position: point(px(20.), px(75.)),
                    source: gpui::ScrollSource::Touch,
                    touch_phase: TouchPhase::Started,
                    ..Default::default()
                }),
                cx,
            );
        });
        touch(1, TouchPhase::Moved, 70., 20., window, cx);
        let draft = drafts.borrow();
        let draft = draft.last().unwrap().as_ref().unwrap();
        assert_eq!(draft.key, "row");
        assert_eq!(draft.x, 50.);
    });
    cx.update(|window, cx| {
        let replacement = create_swipe_actions(Default::default(), window, cx);
        view.update(cx, |view, cx| {
            view.group = replacement;
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert_eq!(drafts.borrow().last(), Some(&None));
    let count = drafts.borrow().len();
    cx.update(|window, cx| touch(1, TouchPhase::Moved, 90., 20., window, cx));
    assert_eq!(drafts.borrow().len(), count);
}

#[gpui::test]
fn removing_a_swiped_row_frees_the_group_for_its_replacement(cx: &mut TestAppContext) {
    let (view, cx) = swipe_view(cx);
    let group = view.read_with(cx, |view, _| view.group.clone());
    let start = point(px(10.), px(20.));
    let end = point(px(35.), px(20.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    group.read_with(cx, |group, _| assert_eq!(group.draft().unwrap().key, "row"));
    view.update(cx, |view, cx| {
        view.row.key = "replacement".into();
        view.row.focus = cx.focus_handle();
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    group.read_with(cx, |group, _| assert!(group.draft().is_none()));
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    group.read_with(cx, |group, _| {
        assert_eq!(group.draft().unwrap().key, "replacement")
    });
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn swipe_window_blur_settles_the_last_offset_without_flicking(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (view, original) = swipe_view(cx);
    original.update(|window, _| window.activate_window());
    original.run_until_parked();
    original.simulate_mouse_down(
        point(px(10.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    original.simulate_mouse_move(
        point(px(65.), px(20.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    let group = view.read_with(original, |view, _| view.group.clone());
    assert!(group.read_with(original, |group, _| group.draft().is_some()));
    let (_, other) = cx.add_window_view(|_, _| EmptyView);
    other.update(|window, _| window.activate_window());
    while clock.tick() {}
    group.read_with(cx, |group, _| {
        assert!(group.draft().is_none());
        assert_eq!(group.open().unwrap().side, SwipeSide::Start);
    });
}

#[gpui::test]
fn recognized_touch_taps_close_swipe_content_and_outside_but_leave_actions_alone(
    cx: &mut TestAppContext,
) {
    let (view, cx) = swipe_view(cx);
    // Open without a fling. GPUI reserves the first touch during momentum for stopping it.
    for (id, x, open) in [(1, 20., true), (2, 130., false), (3, 300., false)] {
        cx.update(|window, cx| {
            let SwipeView { group, row, .. } = view.read(cx);
            let row = row.clone();
            group.clone().update(cx, |group, cx| {
                assert!(group.show(&row, SwipeSide::Start, false, window, cx));
            });
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            touch(id, TouchPhase::Started, x, 20., window, cx);
            touch(id, TouchPhase::Ended, x, 20., window, cx);
            assert_eq!(view.read(cx).group.read(cx).open().is_some(), open, "x={x}");
        });
    }
}

#[gpui::test]
fn touch_pan_opens_only_on_horizontal_movement(cx: &mut TestAppContext) {
    let (view, cx) = swipe_view(cx);
    cx.update(|window, cx| {
        touch(1, TouchPhase::Started, 20.0, 20.0, window, cx);
        touch(1, TouchPhase::Moved, 22.0, 75.0, window, cx);
        touch(1, TouchPhase::Ended, 22.0, 75.0, window, cx);
        assert!(view.read(cx).group.read(cx).open().is_none());

        touch(2, TouchPhase::Started, 20.0, 20.0, window, cx);
        touch(2, TouchPhase::Moved, 75.0, 22.0, window, cx);
        touch(2, TouchPhase::Ended, 75.0, 22.0, window, cx);
        assert_eq!(
            view.read(cx).group.read(cx).open().map(|open| open.side),
            Some(SwipeSide::Start)
        );
    });
}

#[gpui::test]
fn touch_tap_steps_on_release_and_native_long_press_repeats(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let counts = log.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, _, _| {
                    let input = details;
                    let count = details.count;

                    counts
                        .borrow_mut()
                        .push((matches!(input.event, PressEvent::Touch(_)), count));
                    true
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| touch(1, TouchPhase::Started, 20.0, 20.0, window, cx));
    assert!(log.borrow().is_empty());
    cx.update(|window, cx| touch(1, TouchPhase::Ended, 20.0, 20.0, window, cx));
    assert_eq!(*log.borrow(), [(false, 1)]);

    cx.update(|window, cx| touch(2, TouchPhase::Started, 20.0, 20.0, window, cx));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(500));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    cx.update(|window, cx| touch(2, TouchPhase::Ended, 20.0, 20.0, window, cx));
    assert_eq!(*log.borrow(), [(false, 1), (true, 1), (true, 2)]);
}

fn key(window: &mut Window, cx: &mut App, name: &'static str, down: bool, held: bool) {
    let keystroke = gpui::Keystroke::parse(name).unwrap();
    if down {
        window.dispatch_event(
            gpui::KeyDownEvent {
                keystroke,
                is_held: held,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
    } else {
        window.dispatch_event(gpui::KeyUpEvent { keystroke }.to_platform_input(), cx);
    }
}

#[gpui::test]
fn hold_escape_ends_the_press_and_swallows_its_key_release_and_repeats(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    gpui::actions!(motion_tests, [ParentEscape]);

    struct Parent {
        binding: Entity<PressBinding>,
        parent_escape: Rc<std::cell::Cell<usize>>,
        _observe: Subscription,
    }

    impl Render for Parent {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let escape = self.parent_escape.clone();
            div()
                .on_action(move |_: &ParentEscape, _, _| escape.set(escape.get() + 1))
                .child(PressBinding::element(
                    &self.binding,
                    "hold",
                    div().w(px(120.0)).h(px(50.0)),
                    cx,
                ))
        }
    }

    let log = Rc::new(RefCell::new(Vec::new()));
    let ends = log.clone();
    let clicks = log.clone();
    let parent_escape = Rc::new(std::cell::Cell::new(0));
    let escaped = parent_escape.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                on_click: Some(Rc::new(move |_, _| clicks.borrow_mut().push("click"))),
                on_end: Some(Rc::new(move |end, _, _| {
                    ends.borrow_mut()
                        .push(if end.canceled { "cancel" } else { "end" });
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        Parent {
            binding,
            parent_escape: escaped,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        cx.bind_keys([gpui::KeyBinding::new("escape", ParentEscape, None)]);
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    for name in ["space", "enter"] {
        cx.update(|window, cx| {
            key(window, cx, name, true, false);
            key(window, cx, "escape", true, false);
            key(window, cx, name, true, true);
            key(window, cx, name, false, false);
        });
    }
    assert_eq!(*log.borrow(), ["cancel", "cancel"]);
    assert_eq!(parent_escape.get(), 0);
    cx.update(|window, cx| {
        key(window, cx, "enter", true, false);
        for _ in 0..3 {
            key(window, cx, "enter", true, true);
        }
        key(window, cx, "enter", false, false);
    });
    assert_eq!(*log.borrow(), ["cancel", "cancel", "end", "click"]);
    let inside = point(px(20.0), px(20.0));
    let modifiers = Modifiers::default();
    cx.simulate_mouse_move(inside, None, modifiers);
    for held in [false, true] {
        cx.simulate_mouse_down(inside, MouseButton::Left, modifiers);
        if held {
            while clock.tick() {}
            clock.advance_clock(Duration::from_millis(500));
            while clock.tick() {}
            cx.update(|_, cx| assert!(view.read(cx).binding.read(cx).held()));
        }
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(inside, MouseButton::Left, modifiers);
    }
    assert_eq!(
        *log.borrow(),
        ["cancel", "cancel", "end", "click", "cancel", "cancel"]
    );
    assert_eq!(parent_escape.get(), 0);
    cx.simulate_keystrokes("escape");
    assert_eq!(parent_escape.get(), 1);
}

#[gpui::test]
fn hold_tracks_held_pointer_motion_but_stops_on_blur_and_clear(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let holds = steps.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let ends = log.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(100),
                repeat: Some(Duration::from_millis(10)),
                on_hold: Some(Rc::new(move |_, count, _, _| {
                    holds.borrow_mut().push(count);
                    count < 2
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    ends.borrow_mut().push((
                        end.held,
                        end.canceled,
                        matches!(end.event, HoldEnd::Blur),
                    ));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let inside = point(px(20.0), px(20.0));
    let outside = point(px(200.0), px(20.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.update(|_, cx| {
        assert!(view.read(cx).binding.read(cx).holding());
        assert!(!view.read(cx).binding.read(cx).held());
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(100));
    while clock.tick() {}
    cx.simulate_mouse_move(outside, MouseButton::Left, mods);
    clock.advance_clock(Duration::from_millis(10));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(50));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2]);
    cx.update(|window, cx| window.blur(cx));
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    assert_eq!(*log.borrow(), [(true, true, true)]);

    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.update(|_, cx| {
        let binding = view.read(cx).binding.clone();
        binding.update(cx, |binding, cx| binding.clear(cx));
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    assert_eq!(*steps.borrow(), [1, 2]);
    assert_eq!(*log.borrow(), [(true, true, true)]);
}

#[gpui::test]
fn repeat_keyboard_timing_and_release_count_use_native_events(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let counts = steps.clone();
    let endings = Rc::new(RefCell::new(Vec::new()));
    let ends = endings.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, _, _| {
                    let count = details.count;

                    counts.borrow_mut().push(count);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| ends.borrow_mut().push(end.count))),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    cx.update(|window, cx| {
        key(window, cx, "space", true, false);
        key(window, cx, "space", true, true);
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(399));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1]);
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2]);
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2, 3]);
    cx.update(|window, cx| key(window, cx, "space", false, false));
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2, 3]);
    assert_eq!(*endings.borrow(), [3]);
}

#[gpui::test]
fn repeat_ends_when_the_first_step_moves_focus_for_mouse_or_key(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let events = log.clone();
    let ends = log.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, window, cx| {
                    let count = details.count;

                    events.borrow_mut().push(count);
                    window.blur(cx);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    assert!(matches!(end.event, HoldEnd::Blur));
                    assert!(end.canceled);
                    ends.borrow_mut().push(end.count + 10);
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let inside = point(px(20.0), px(20.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.simulate_keystrokes("enter");
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*log.borrow(), [1, 11, 1, 11]);
    cx.update(|_, cx| assert!(!view.read(cx).binding.read(cx).holding()));
}

#[gpui::test]
fn repeat_touch_tap_requires_both_ends_inside_and_scrolling_never_steps(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let count = log.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, _, _| {
                    let n = details.count;

                    count.borrow_mut().push(n);
                    true
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| touch(4, TouchPhase::Started, 20.0, 20.0, window, cx));
    assert!(log.borrow().is_empty());
    cx.update(|window, cx| touch(4, TouchPhase::Ended, 20.0, 20.0, window, cx));
    assert_eq!(*log.borrow(), [1]);
    cx.update(|window, cx| {
        touch(1, TouchPhase::Started, 20.0, 49.0, window, cx);
        touch(1, TouchPhase::Ended, 20.0, 51.0, window, cx);
        touch(2, TouchPhase::Started, 20.0, 51.0, window, cx);
        touch(2, TouchPhase::Ended, 20.0, 49.0, window, cx);
        touch(3, TouchPhase::Started, 20.0, 20.0, window, cx);
        touch(3, TouchPhase::Moved, 20.0, 40.0, window, cx);
        touch(3, TouchPhase::Ended, 20.0, 45.0, window, cx);
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*log.borrow(), [1]);
}

#[gpui::test]
fn animate_in_starts_at_zero_and_same_task_stop_suppresses_completion(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let clock = cx.background_executor.clone();
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    let completions = Rc::new(Cell::new(0));
    let done = completions.clone();
    let _presence = cx.update(|window, cx| {
        let presence = cx.new(|_| Presence::new(true));
        animate_in(
            &presence,
            PresenceMotion::default(),
            Some(Box::new(move |_, _| done.set(done.get() + 1))),
            window,
            cx,
        );
        assert_eq!(presence.read(cx).phase(), PresencePhase::Entering);
        assert_eq!(presence.read(cx).progress(cx), 0.0);
        presence.update(cx, |presence, cx| presence.finish(cx));
        assert_eq!(presence.read(cx).phase(), PresencePhase::Shown);
        presence
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(completions.get(), 0);
}

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui::test]
fn repeat_refusal_disabled_and_cleanup_stop_native_pointer_and_key_steps(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let clock = cx.background_executor.clone();
    let disabled = Rc::new(Cell::new(false));
    let refused = Rc::new(Cell::new(true));
    let steps = Rc::new(Cell::new(0));
    let ends = Rc::new(Cell::new(0));
    let check_disabled = disabled.clone();
    let check_refused = refused.clone();
    let count = steps.clone();
    let ended = ends.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                disabled: Some(Rc::new(move |_| check_disabled.get())),
                on_press: Some(Rc::new(move |_, _, _| !check_refused.get())),
                on_step: Some(Rc::new(move |_, _, _| {
                    count.set(count.get() + 1);
                    true
                })),
                on_end: Some(Rc::new(move |_, _, _| ended.set(ended.get() + 1))),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let inside = point(px(20.0), px(20.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.simulate_keystrokes("enter space");
    assert_eq!(steps.get(), 0);
    assert_eq!(ends.get(), 0);

    refused.set(false);
    disabled.set(true);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    cx.update(|window, cx| {
        touch(1, TouchPhase::Started, 20.0, 20.0, window, cx);
        touch(1, TouchPhase::Ended, 20.0, 20.0, window, cx);
        let binding = view.read(cx).binding.clone();
        binding.update(cx, |binding, cx| binding.activate(window, cx));
    });
    assert_eq!(steps.get(), 0);

    disabled.set(false);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    assert_eq!(steps.get(), 1);
    cx.update(|_, cx| {
        let binding = view.read(cx).binding.clone();
        binding.update(cx, |binding, cx| binding.clear(cx));
        assert!(!binding.read(cx).holding());
    });
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    assert_eq!(steps.get(), 1);
    assert_eq!(ends.get(), 0);

    cx.update(|window, cx| {
        let binding = view.read(cx).binding.clone();
        binding.update(cx, |binding, cx| binding.activate(window, cx));
    });
    assert_eq!(steps.get(), 2);
    assert_eq!(ends.get(), 1);
}

#[gpui::test]
fn hold_ignores_prevented_keys_and_releases_after_missing_mouse_up(cx: &mut TestAppContext) {
    use std::cell::Cell;
    struct Parent {
        binding: Entity<PressBinding>,
        _observe: Subscription,
    }
    impl Render for Parent {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .capture_key_down(|event, window, _| {
                    if event.keystroke.key == "enter" {
                        window.prevent_default();
                    }
                })
                .child(PressBinding::element(
                    &self.binding,
                    "hold",
                    div().w(px(120.0)).h(px(50.0)),
                    cx,
                ))
        }
    }
    let calls = Rc::new(Cell::new(0));
    let starts = calls.clone();
    let endings = Rc::new(RefCell::new(Vec::new()));
    let ends = endings.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                on_press: Some(Rc::new(move |_, _, _| {
                    starts.set(starts.get() + 1);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    ends.borrow_mut()
                        .push((matches!(end.event, HoldEnd::MouseMove(_)), end.canceled));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        Parent {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(calls.get(), 0);
    let inside = point(px(20.0), px(20.0));
    let outside = point(px(20.0), px(60.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Right, mods);
    cx.simulate_mouse_up(inside, MouseButton::Right, mods);
    assert_eq!(calls.get(), 0);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    cx.simulate_mouse_move(outside, None, mods);
    assert_eq!(calls.get(), 1);
    assert_eq!(*endings.borrow(), [(true, false)]);
}

#[gpui::test]
fn hold_cancels_a_key_press_when_its_window_deactivates(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let ends = Rc::new(RefCell::new(Vec::new()));
    let log = ends.clone();
    let (view, original) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                on_hold: Some(Rc::new(|_, _, _, _| {
                    panic!("deactivated press reached its timer")
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    log.borrow_mut()
                        .push((end.canceled, matches!(end.event, HoldEnd::Blur)));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    original.update(|window, cx| {
        window.activate_window();
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx);
    });
    while clock.tick() {}
    original.update(|window, cx| {
        assert!(window.is_window_active());
        key(window, cx, "space", true, false);
    });
    let (_, other) = cx.add_window_view(|_, _| EmptyView);
    other.update(|window, _| window.activate_window());
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*ends.borrow(), [(true, true)]);
}

#[gpui::test]
fn animate_in_keeps_a_live_enter_and_exit_uses_its_same_task_start(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    let presence = cx.update(|window, cx| {
        let presence = cx.new(|_| Presence::new(false));
        animate_in(
            &presence,
            PresenceMotion::default(),
            Some(Box::new(|_, _| panic!("replaced enter completed"))),
            window,
            cx,
        );
        presence
    });
    let completed = Rc::new(std::cell::Cell::new(0));
    let done = completed.clone();
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(90));
    while clock.tick() {}
    cx.update(|window, cx| {
        assert!((presence.read(cx).progress(cx) - 0.5).abs() < 0.00001);
        animate_in(
            &presence,
            PresenceMotion {
                duration: Duration::from_secs(10),
                easing: |x| x,
            },
            Some(Box::new(move |_, _| done.set(done.get() + 1))),
            window,
            cx,
        );
    });
    clock.advance_clock(Duration::from_millis(45));
    while clock.tick() {}
    cx.update(|_, cx| assert!((presence.read(cx).progress(cx) - 0.84375).abs() < 0.00001));
    clock.advance_clock(Duration::from_millis(45));
    while clock.tick() {}
    assert_eq!(completed.get(), 1);

    cx.update(|window, cx| {
        animate_in(
            &presence,
            PresenceMotion::default(),
            Some(Box::new(|_, _| panic!("exiting enter completed"))),
            window,
            cx,
        );
        assert_eq!(presence.read(cx).progress(cx), 0.0);
        animate_out(&presence, PresenceMotion::default(), None, window, cx);
        assert_eq!(presence.read(cx).phase(), PresencePhase::Hidden);
    });
}

#[gpui::test]
fn native_touch_hold_uses_elapsed_contact_time_and_cancels_its_timer(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let holds = log.clone();
    let ends = log.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(650),
                repeat: Some(Duration::from_millis(60)),
                on_hold: Some(Rc::new(move |input, count, _, _| {
                    assert!(matches!(input.event, PressEvent::Touch(_)));
                    holds.borrow_mut().push(count);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    assert!(end.canceled);
                    assert!(matches!(end.event, HoldEnd::Touch(_)));
                    ends.borrow_mut().push(0);
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| touch(1, TouchPhase::Started, 20.0, 20.0, window, cx));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(550));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(99));
    while clock.tick() {}
    assert!(log.borrow().is_empty());
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    assert_eq!(*log.borrow(), [1]);
    cx.update(|window, cx| touch(1, TouchPhase::Cancelled, 20.0, 20.0, window, cx));
    clock.advance_clock(Duration::from_millis(180));
    while clock.tick() {}
    assert_eq!(*log.borrow(), [1, 0]);
}

#[gpui::test]
fn repeat_mouse_default_delay_interval_and_release_count(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let counts = steps.clone();
    let endings = Rc::new(RefCell::new(Vec::new()));
    let ends = endings.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |details, _, _| {
                    let input = details;
                    let count = details.count;

                    assert!(matches!(input.event, PressEvent::Mouse(_)));
                    counts.borrow_mut().push(count);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| ends.borrow_mut().push(end.count))),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let inside = point(px(20.0), px(20.0));
    let mods = Modifiers::default();
    cx.simulate_mouse_move(inside, None, mods);
    cx.simulate_mouse_down(inside, MouseButton::Left, mods);
    assert_eq!(*steps.borrow(), [1]);
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(399));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1]);
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2]);
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2, 3]);
    cx.simulate_mouse_up(inside, MouseButton::Left, mods);
    clock.advance_clock(Duration::from_millis(60));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 2, 3]);
    assert_eq!(*endings.borrow(), [3]);
}

#[gpui::test]
fn hold_keyboard_release_after_delay_never_clicks_and_blurring_step_stops_repeats(
    cx: &mut TestAppContext,
) {
    use std::cell::Cell;
    let clock = cx.background_executor.clone();
    let disabled = Rc::new(Cell::new(false));
    let check_disabled = disabled.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let counts = steps.clone();
    let endings = Rc::new(RefCell::new(Vec::new()));
    let ends = endings.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(100),
                repeat: Some(Duration::from_millis(10)),
                disabled: Some(Rc::new(move |_| check_disabled.get())),
                on_hold: Some(Rc::new(move |input, count, window, cx| {
                    assert!(matches!(input.event, PressEvent::Keyboard(_)));
                    counts.borrow_mut().push(count);
                    if count == 2 {
                        window.blur(cx);
                    }
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    ends.borrow_mut().push((end.held, end.canceled))
                })),
                on_click: Some(Rc::new(|_, _| panic!("held or disabled key clicked"))),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.update(|window, cx| key(window, cx, "space", true, false));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(100));
    while clock.tick() {}
    cx.update(|window, cx| key(window, cx, "space", false, false));
    assert_eq!(*steps.borrow(), [1]);
    assert_eq!(*endings.borrow(), [(true, false)]);

    cx.update(|window, cx| key(window, cx, "space", true, false));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(100));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(10));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(50));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [1, 1, 2]);
    assert_eq!(*endings.borrow(), [(true, false), (true, true)]);

    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.update(|window, cx| key(window, cx, "space", true, false));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(100));
    while clock.tick() {}
    disabled.set(true);
    clock.advance_clock(Duration::from_millis(10));
    while clock.tick() {}
    cx.update(|window, cx| key(window, cx, "space", false, false));
    cx.simulate_keystrokes("space");
    assert_eq!(*steps.borrow(), [1, 1, 2, 1]);
    assert_eq!(
        *endings.borrow(),
        [(true, false), (true, true), (true, false)]
    );
}

#[gpui::test]
fn findable_panel_shows_again_before_the_next_render(cx: &mut TestAppContext) {
    let reveals = Rc::new(Cell::new(0));
    let reveal_count = reveals.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| {
        let panel = bind_panel(
            true,
            PanelOptions {
                on_reveal: Some(Rc::new(move |_, _| {
                    reveal_count.set(reveal_count.get() + 1)
                })),
                ..Default::default()
            },
            cx,
        );
        let observe = PanelBinding::subscribe(&panel, |_, _| {}, cx);
        PanelView {
            panel,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        let panel = view.read(cx).panel.clone();
        panel.update(cx, |panel, cx| {
            assert!(panel.is_open(cx));
            assert_eq!(panel.opening(), PanelOpening::Mount);
            assert!(panel.is_findable());
            assert!(!supports_hidden_until_found());
            panel.set_open(false, PanelOpening::Instant, window, cx);
            assert_eq!(panel.phase(cx), PresencePhase::Hidden);
            assert!(panel.reveal(window, cx));
            panel.set_open(true, PanelOpening::Instant, window, cx);
            assert_eq!(panel.opening(), PanelOpening::Instant);
            assert_eq!(panel.phase(cx), PresencePhase::Shown);
            assert!(!panel.reveal(window, cx));
        });
    });
    assert_eq!(reveals.get(), 1);
}

#[gpui::test]
fn hold_ignores_refusal_and_secondary_pointer_and_reports_native_phase(cx: &mut TestAppContext) {
    use std::cell::Cell;
    let clock = cx.background_executor.clone();
    let refused = Rc::new(Cell::new(true));
    let presses = Rc::new(RefCell::new(Vec::new()));
    let held_events = Rc::new(Cell::new(0));
    let accept = refused.clone();
    let seen = presses.clone();
    let held = held_events.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                delay: Duration::from_millis(800),
                on_press: Some(Rc::new(move |details, _, _| {
                    seen.borrow_mut().push(details.input);
                    !accept.get()
                })),
                on_hold: Some(Rc::new(move |_, _, _, _| {
                    held.set(held.get() + 1);
                    true
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    let point = point(px(20.), px(20.));
    let phase = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let binding = view.read(cx).binding.read(cx);
            (binding.holding(), binding.held())
        })
    };

    cx.simulate_mouse_down(point, MouseButton::Right, Default::default());
    cx.simulate_mouse_up(point, MouseButton::Right, Default::default());
    assert!(presses.borrow().is_empty());
    cx.simulate_mouse_down(point, MouseButton::Left, Default::default());
    assert_eq!(phase(cx), (false, false));
    cx.simulate_mouse_up(point, MouseButton::Left, Default::default());
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(held_events.get(), 0);
    assert_eq!(*presses.borrow(), [HoldInput::Mouse]);

    refused.set(false);
    cx.simulate_mouse_down(point, MouseButton::Left, Default::default());
    assert_eq!(phase(cx), (true, false));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(799));
    while clock.tick() {}
    assert_eq!(phase(cx), (true, false));
    clock.advance_clock(Duration::from_millis(1));
    while clock.tick() {}
    assert_eq!(phase(cx), (true, true));
    cx.simulate_mouse_up(point, MouseButton::Left, Default::default());
    assert_eq!(phase(cx), (false, false));
    assert_eq!(held_events.get(), 1);
}

#[gpui::test]
fn native_touch_scroll_before_pickup_starts_no_hold(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let log = Rc::new(RefCell::new(Vec::new()));
    let presses = log.clone();
    let held = log.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_hold(
            BindHoldOptions {
                on_press: Some(Rc::new(move |_, _, _| {
                    presses.borrow_mut().push("start");
                    true
                })),
                on_hold: Some(Rc::new(move |_, _, _, _| {
                    held.borrow_mut().push("held");
                    true
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        touch(1, TouchPhase::Started, 20., 20., window, cx);
        touch(1, TouchPhase::Moved, 20., 55., window, cx);
        touch(1, TouchPhase::Ended, 20., 55., window, cx);
    });
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert!(log.borrow().is_empty());

    cx.update(|window, cx| {
        touch(2, TouchPhase::Started, 20., 80., window, cx);
        touch(3, TouchPhase::Started, 20., 20., window, cx);
    });
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    cx.update(|window, cx| {
        touch(3, TouchPhase::Ended, 20., 20., window, cx);
        touch(2, TouchPhase::Ended, 20., 80., window, cx);
    });
    assert!(log.borrow().is_empty());
}

#[gpui::test]
fn repeat_pointer_activation_prevented_by_capture_does_not_step(cx: &mut TestAppContext) {
    struct Parent {
        binding: Entity<PressBinding>,
        prevent: bool,
    }
    impl Render for Parent {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .when(self.prevent, |parent| {
                    parent.capture_any_mouse_down(|_, window, _| window.prevent_default())
                })
                .child(PressBinding::element(
                    &self.binding,
                    "repeat",
                    div().w(px(120.)).h(px(50.)).child("Repeat"),
                    cx,
                ))
        }
    }
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let endings = Rc::new(RefCell::new(Vec::new()));
    let captured_steps = steps.clone();
    let captured_endings = endings.clone();
    let (parent, cx) = cx.add_window_view(move |window, cx| Parent {
        binding: bind_repeat(
            BindRepeatOptions {
                on_step: Some(Rc::new(move |step, _, _| {
                    captured_steps.borrow_mut().push(step.count);
                    true
                })),
                on_end: Some(Rc::new(move |end, _, _| {
                    captured_endings.borrow_mut().push(end.count);
                })),
                ..Default::default()
            },
            window,
            cx,
        ),
        prevent: true,
    });
    crate::testing::settle(cx);
    let center = point(px(20.), px(20.));
    let modifiers = Modifiers::default();
    cx.simulate_mouse_down(center, MouseButton::Left, modifiers);
    while clock.tick() {}
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    cx.simulate_mouse_up(center, MouseButton::Left, modifiers);
    assert!(steps.borrow().is_empty());
    assert!(endings.borrow().is_empty());
    parent.update(cx, |parent, cx| {
        parent.prevent = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.simulate_click(center, modifiers);
    assert_eq!(*steps.borrow(), [1]);
    assert_eq!(*endings.borrow(), [1]);
}

#[gpui::test]
fn repeat_standalone_activation_steps_once_with_empty_keys(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let ends = Rc::new(RefCell::new(Vec::new()));
    let seen = steps.clone();
    let done = ends.clone();
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                keys: Vec::new(),
                on_step: Some(Rc::new(move |details, _, _| {
                    assert!(matches!(details.event, PressEvent::Click));
                    seen.borrow_mut().push((details.input, details.count));
                    true
                })),
                on_end: Some(Rc::new(move |details, _, _| {
                    assert!(matches!(details.event, HoldEnd::Click));
                    done.borrow_mut().push((details.input, details.count));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| {
        view.read(cx)
            .binding
            .read(cx)
            .focus_handle(cx)
            .focus(window, cx)
    });
    cx.simulate_keystrokes("enter space");
    assert!(steps.borrow().is_empty());
    cx.update(|window, cx| {
        let binding = view.read(cx).binding.clone();
        binding.update(cx, |binding, cx| binding.activate(window, cx));
    });
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [(HoldInput::Click, 1)]);
    assert_eq!(*ends.borrow(), [(HoldInput::Click, 1)]);
}

#[gpui::test]
fn repeat_touch_cancel_stops_after_the_first_contact_step(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let steps = Rc::new(RefCell::new(Vec::new()));
    let ends = Rc::new(RefCell::new(Vec::new()));
    let seen = steps.clone();
    let done = ends.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let binding = bind_repeat(
            BindRepeatOptions {
                repeat: Duration::from_millis(60),
                on_step: Some(Rc::new(move |details, _, _| {
                    seen.borrow_mut().push((details.input, details.count));
                    true
                })),
                on_end: Some(Rc::new(move |details, _, _| {
                    done.borrow_mut().push((details.canceled, details.count));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let observe = cx.observe(&binding, |_, _, cx| cx.notify());
        PressView {
            binding,
            _observe: observe,
        }
    });
    cx.update(|window, cx| touch(1, TouchPhase::Started, 20., 20., window, cx));
    while clock.tick() {}
    clock.advance_clock(Duration::from_millis(500));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [(HoldInput::Touch, 1)]);
    cx.update(|window, cx| touch(1, TouchPhase::Cancelled, 20., 20., window, cx));
    clock.advance_clock(Duration::from_secs(1));
    while clock.tick() {}
    assert_eq!(*steps.borrow(), [(HoldInput::Touch, 1)]);
    assert_eq!(*ends.borrow(), [(true, 1)]);
}

struct RemovablePress {
    binding: Entity<PressBinding>,
    visible: bool,
}

impl Render for RemovablePress {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(self.visible.then(|| {
            PressBinding::element(&self.binding, "repeat", div().w(px(100.)).h(px(40.)), cx)
        }))
    }
}

#[gpui::test]
fn repeat_first_step_can_remove_its_handle_without_late_end(cx: &mut TestAppContext) {
    for keyboard in [false, true] {
        let clock = cx.background_executor.clone();
        let steps = Rc::new(Cell::new(0));
        let ends = Rc::new(Cell::new(0));
        let stepped = steps.clone();
        let ended = ends.clone();
        let (view, visual) = cx.add_window_view(move |window, cx| {
            let owner = cx.weak_entity();
            let binding = bind_repeat(
                BindRepeatOptions {
                    on_step: Some(Rc::new(move |_, _, app| {
                        stepped.set(stepped.get() + 1);
                        let _ = owner.update(app, |view: &mut RemovablePress, cx| {
                            view.visible = false;
                            cx.notify();
                        });
                        true
                    })),
                    on_end: Some(Rc::new(move |_, _, _| ended.set(ended.get() + 1))),
                    ..Default::default()
                },
                window,
                cx,
            );
            RemovablePress {
                binding,
                visible: true,
            }
        });
        if keyboard {
            visual.update(|window, app| {
                view.read(app)
                    .binding
                    .read(app)
                    .focus_handle(app)
                    .focus(window, app)
            });
            visual.simulate_keystrokes("enter");
        } else {
            visual.simulate_mouse_down(
                point(px(20.), px(20.)),
                MouseButton::Left,
                Default::default(),
            );
        }
        assert_eq!(steps.get(), 1);
        visual.update(|window, app| window.simulate_next_frame(app));
        clock.advance_clock(Duration::from_secs(1));
        while clock.tick() {}
        assert_eq!(steps.get(), 1);
        assert_eq!(ends.get(), 0);
        assert!(!visual.update(|_, app| view.read(app).binding.read(app).holding()));
    }
}

#[gpui::test]
fn swipe_publishes_drafts_and_only_runs_enabled_full_swipes_on_release(cx: &mut TestAppContext) {
    let disabled = Rc::new(Cell::new(false));
    let hits = Rc::new(Cell::new(0));
    let live = Rc::new(Cell::new(None));
    let field = Rc::new(RefCell::new(None));
    let (view, cx) = cx.add_window_view(|w, cx| {
        let enabled = disabled.clone();
        let calls = hits.clone();
        let draft = live.clone();
        let group = create_swipe_actions(
            SwipeActionsOptions {
                disabled: Some(Rc::new(move |_, _| enabled.get())),
                on_full_swipe: Some(Rc::new(move |_, _, release, _, _| {
                    match calls.get() {
                        0 => assert!(matches!(release, SwipeRelease::Mouse(event) if event.position.x == px(205.))),
                        _ => assert!(matches!(release, SwipeRelease::MouseMove(event) if event.pressed_button.is_none())),
                    }
                    calls.set(calls.get() + 1);
                    true
                })),
                draft: Some(record_draft::<SwipeDraft>(move |d| {
                    draft.set(d.map(|d| d.full))
                })),
                key: Some(field.clone()),
                ..Default::default()
            },
            w,
            cx,
        );
        let observe = cx.observe(&group, |_, _, cx| cx.notify());
        SwipeView {
            group,
            row: SwipeRow {
                key: "row".into(),
                rtl: false,
                focus: cx.focus_handle(),
                start: SwipeStrip {
                    width: px(80.),
                    buttons: vec![cx.focus_handle()],
                },
                end: Default::default(),
            },
            _observe: observe,
        }
    });
    let press = |x| point(px(x), px(20.));
    for lock in [true, false] {
        cx.simulate_mouse_down(press(10.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(press(205.), MouseButton::Left, Modifiers::default());
        assert_eq!(live.get(), Some(true));
        assert_eq!(hits.get(), 0);
        disabled.set(lock);
        cx.simulate_mouse_up(press(205.), MouseButton::Left, Modifiers::default());
        assert_eq!(live.get(), None);
        assert!(field.borrow().is_none());
        assert_eq!(hits.get(), usize::from(!lock));
        disabled.set(false);
    }
    cx.simulate_mouse_down(press(10.), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(press(30.), MouseButton::Left, Modifiers::default());
    assert_eq!(live.get(), Some(false));
    cx.simulate_mouse_move(press(205.), MouseButton::Left, Modifiers::default());
    assert_eq!(live.get(), Some(false));
    cx.simulate_mouse_move(press(205.), None, Modifiers::default());
    assert_eq!(hits.get(), 2);
    assert_eq!(live.get(), None);
    cx.simulate_mouse_up(press(205.), MouseButton::Left, Modifiers::default());
    assert_eq!(hits.get(), 2);
    cx.update(|w, app| {
        let v = view.read(app);
        let group = v.group.clone();
        let row = v.row.clone();
        group.update(app, |g, cx| {
            assert!(g.show(&row, SwipeSide::Start, false, w, cx))
        });
    });
    assert_eq!(field.borrow().as_ref().unwrap().side, SwipeSide::Start);
    cx.simulate_mouse_down(
        point(px(10.), px(95.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(field.borrow().is_none());
}
