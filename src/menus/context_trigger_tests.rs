use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuContent, MenuContentProps, MenuContextTrigger, MenuContextTriggerProps, MenuController,
    MenuOpenOptions, MenuOptions, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::{Keystroke, Modifiers, PlatformInput, TestAppContext};

fn key(view: &mut Mounted<Menu>, stroke: &'static str, handled: bool) {
    let result = view.context().update(|window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse(stroke).unwrap(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        )
    });
    assert_eq!(result.default_prevented, handled, "{stroke}");
    assert_eq!(result.propagate, !handled, "{stroke}");
    view.settle();
}

fn area(cx: &mut TestAppContext, disabled: bool) -> (Mounted<Menu>, MenuController) {
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Menu::new(
            "Context",
            vec![
                MenuItem::action("copy", "Copy").into(),
                MenuItem::action("paste", "Paste").into(),
            ],
            window,
            cx,
        )
        .controller(controller.clone(), cx)
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                disabled,
                payload: Some("area".into()),
            },
            |_| div().w(px(260.)).h(px(100.)),
        ))
        .content(MenuContent::new(
            MenuContentProps {
                anchor: Some(point(px(350.), px(120.)).into()),
                final_focus: Some(crate::menu::MenuFinalFocus::Trigger),
                ..Default::default()
            },
            |_| div().w(px(80.)),
        ))
    });
    view.context().simulate_accessibility_activation();
    view.context().update(|window, cx| {
        window.activate_window();
        controller
            .trigger_element(cx)
            .unwrap()
            .focus
            .focus(window, cx);
    });
    view.settle();
    (view, controller)
}

#[gpui::test]
fn ordinary_buttons_leave_context_keys_to_the_host(cx: &mut TestAppContext) {
    let mut view = mount(cx, |window, cx| Menu::new("File", vec![], window, cx));
    let root = view.root().clone();
    view.context().focus(&root);
    for stroke in ["shift-f10", "menu", "contextmenu"] {
        key(&mut view, stroke, false);
        assert!(!view.read(|menu, _, _| menu.is_open()));
    }
}

#[gpui::test]
fn disabled_context_area_leaves_input_unhandled(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, true);
    for stroke in ["menu", "contextmenu", "shift-f10"] {
        key(&mut view, stroke, false);
    }
    let center = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().bounds.center());
    let result = view.context().update(|window, cx| {
        window.blur(cx);
        window.dispatch_event(
            PlatformInput::MouseDown(gpui::MouseDownEvent {
                button: MouseButton::Right,
                position: center,
                ..Default::default()
            }),
            cx,
        )
    });
    // GPUI's default action would move focus to the disabled area.
    // Suppress that transfer but let the mouse event reach the host.
    assert!(result.propagate);
    view.read(|_, window, cx| assert!(window.focused(cx).is_none()));
    assert!(!controller.is_open());
    assert!(controller.get_payload().is_none());
}

