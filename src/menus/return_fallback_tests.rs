use super::*;
use crate::menu::MenuOpenOptions;

fn change_button(view: &mut Mounted<Fixture>, button: Button) {
    view.root().clone().update(view.context(), |page, cx| {
        page.button = button;
        cx.notify();
    });
    view.settle();
}

#[gpui::test]
fn forwarded_press_falls_back_to_focus_at_acceptance(cx: &mut TestAppContext) {
    for controlled in [false, true] {
        for button in [
            Button::Removed,
            Button::Hidden,
            Button::Disabled,
            Button::FocusableDisabled,
            Button::Visible,
        ] {
            for (outside, explicit_final) in [(false, false), (true, false), (false, true)] {
                if button == Button::Removed && outside {
                    continue;
                }
                let context = format!(
                    "controlled={controlled} button={button:?} outside={outside} final={explicit_final}"
                );
                let target = explicit_final.then(|| cx.update(|cx| cx.focus_handle()));
                let (mut view, controller) = fixture_with_target(
                    cx,
                    false,
                    MenuOptions {
                        open: controlled.then_some(false),
                        modal: Some(MenubarModal::Full),
                        ..options()
                    },
                    target.clone(),
                );
                let (owner, trigger, before, after) = view.read(|page, _, cx| {
                    (
                        page.menu.clone(),
                        controller.trigger_element(cx).unwrap().focus,
                        page.before.clone(),
                        page.before_panel.clone(),
                    )
                });
                let result = view.context().update(|w, cx| {
                    before.focus(w, cx);
                    controller.open(
                        MenuOpenOptions {
                            event: Some(InputEvent::MouseDown(Default::default())),
                            anchor: Some(point(px(180.), px(100.)).into()),
                            ..Default::default()
                        },
                        w,
                        cx,
                    )
                });
                if controlled {
                    assert!(!controller.is_open(), "{context}");
                    view.context().update(|w, cx| after.focus(w, cx));
                    view.settle();
                    owner.update(view.context(), |menu, cx| {
                        menu.set_controlled_open(true, cx)
                    });
                }
                view.settle();
                view.read(|_, w, cx| {
                    assert!(
                        controller.popup_element(cx).unwrap().focus.is_focused(w),
                        "{context}"
                    )
                });
                change_button(&mut view, button);
                let reason = if button == Button::Removed {
                    // Unbinding a selected trigger asks for close on the next turn.
                    assert_eq!(controller.is_open(), controlled, "{context}");
                    assert!(view.read(|_, w, _| !trigger.is_rendered(w)), "{context}");
                    MenuOpenChangeReason::Imperative
                } else {
                    assert!(controller.is_open(), "{context}");
                    if outside {
                        down(&mut view, plain());
                        MenuOpenChangeReason::OutsidePress
                    } else {
                        view.keys("escape");
                        view.settle();
                        MenuOpenChangeReason::EscapeKey
                    }
                };
                if controlled {
                    assert!(controller.is_open(), "{context}");
                    owner.update(view.context(), |menu, cx| {
                        menu.set_controlled_open(false, cx)
                    });
                    view.settle();
                }
                assert!(!controller.is_open(), "{context}");
                assert_eq!(
                    result.now_or_never().unwrap().reason,
                    PopupResultReason::Closed(reason),
                    "{context}"
                );
                if outside {
                    view.read(|_, w, cx| assert!(w.focused(cx).is_none(), "{context}"));
                    up(&mut view, plain());
                }
                let expected = target.unwrap_or(
                    if matches!(button, Button::Visible | Button::FocusableDisabled) {
                        trigger
                    } else if controlled {
                        after
                    } else {
                        before
                    },
                );
                view.read(|_, w, _| assert!(expected.is_focused(w), "{context}"));
            }
        }
    }
}

#[gpui::test]
fn missing_trigger_returns_to_an_open_menu_or_same_dispatch_field(cx: &mut TestAppContext) {
    for start in ["panel", "trigger", "same dispatch"] {
        let (mut view, second) = fixture(
            cx,
            false,
            MenuOptions {
                modal: Some(MenubarModal::None),
                ..options()
            },
        );
        let first = mount_other_with_options(
            &mut view,
            MenuOptions {
                modal: Some(MenubarModal::None),
                ..options()
            },
        );
        let field = view.read(|page, _, _| page.before.clone());
        view.context()
            .update(|w, cx| drop(first.open(Default::default(), w, cx)));
        view.settle();
        let expected = view.context().update(|w, cx| {
            let prior = match start {
                "panel" => first.popup_element(cx).unwrap().focus,
                "trigger" => first.trigger_element(cx).unwrap().focus,
                _ => field,
            };
            prior.focus(w, cx);
            if start == "same dispatch" {
                assert!(first.close(Default::default(), cx));
            }
            drop(second.open(
                MenuOpenOptions {
                    event: Some(forwarded_key()),
                    anchor: Some(point(px(180.), px(100.)).into()),
                    ..Default::default()
                },
                w,
                cx,
            ));
            prior
        });
        view.settle();
        change_button(&mut view, Button::Hidden);
        view.read(|_, w, cx| assert!(second.popup_element(cx).unwrap().focus.is_focused(w)));
        view.keys("escape");
        view.settle();
        assert!(!second.is_open());
        assert_eq!(first.is_open(), start != "same dispatch");
        view.read(|_, w, _| assert!(expected.is_focused(w), "{start}"));
    }
}

