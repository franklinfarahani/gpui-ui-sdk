use super::*;
use crate::menu::{
    MenuContent, MenuContentProps, MenuContextTrigger, MenuContextTriggerProps, MenuController,
    MenuFinalFocus, MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::{Modifiers, TestAppContext, TouchEvent, TouchId, TouchPhase};

struct Fixture {
    menu: Entity<Menu>,
    controller: MenuController,
    first: bool,
    second: bool,
    second_disabled: bool,
    payload: &'static str,
    first_render: Rc<Cell<Option<bool>>>,
    child: FocusHandle,
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(px(120.)).child(self.menu.clone());
        for (id, expanded, shown, disabled) in [
            ("first", "first-open", self.first, false),
            ("second", "second-open", self.second, self.second_disabled),
        ] {
            if shown {
                let first_render = self.first_render.clone();
                let child = self.child.clone();
                row = row.child(
                    MenuContextTrigger::new(
                        MenuContextTriggerProps {
                            payload: Some(if id == "second" { self.payload } else { id }.into()),
                            disabled,
                        },
                        move |state| {
                            if first_render.get().is_none() {
                                first_render.set(Some(state.open));
                            }
                            assert_eq!(state.disabled, disabled);
                            div()
                                .size(px(80.))
                                .debug_selector(move || id.into())
                                .when(id == "second", |area| {
                                    area.child(
                                        div()
                                            .id("child")
                                            .absolute()
                                            .size(px(20.))
                                            .track_focus(&child),
                                    )
                                })
                                .when(state.open, |area| {
                                    area.child(
                                        div().size_full().debug_selector(move || expanded.into()),
                                    )
                                })
                        },
                    )
                    .bind(id, &self.controller, window, cx),
                );
            }
        }
        row
    }
}

fn external_areas(
    cx: &mut TestAppContext,
    controller: &MenuController,
    options: MenuOptions,
) -> Mounted<Fixture> {
    let mut view = mount(cx, |window, cx| Fixture {
        menu: cx.new(|cx| {
            Menu::from_options(
                "External context",
                MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    ..options
                },
                window,
                cx,
            )
            .external_triggers()
            .content(MenuContent::new(
                MenuContentProps {
                    final_focus: Some(MenuFinalFocus::Trigger),
                    ..Default::default()
                },
                |_| div().w(px(80.)),
            ))
        }),
        controller: controller.clone(),
        first: true,
        second: true,
        second_disabled: false,
        payload: "second",
        first_render: Default::default(),
        child: cx.focus_handle(),
    });
    view.context().simulate_accessibility_activation();
    view.context().update(|window, _| window.activate_window());
    view.settle();
    view
}

#[gpui::test]
fn detached_context_keys_use_the_focused_area_and_its_anchor(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let mut view = external_areas(cx, &controller, Default::default());
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    let first_focus = view.context().update(|window, cx| {
        let part = controller.trigger_element(cx).unwrap();
        assert_eq!(part.bounds.center(), first);
        controller.focus_trigger(window, cx);
        assert!(part.focus.is_focused(window));
        part.focus
    });
    view.settle();
    view.keys("shift-f10");
    view.settle();
    assert_eq!(view.part("first-open"), Some(first));
    assert_eq!(view.part("second-open"), None);
    assert_eq!(controller.get_payload(), Some("first".into()));
    assert_eq!(controller.anchor().unwrap().center(), first);
    view.keys("escape");
    view.settle();
    view.context().update(|window, cx| {
        assert!(first_focus.is_focused(window));
        window.focus_next(cx);
        assert!(!first_focus.is_focused(window));
    });
    view.settle();
    view.keys("contextmenu");
    view.settle();
    assert_eq!(view.part("first-open"), None);
    assert_eq!(view.part("second-open"), Some(second));
    assert_eq!(controller.get_payload(), Some("second".into()));
    let second_focus = view.read(|fixture, window, cx| {
        let part = controller.trigger_element(cx).unwrap();
        assert_eq!(part.bounds.center(), second);
        assert_eq!(controller.anchor(), Some(part.bounds));
        assert_eq!(fixture.menu.read(cx).highlighted().unwrap().value, "copy");
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
        part.focus
    });
    view.keys("escape");
    view.settle();
    view.read(|_, window, _| assert!(second_focus.is_focused(window)));
}

fn touch(view: &mut Mounted<Fixture>, phase: TouchPhase, position: Point<Pixels>) {
    view.context().simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position,
        ..Default::default()
    });
    view.context().run_until_parked();
}

fn advance(view: &mut Mounted<Fixture>, millis: u64) {
    view.context()
        .executor()
        .advance_clock(std::time::Duration::from_millis(millis));
    view.context().run_until_parked();
}