#[gpui::test]
fn first_tab_reaches_the_context_area(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, false);
    view.context().update(|window, cx| {
        window.blur(cx);
        window.focus_next(cx);
        assert!(
            controller
                .trigger_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    key(&mut view, "shift-f10", true);
    assert!(controller.is_open());
}

#[gpui::test]
fn context_keys_open_at_the_area_and_ignore_unrelated_chords(cx: &mut TestAppContext) {
    for gesture in ["contextmenu", "menu", "shift-f10"] {
        let (mut view, controller) = area(cx, false);
        for stroke in [
            "f10",
            "ctrl-shift-f10",
            "alt-menu",
            "down",
            "enter",
            "space",
        ] {
            key(&mut view, stroke, false);
            assert!(!controller.is_open());
        }
        key(&mut view, gesture, true);
        view.read(|menu, window, cx| {
            assert_eq!(
                controller.anchor(),
                Some(controller.trigger_element(cx).unwrap().bounds)
            );
            assert_eq!(controller.get_payload(), Some("area".into()));
            assert_eq!(menu.highlighted().unwrap().value, "copy");
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }
}

#[gpui::test]
fn context_takeover_moves_the_anchor_and_preserves_the_result(cx: &mut TestAppContext) {
    let (mut view, controller) = area(cx, false);
    let trigger = view.read(|_, _, cx| controller.trigger_element(cx).unwrap());
    let right_click = |view: &mut Mounted<Menu>, x| {
        let at = trigger.bounds.origin + point(px(x), px(20.));
        view.context()
            .simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        view.context()
            .simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        view.settle();
        assert_eq!(controller.anchor().unwrap().origin, at);
    };
    right_click(&mut view, 180.);
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some("area".into()));
    view.read(|menu, window, cx| {
        assert!(menu.highlighted().is_none());
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    let result = view.context().update(|window, cx| {
        controller.open(
            MenuOpenOptions {
                focus: MenuInitialFocus::None,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let mut result = std::pin::pin!(result);
    right_click(&mut view, 100.);
    let row = view.read(|menu, _, _| menu.state.geometry.borrow()[&0]);
    view.context()
        .simulate_mouse_move(row.center(), None, Modifiers::none());
    view.settle();
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "copy"));
    key(&mut view, "end", true);
    key(&mut view, "shift-f10", false);
    right_click(&mut view, 20.);
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "paste"));
    view.context()
        .update(|window, cx| controller.focus_trigger(window, cx));
    view.settle();
    assert!(controller.is_open());
    key(&mut view, "menu", true);
    assert_eq!(controller.anchor(), Some(trigger.bounds));
    view.read(|menu, window, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "copy");
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });
    assert!(result.as_mut().now_or_never().is_none());
    view.keys("escape");
    view.settle();
    let result = result.now_or_never().unwrap();
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
    assert_eq!(result.source, ChangeSource::Keyboard);
    view.read(|_, window, _| assert!(trigger.focus.is_focused(window)));
}

#[gpui::test]
fn context_takeover_moves_even_when_the_payload_is_vetoed(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Files",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change: Some(Rc::new(|open, details| {
                    assert!(open);
                    assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                })),
                on_payload_change: Some(Rc::new({
                    let proposals = proposals.clone();
                    move |payload, details| {
                        if payload != Some(&"area".into()) {
                            return;
                        }
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        match details.event.as_ref().unwrap() {
                            InputEvent::MouseDown(event) => {
                                assert_eq!(event.button, MouseButton::Right);
                                details.cancel();
                            }
                            InputEvent::Key(event) => assert_eq!(event.keystroke.key, "menu"),
                            _ => panic!("unexpected input"),
                        }
                        proposals.borrow_mut().push(details.source);
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                disabled: false,
                payload: Some("area".into()),
            },
            |_| div().size(px(100.)),
        ))
    });
    let trigger = view.context().update(|window, cx| {
        window.activate_window();
        drop(controller.open(
            MenuOpenOptions {
                anchor: Some(point(px(240.), px(100.)).into()),
                payload: Some(Some("old".into())),
                ..Default::default()
            },
            window,
            cx,
        ));
        controller.trigger_element(cx).unwrap()
    });
    view.settle();
    let at = trigger.bounds.center();
    view.context()
        .simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    view.context()
        .simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    view.settle();
    assert_eq!(controller.anchor().unwrap().origin, at);
    assert_eq!(controller.get_payload(), Some("old".into()));
    view.context()
        .update(|window, cx| trigger.focus.focus(window, cx));
    key(&mut view, "menu", true);
    assert_eq!(controller.anchor(), Some(trigger.bounds));
    assert_eq!(controller.get_payload(), Some("area".into()));
    assert_eq!(
        *proposals.borrow(),
        [ChangeSource::Mouse, ChangeSource::Keyboard]
    );
}

#[gpui::test]
fn context_focus_requested_before_paint_reaches_the_area(cx: &mut TestAppContext) {
    let mut view = mount(cx, |window, cx| {
        let menu = Menu::new(
            "Context",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .context_only();
        window.activate_window();
        menu.focus_handle(cx).focus(window, cx);
        menu
    });
    key(&mut view, "shift-f10", true);
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "copy"));
}

#[gpui::test]
fn keys_from_a_context_child_observe_cancellation_and_live_disabling(cx: &mut TestAppContext) {
    let child = cx.update(|cx| cx.focus_handle());
    let mut view = mount(cx, |window, cx| {
        let child = child.clone();
        Menu::new(
            "Context",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(Default::default(), move |_| {
            div().child(div().track_focus(&child).on_key_down(|event, window, _| {
                if event.keystroke.key == "menu" {
                    window.prevent_default();
                }
            }))
        }))
    });
    view.context().update(|window, cx| {
        window.activate_window();
        child.focus(window, cx);
    });
    view.keys("menu");
    assert!(!view.read(|menu, _, _| menu.is_open()));
    let root = view.root().clone();
    root.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(true, cx)
    });
    key(&mut view, "shift-f10", false);
    root.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(false, cx)
    });
    key(&mut view, "shift-f10", true);
    view.read(|menu, window, _| {
        assert_eq!(menu.highlighted().unwrap().value, "copy");
        assert!(menu.focus.is_focused(window));
    });
}

#[gpui::test]
fn context_submenu_waits_for_a_real_move_then_for_rest(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let mut view = mount(cx, |window, cx| {
        Menu::new(
            "Context",
            vec![
                MenuItem::submenu(
                    "share",
                    "Share",
                    vec![MenuItem::action("copy", "Copy").into()],
                )
                .into(),
            ],
            window,
            cx,
        )
        .context_only()
    });
    let root = view.root().clone();
    view.context().focus(&root);
    key(&mut view, "menu", true);
    let row = view.read(|menu, _, _| {
        assert_eq!(menu.highlighted().unwrap().value, "share");
        menu.state.geometry.borrow()[&menu.active.unwrap()]
    });
    let first = row.center();
    for at in [first, first + point(px(1.), px(0.))] {
        view.context()
            .simulate_mouse_move(at, None, Modifiers::none());
        view.context().run_until_parked();
        clock.advance_clock(Duration::from_millis(70));
        view.context().run_until_parked();
        view.read(|menu, _, _| assert!(menu.trail.is_empty()));
    }
    clock.advance_clock(Duration::from_millis(30));
    view.context().run_until_parked();
    view.read(|menu, _, _| assert_eq!(menu.trail.len(), 1));
}