#[gpui::test]
fn vetoing_unbind_keeps_the_origin_and_a_rebound_button_takes_priority(cx: &mut TestAppContext) {
    for rebind in [false, true] {
        let closes = Rc::new(RefCell::new(Vec::new()));
        let (mut view, controller) = fixture(
            cx,
            false,
            MenuOptions {
                on_open_change: Some(Rc::new({
                    let closes = closes.clone();
                    move |open, details| {
                        if !open {
                            closes.borrow_mut().push(details.reason);
                            if details.reason == MenuOpenChangeReason::Imperative {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..options()
            },
        );
        let before = view.read(|page, _, _| page.before.clone());
        let old = view.context().update(|w, cx| {
            before.focus(w, cx);
            drop(controller.open(
                MenuOpenOptions {
                    anchor: Some(point(px(180.), px(100.)).into()),
                    event: Some(InputEvent::MouseDown(Default::default())),
                    ..Default::default()
                },
                w,
                cx,
            ));
            controller.trigger_element(cx).unwrap().focus
        });
        view.settle();
        change_button(&mut view, Button::Removed);
        assert_eq!(&*closes.borrow(), &[MenuOpenChangeReason::Imperative]);
        assert!(controller.is_open());
        let expected = if rebind {
            change_button(&mut view, Button::Visible);
            let new = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
            assert_ne!(old, new);
            new
        } else {
            before
        };
        view.read(|_, w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        view.keys("escape");
        view.settle();
        assert_eq!(
            &*closes.borrow(),
            &[
                MenuOpenChangeReason::Imperative,
                MenuOpenChangeReason::EscapeKey
            ]
        );
        assert!(!controller.is_open());
        view.read(|_, w, _| assert!(expected.is_focused(w), "rebind={rebind}"));
    }
}

#[gpui::test]
fn outside_release_rechecks_the_button_or_context_area_after_close(cx: &mut TestAppContext) {
    for context_area in [false, true] {
        let (mut view, controller) = fixture(cx, context_area, options());
        let before = view.read(|page, _, _| page.before.clone());
        view.context().update(|w, cx| {
            before.focus(w, cx);
            drop(controller.open(
                MenuOpenOptions {
                    event: Some(InputEvent::MouseDown(Default::default())),
                    ..Default::default()
                },
                w,
                cx,
            ));
        });
        view.settle();
        view.read(|_, w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        down(&mut view, plain());
        assert!(!controller.is_open());
        change_button(&mut view, Button::Removed);
        view.read(|_, w, cx| {
            assert!(controller.trigger_element(cx).is_none());
            assert!(w.focused(cx).is_none());
        });
        up(&mut view, plain());
        view.read(|_, w, _| assert!(before.is_focused(w), "context_area={context_area}"));
    }
}

#[gpui::test]
fn a_closed_menu_can_affect_the_next_key_even_without_a_focusable_button(cx: &mut TestAppContext) {
    for (button, had_focus) in [
        (Button::Removed, false),
        (Button::Removed, true),
        (Button::Disabled, false),
    ] {
        let (mut view, first) = fixture(
            cx,
            false,
            MenuOptions {
                modal: Some(MenubarModal::None),
                ..options()
            },
        );
        let second = mount_other(&mut view);
        change_button(&mut view, button);
        let (old, field) = view.read(|host, _, _| (host.before_panel.clone(), host.before.clone()));
        view.context().update(|w, cx| {
            if had_focus {
                old.focus(w, cx);
            } else {
                w.blur(cx);
            }
            drop(first.open(
                MenuOpenOptions {
                    anchor: Some(point(px(180.), px(100.)).into()),
                    event: Some(InputEvent::MouseDown(Default::default())),
                    ..Default::default()
                },
                w,
                cx,
            ));
        });
        view.settle();
        view.context().update(|w, cx| {
            assert_eq!(
                first.trigger_element(cx).is_none(),
                button == Button::Removed
            );
            assert!(first.popup_element(cx).unwrap().focus.is_focused(w));
            field.focus(w, cx);
            assert!(first.close(Default::default(), cx));
            drop(second.open(
                MenuOpenOptions {
                    event: Some(forwarded_key()),
                    ..Default::default()
                },
                w,
                cx,
            ));
        });
        view.settle();
        view.read(|_, w, cx| assert!(second.popup_element(cx).unwrap().focus.is_focused(w)));
        view.keys("escape");
        view.settle();
        assert!(!second.is_open());
        view.read(|_, w, cx| {
            let expected = if had_focus || button == Button::Disabled {
                second.trigger_element(cx).unwrap().focus
            } else {
                field
            };
            assert!(
                expected.is_focused(w),
                "button={button:?} had_focus={had_focus}"
            );
        });
    }
}
