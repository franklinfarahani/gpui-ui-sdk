use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuContextTrigger, MenuContextTriggerProps, MenuOpenOptions, MenuOptions,
    create_menu_controller,
};
use crate::testing::mount;
use futures_util::FutureExt;
use gpui::TestAppContext;

#[gpui::test]
fn context_key_delivers_payload_and_waits_for_controlled_owner(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let veto = Rc::new(Cell::new(true));
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let completions = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "Context",
            MenuOptions {
                controller: Some(controller.clone()),
                open: Some(false),
                items: vec![MenuItem::action("copy", "Copy").into()],
                on_open_change: Some(Rc::new({
                    let veto = veto.clone();
                    let proposals = proposals.clone();
                    move |open, details| {
                        let Some(InputEvent::Key(event)) = &details.event else {
                            panic!("expected a keyboard event");
                        };
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        if open {
                            assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                            assert_eq!(event.keystroke.key, "f10");
                            assert!(event.keystroke.modifiers.shift);
                        } else {
                            assert_eq!(details.reason, MenuOpenChangeReason::EscapeKey);
                            assert_eq!(event.keystroke.key, "escape");
                        }
                        proposals.borrow_mut().push(open);
                        if veto.get() {
                            details.cancel();
                        }
                    }
                })),
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |payload, details| {
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        assert_eq!(details.source, ChangeSource::Keyboard);
                        let Some(InputEvent::Key(event)) = &details.event else {
                            panic!("expected the context key on the payload proposal");
                        };
                        assert_eq!(event.keystroke.key, "f10");
                        assert!(event.keystroke.modifiers.shift);
                        payloads.borrow_mut().push(payload.cloned());
                    }
                })),
                on_open_change_complete: Some(Rc::new({
                    let completions = completions.clone();
                    move |open| completions.borrow_mut().push(open)
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_trigger(MenuContextTrigger::new(
            MenuContextTriggerProps {
                payload: Some("selection".into()),
                ..Default::default()
            },
            |_| div().size(px(60.)).child("Selected text"),
        ))
    });
    let root = view.root().clone();
    view.context().update(|window, cx| {
        window.activate_window();
        root.read(cx).focus_handle(cx).focus(window, cx);
    });
    view.settle();

    view.keys("shift-f10");
    view.settle();
    assert_eq!(*proposals.borrow(), [true]);
    assert_eq!(*payloads.borrow(), [Some("selection".into()), None]);
    assert_eq!(controller.get_payload(), None);
    assert!(!controller.is_open());
    assert!(completions.borrow().is_empty());
    assert!(view.read(|menu, _, _| menu.highlighted().is_none()));

    veto.set(false);
    view.keys("shift-f10");
    view.settle();
    assert_eq!(*proposals.borrow(), [true, true]);
    assert_eq!(controller.get_payload(), Some("selection".into()));
    assert!(!controller.is_open());
    assert!(completions.borrow().is_empty());
    assert!(view.read(|menu, _, _| menu.highlighted().is_none()));
    root.update(view.context(), |menu, cx| {
        menu.set_controlled_open(true, cx)
    });
    view.settle();
    assert!(controller.is_open());
    assert_eq!(*completions.borrow(), [true]);
    view.read(|menu, window, cx| {
        assert!(menu.focus_handle(cx).is_focused(window));
        assert_eq!(menu.highlighted().unwrap().value, "copy");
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
    veto.set(true);
    view.keys("escape");
    view.settle();
    assert!(controller.is_open());
    assert!(result.as_mut().now_or_never().is_none());

    veto.set(false);
    view.keys("escape");
    view.settle();
    assert!(controller.is_open());
    assert!(result.as_mut().now_or_never().is_none());
    assert_eq!(*proposals.borrow(), [true, true, false, false]);
    assert_eq!(*completions.borrow(), [true]);
    root.update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx)
    });
    view.settle();
    assert!(!controller.is_open());
    assert_eq!(*completions.borrow(), [true, false]);
    let result = result.now_or_never().unwrap();
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
    );
    assert_eq!(result.source, ChangeSource::Keyboard);
    assert_eq!(result.return_value, None);
}

#[gpui::test]
fn context_outside_press_waits_for_owner_and_respects_refusal(cx: &mut TestAppContext) {
    fn assert_primary(event: Option<&InputEvent>) {
        let Some(InputEvent::MouseDown(down)) = event else {
            panic!("expected the initiating press");
        };
        assert_eq!(down.button, MouseButton::Left);
    }

    for dismissible in [true, false] {
        let controller = create_menu_controller();
        let proposals = Rc::new(Cell::new(0));
        let attempts = Rc::new(Cell::new(0));
        let mut view = mount(cx, |window, cx| {
            let proposals = proposals.clone();
            let attempts = attempts.clone();
            Menu::from_options(
                "Editor",
                MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    open: Some(false),
                    dismissible,
                    on_open_change: Some(Rc::new(move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                            assert_eq!(details.source, ChangeSource::Mouse);
                            assert_primary(details.event.as_ref());
                            proposals.set(proposals.get() + 1);
                            if proposals.get() == 1 {
                                details.cancel();
                            }
                        }
                    })),
                    on_dismiss_attempt: Some(Rc::new(move |details| {
                        assert_eq!(
                            details.reason,
                            crate::kernel::DismissAttemptReason::OutsidePress
                        );
                        assert_primary(details.event.as_ref());
                        attempts.set(attempts.get() + 1);
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .context_trigger(MenuContextTrigger::new(Default::default(), |_| {
                div().size(px(100.))
            }))
        });
        let root = view.root().clone();
        let (at, result) = view.context().update(|window, cx| {
            window.activate_window();
            let at = controller.trigger_element(cx).unwrap().bounds.center();
            let result = controller.open(
                MenuOpenOptions {
                    anchor: Some(point(px(250.), px(150.)).into()),
                    focus: MenuInitialFocus::Popup,
                    ..Default::default()
                },
                window,
                cx,
            );
            (at, result)
        });
        root.update(view.context(), |menu, cx| {
            menu.set_controlled_open(true, cx)
        });
        view.settle();
        let mut result = std::pin::pin!(result);
        for n in 1..=2 {
            view.context()
                .simulate_mouse_down(at, MouseButton::Left, gpui::Modifiers::none());
            view.context()
                .simulate_mouse_up(at, MouseButton::Left, gpui::Modifiers::none());
            view.settle();
            assert_eq!(proposals.get(), if dismissible { n } else { 0 });
            assert_eq!(attempts.get(), if dismissible { 0 } else { n });
            assert!(controller.is_open());
            assert!(result.as_mut().now_or_never().is_none());
            view.read(|menu, window, cx| assert!(menu.focus_handle(cx).is_focused(window)));
        }
        if dismissible {
            root.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            view.settle();
            let result = result.now_or_never().unwrap();
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(result.source, ChangeSource::Mouse);
            assert_eq!(result.return_value, None);
            view.read(|_, window, cx| {
                assert!(
                    !controller
                        .trigger_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                )
            });
        }
    }
}