#[gpui::test]
fn detached_context_holds_preserve_origins_and_take_over_across_areas(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let mut view = external_areas(
        cx,
        &controller,
        MenuOptions {
            on_payload_change: Some(Rc::new({
                let payloads = payloads.clone();
                move |value, _| payloads.borrow_mut().push(value.cloned())
            })),
            ..Default::default()
        },
    );
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    let drift = first + point(px(3.), px(4.));
    touch(&mut view, TouchPhase::Started, first);
    touch(&mut view, TouchPhase::Moved, drift);
    advance(&mut view, 499);
    assert!(!controller.is_open());
    advance(&mut view, 1);
    touch(&mut view, TouchPhase::Ended, drift);
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, first);
    assert_eq!(controller.get_payload(), Some("first".into()));
    assert_eq!(view.part("first-open"), Some(first));
    assert_eq!(view.part("second-open"), None);
    touch(&mut view, TouchPhase::Started, second);
    advance(&mut view, 500);
    touch(&mut view, TouchPhase::Ended, second);
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, second);
    assert_eq!(controller.get_payload(), Some("second".into()));
    assert!(controller.is_open());
    assert_eq!(
        *payloads.borrow(),
        [Some("first".into()), Some("second".into())]
    );
    assert_eq!(view.part("first-open"), None);
    assert_eq!(view.part("second-open"), Some(second));
    view.read(|fixture, window, cx| {
        assert!(fixture.menu.read(cx).highlighted().is_none());
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
}

#[gpui::test]
fn detached_context_holds_respect_each_areas_disabled_state_and_escape(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let mut view = external_areas(cx, &controller, Default::default());
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    view.root().clone().update(view.context(), |fixture, cx| {
        fixture.second_disabled = true;
        cx.notify();
    });
    view.settle();
    touch(&mut view, TouchPhase::Started, second);
    advance(&mut view, 500);
    touch(&mut view, TouchPhase::Ended, second);
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), None);

    touch(&mut view, TouchPhase::Started, first);
    advance(&mut view, 200);
    view.keys("escape");
    advance(&mut view, 500);
    touch(&mut view, TouchPhase::Ended, first);
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), None);

    touch(&mut view, TouchPhase::Started, first);
    advance(&mut view, 500);
    touch(&mut view, TouchPhase::Ended, first);
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some("first".into()));
}

fn change(view: &mut Mounted<Fixture>, edit: impl FnOnce(&mut Fixture)) {
    view.root().clone().update(view.context(), |fixture, cx| {
        edit(fixture);
        cx.notify();
    });
    view.settle();
}

fn press(view: &mut Mounted<Fixture>, position: Point<Pixels>, button: MouseButton) {
    view.context()
        .simulate_mouse_down(position, button, Modifiers::none());
    view.context()
        .simulate_mouse_up(position, button, Modifiers::none());
    view.settle();
}

fn result(view: &mut Mounted<Fixture>) -> impl Future<Output = MenuResult> + use<> {
    let controller = view.read(|f, _, _| f.controller.clone());
    view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::None,
                ..Default::default()
            },
            window,
            cx,
        )
    })
}

#[gpui::test]
fn secondary_repositions_the_active_area_but_reopens_from_another(cx: &mut TestAppContext) {
    use crate::kernel::ChangeSource;
    use MenuOpenChangeReason::{OutsidePress, TriggerPress};

    #[derive(Debug, PartialEq)]
    enum Proposal {
        Payload(crate::lists::Value),
        Open(bool, MenuOpenChangeReason),
    }
    use Proposal::{Open, Payload};

    for modal in [None, Some(MenubarModal::None), Some(MenubarModal::Full)] {
        let controller = create_menu_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let mut view = external_areas(
            cx,
            &controller,
            MenuOptions {
                modal,
                on_payload_change: Some(Rc::new({
                    let changes = changes.clone();
                    move |value, details| {
                        assert_eq!(details.source, ChangeSource::Mouse);
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        let Some(InputEvent::MouseDown(event)) = &details.event else {
                            panic!("missing context press")
                        };
                        changes.borrow_mut().push((
                            Payload(value.unwrap().clone()),
                            event.position,
                            event.button,
                        ));
                    }
                })),
                on_open_change: Some(Rc::new({
                    let changes = changes.clone();
                    move |open, details| {
                        assert_eq!(details.source, ChangeSource::Mouse);
                        let Some(InputEvent::MouseDown(event)) = &details.event else {
                            panic!("missing mouse down")
                        };
                        changes.borrow_mut().push((
                            Open(open, details.reason),
                            event.position,
                            event.button,
                        ));
                    }
                })),
                ..Default::default()
            },
        );
        let first = view.part("first").unwrap();
        let second = view.part("second").unwrap();
        press(&mut view, first, MouseButton::Right);
        let mut session = std::pin::pin!(result(&mut view));
        let panel = view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds);
        press(&mut view, panel.center(), MouseButton::Right);
        assert_eq!(controller.anchor().unwrap().origin, first);
        let moved = first - point(px(20.), px(20.));
        press(&mut view, moved, MouseButton::Right);
        assert_eq!(controller.anchor().unwrap().origin, moved);
        assert!(session.as_mut().now_or_never().is_none());
        press(&mut view, second, MouseButton::Right);
        let closed = session.now_or_never().unwrap();
        assert_eq!(
            closed.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
        );
        assert_eq!(closed.source, ChangeSource::Mouse);
        assert_eq!(closed.return_value, None);
        assert_eq!(controller.get_payload(), Some("second".into()));
        assert_eq!(view.part("second-open"), Some(second));
        assert_eq!(controller.anchor().unwrap().origin, second);
        let child = second - point(px(10.), px(10.));
        press(&mut view, child, MouseButton::Left);
        assert!(!controller.is_open());
        assert_eq!(
            &*changes.borrow(),
            &[
                (Payload("first".into()), first, MouseButton::Right),
                (Open(true, TriggerPress), first, MouseButton::Right),
                (Open(false, OutsidePress), second, MouseButton::Right),
                (Payload("second".into()), second, MouseButton::Right),
                (Open(true, TriggerPress), second, MouseButton::Right),
                (Open(false, OutsidePress), child, MouseButton::Left)
            ]
        );
    }
}

#[gpui::test]
fn context_takeover_preserves_a_pending_or_refused_outside_close(cx: &mut TestAppContext) {
    for mode in ["owner", "veto", "refuse"] {
        let controller = create_menu_controller();
        let closes = Rc::new(Cell::new(0));
        let attempts = Rc::new(Cell::new(0));
        let mut view = external_areas(
            cx,
            &controller,
            MenuOptions {
                open: (mode == "owner").then_some(true),
                dismissible: mode != "refuse",
                on_dismiss_attempt: Some(Rc::new({
                    let attempts = attempts.clone();
                    move |_| attempts.set(attempts.get() + 1)
                })),
                on_open_change: Some(Rc::new({
                    let closes = closes.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                            closes.set(closes.get() + 1);
                            if mode == "veto" {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
        );
        let first = view.part("first").unwrap();
        let second = view.part("second").unwrap();
        press(&mut view, first, MouseButton::Right);
        let mut session = std::pin::pin!(result(&mut view));
        press(&mut view, second, MouseButton::Right);
        assert_eq!(closes.get(), usize::from(mode != "refuse"));
        assert_eq!(attempts.get(), usize::from(mode == "refuse"));
        assert_eq!(controller.get_payload(), Some("second".into()));
        assert_eq!(view.part("second-open"), Some(second));
        assert!(session.as_mut().now_or_never().is_none());
        if mode == "owner" {
            let menu = view.read(|f, _, _| f.menu.clone());
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            let closed = session.now_or_never().unwrap();
            assert_eq!(
                closed.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(closed.source, crate::kernel::ChangeSource::Mouse);
        }
    }
}

#[gpui::test]
fn context_unbind_retains_selection_but_releases_geometry_and_pending_hold(
    cx: &mut TestAppContext,
) {
    let controller = create_menu_controller();
    let mut view = external_areas(cx, &controller, Default::default());
    change(&mut view, |f| f.first = false);
    view.read(|_, _, cx| assert!(controller.trigger_element(cx).is_none()));
    assert_eq!(controller.anchor(), None);
    change(&mut view, |f| f.first = true);
    let second = view.part("second").unwrap();
    touch(&mut view, TouchPhase::Started, second);
    advance(&mut view, 200);
    change(&mut view, |f| f.second = false);
    change(&mut view, |f| f.second = true);
    advance(&mut view, 400);
    touch(&mut view, TouchPhase::Ended, second);
    assert!(!controller.is_open());

    press(&mut view, second, MouseButton::Right);
    let mut session = std::pin::pin!(result(&mut view));
    change(&mut view, |f| f.first = false);
    assert!(controller.is_open());
    let moved = view.part("second-open").unwrap();
    assert_ne!(moved, second);
    view.read(|_, _, cx| {
        assert_eq!(
            controller.trigger_element(cx).unwrap().bounds.center(),
            moved
        )
    });
    change(&mut view, |f| f.second = false);
    change(&mut view, |f| f.first = true);
    assert!(controller.is_open());
    assert_eq!(controller.anchor().unwrap().origin, second);
    view.read(|_, _, cx| assert!(controller.trigger_element(cx).is_none()));
    assert_eq!(view.part("first-open"), None);
    change(&mut view, |f| {
        f.second = true;
        f.payload = "rebound";
    });
    assert_eq!(view.part("second-open"), Some(second));
    assert_eq!(controller.get_payload(), Some("second".into()));
    press(
        &mut view,
        second - point(px(20.), px(20.)),
        MouseButton::Right,
    );
    assert_eq!(controller.get_payload(), Some("rebound".into()));
    assert!(session.as_mut().now_or_never().is_none());
    view.keys("escape");
    view.settle();
    assert_eq!(
        session.now_or_never().unwrap().reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
    view.read(|_, window, cx| {
        assert!(
            controller
                .trigger_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        )
    });
}

#[gpui::test]
fn disabled_context_counts_only_for_the_selected_secondary_area(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let mut view = external_areas(
        cx,
        &controller,
        MenuOptions {
            presentation: crate::popups::Presentation::Sheet,
            default_open: true,
            ..Default::default()
        },
    );
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    assert_eq!(view.part("first-open"), Some(first));
    view.read(|f, _, cx| {
        assert_eq!(f.first_render.get(), Some(true));
        assert_eq!(
            controller.presentation(cx).unwrap(),
            crate::popups::Presentation::Sheet
        )
    });
    change(&mut view, |f| f.second_disabled = true);
    press(&mut view, second, MouseButton::Right);
    assert!(!controller.is_open());
    change(&mut view, |f| f.second_disabled = false);
    press(&mut view, second, MouseButton::Right);
    view.read(|_, _, cx| {
        assert_eq!(
            controller.presentation(cx),
            Some(crate::popups::Presentation::Popover)
        );
    });
    change(&mut view, |f| f.second_disabled = true);
    let at = second - point(px(20.), px(20.));
    press(&mut view, at, MouseButton::Right);
    assert!(controller.is_open());
    assert_eq!(controller.anchor().unwrap().origin, second);
    press(&mut view, at, MouseButton::Left);
    assert!(!controller.is_open());
}

#[gpui::test]
fn moving_areas_to_another_controller_cancels_the_old_hold(cx: &mut TestAppContext) {
    let old = create_menu_controller();
    let mut view = external_areas(cx, &old, Default::default());
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    touch(&mut view, TouchPhase::Started, second);
    advance(&mut view, 200);
    let new = create_menu_controller();
    let previous = view.read(|f, _, _| f.menu.clone());
    let replacement = view.context().update(|window, cx| {
        cx.new(|cx| {
            Menu::new(
                "Replacement",
                vec![MenuItem::action("cut", "Cut").into()],
                window,
                cx,
            )
            .controller(new.clone(), cx)
            .external_triggers()
        })
    });
    change(&mut view, |f| {
        f.menu = replacement;
        f.controller = new.clone();
    });
    advance(&mut view, 400);
    touch(&mut view, TouchPhase::Ended, second);
    assert!(!old.is_open() && !new.is_open());
    assert_eq!(old.id(), Some(previous.entity_id()));
    view.read(|_, _, cx| {
        assert!(old.trigger_element(cx).is_none());
        assert_eq!(new.trigger_element(cx).unwrap().bounds.center(), first);
    });
    press(&mut view, second, MouseButton::Right);
    assert_eq!(new.get_payload(), Some("second".into()));
    assert!(new.is_open());
    assert!(!old.is_open());
    assert_eq!(old.get_payload(), None);
    assert_eq!(view.part("second-open"), Some(second));
}

#[gpui::test]
fn context_key_from_another_areas_child_takes_over_the_open_session(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let mut view = external_areas(cx, &controller, Default::default());
    let first = view.part("first").unwrap();
    let second = view.part("second").unwrap();
    press(&mut view, first, MouseButton::Right);
    let mut session = std::pin::pin!(result(&mut view));
    let child = view.read(|f, _, _| f.child.clone());
    view.context().update(|window, cx| child.focus(window, cx));
    view.settle();
    assert!(controller.is_open());
    view.context()
        .update(|window, cx| controller.focus_trigger(window, cx));
    view.settle();
    assert!(controller.is_open());
    view.context().update(|window, cx| child.focus(window, cx));
    view.settle();
    view.keys("shift-f10");
    view.settle();
    assert_eq!(view.part("second-open"), Some(second));
    assert_eq!(controller.anchor().unwrap().center(), second);
    assert_eq!(controller.get_payload(), Some("second".into()));
    view.read(|f, window, cx| {
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
        assert_eq!(f.menu.read(cx).highlighted().unwrap().value, "copy");
    });
    assert!(session.as_mut().now_or_never().is_none());
}
