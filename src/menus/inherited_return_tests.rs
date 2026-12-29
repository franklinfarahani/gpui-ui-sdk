use super::*;
use crate::menu::{
    MenuContent, MenuContentProps, MenuController, MenuFinalFocus, MenuOpenOptions, MenuOptions,
    MenuTrigger, MenuTriggerProps, create_menu_controller,
};
use crate::shortcuts::{SHORTCUTS, bind_shortcuts};
use crate::testing::mount;
use gpui::{TestAppContext, size};

struct Host {
    first: Option<Entity<Menu>>,
    first_id: &'static str,
    eventless: bool,
    second: Entity<Menu>,
    a: MenuController,
    b: MenuController,
    shortcuts: Entity<Shortcuts>,
    field: FocusHandle,
    show_field: bool,
    second_trigger: bool,
    neighbour: Option<FocusHandle>,
    hide_second_trigger: bool,
    second_anchor: Point<Pixels>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let b = self.b.clone();
        let anchor = self.second_anchor;
        let eventless = self.eventless;
        let root = div()
            .when(self.show_field, |root| {
                root.child(div().track_focus(&self.field).child("Field"))
            })
            .when(self.first.is_some(), |root| {
                root.child(
                    MenuTrigger::new(
                        MenuTriggerProps {
                            shortcut: Some("ctrl+j".into()),
                            ..Default::default()
                        },
                        |state| div().size(px(40.)).child(state.label),
                    )
                    .bind(self.first_id, "File", &self.a, window, cx),
                )
            })
            .when(self.second_trigger, |root| {
                root.child(
                    MenuTrigger::new(Default::default(), |state| {
                        div().size(px(40.)).child(state.label)
                    })
                    .bind("b", "Edit", &self.b, window, cx)
                    .when(self.hide_second_trigger, |trigger| trigger.hidden()),
                )
            })
            .when_some(self.neighbour.as_ref(), |root, after| {
                root.child(div().track_focus(after).child("After"))
            })
            .children(self.first.clone())
            .child(self.second.clone())
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "k" && event.keystroke.modifiers.control {
                    drop(b.open(
                        MenuOpenOptions {
                            event: (!eventless).then(|| InputEvent::Key(event.clone())),
                            anchor: Some(anchor.into()),
                            ..Default::default()
                        },
                        window,
                        cx,
                    ));
                }
            });
        bind_shortcuts(root, self.shortcuts.clone(), |_, _| Default::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Kept,
    Exiting,
    FieldRemoved,
    ReplaceButton,
    Reopen,
    Eventless,
    Forwarded,
    EarlierFocusOnSecondButton,
    OwnerRemoved,
    SameDispatch,
    SelfReopen,
    Unfocused,
    Delayed,
    RemovedAtClose,
    RemovedAfterClose,
    SecondButton,
    EventlessSwitch,
    Release,
}

#[gpui::test]
fn a_same_dispatch_switch_inherits_only_the_closed_menus_default_target(cx: &mut TestAppContext) {
    use Case::*;
    for case in [
        SameDispatch,
        SelfReopen,
        Unfocused,
        Delayed,
        RemovedAtClose,
        RemovedAfterClose,
        SecondButton,
        EventlessSwitch,
        Release,
    ] {
        check_return(cx, case);
    }
}

#[gpui::test]
fn escape_follows_the_earlier_menus_live_return_path(cx: &mut TestAppContext) {
    use Case::*;
    for case in [
        Kept,
        Exiting,
        FieldRemoved,
        ReplaceButton,
        Reopen,
        Eventless,
        Forwarded,
        EarlierFocusOnSecondButton,
        OwnerRemoved,
    ] {
        check_return(cx, case);
    }
}

fn check_return(cx: &mut TestAppContext, case: Case) {
    use Case::*;
    let a = create_menu_controller();
    let b = create_menu_controller();
    let retained = Rc::new(Cell::new(false));
    let closed = Rc::new(Cell::new(None));
    let anchor = point(px(180.), px(120.));
    let mut view = mount(cx, |window, cx| Host {
        first_id: "a",
        eventless: matches!(case, Eventless | EventlessSwitch),
        first: Some(cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(a.clone()),
                    exit_duration: if case == Exiting {
                        Duration::from_secs(1)
                    } else {
                        Duration::ZERO
                    },
                    modal: Some(MenubarModal::None),
                    items: vec![MenuItem::action("first", "First").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
            .external_triggers()
            .content(MenuContent::new(
                MenuContentProps {
                    final_focus: Some(MenuFinalFocus::None),
                    keep_mounted: true,
                    ..Default::default()
                },
                {
                    let retained = retained.clone();
                    move |state| {
                        retained.set(!state.open);
                        div().w(px(80.))
                    }
                },
            ))
        })),
        second: cx.new(|cx| {
            Menu::from_options(
                "Edit",
                MenuOptions {
                    controller: Some(b.clone()),
                    modal: Some(MenubarModal::None),
                    items: vec![MenuItem::action("second", "Second").into()],
                    on_open_change: Some(Rc::new({
                        let closed = closed.clone();
                        move |open, details| {
                            if !open {
                                closed.set(Some(details.reason));
                            }
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .external_triggers()
        }),
        a: a.clone(),
        b: b.clone(),
        shortcuts: SHORTCUTS(window, cx),
        field: cx.focus_handle().tab_stop(true),
        show_field: true,
        second_trigger: !matches!(case, Delayed | SameDispatch | SelfReopen),
        neighbour: (case == RemovedAfterClose).then(|| cx.focus_handle().tab_stop(true)),
        hide_second_trigger: false,
        second_anchor: anchor,
    });
    let field = view.read(|host, _, _| host.field.clone());
    view.context().update(|window, cx| {
        window.activate_window();
        if case == EarlierFocusOnSecondButton {
            b.focus_trigger(window, cx);
        } else {
            field.focus(window, cx);
        }
    });
    view.settle();

    view.keys("ctrl-j");
    view.settle();
    view.read(|host, window, cx| {
        assert!(a.is_open());
        assert!(!retained.get());
        assert!(a.popup_element(cx).unwrap().focus.is_focused(window));
        assert_eq!(
            host.first
                .as_ref()
                .unwrap()
                .read(cx)
                .highlighted()
                .unwrap()
                .value,
            "first"
        );
    });

    let switch = matches!(
        case,
        SameDispatch
            | SelfReopen
            | Unfocused
            | Delayed
            | RemovedAtClose
            | RemovedAfterClose
            | SecondButton
            | EventlessSwitch
            | Release
    );
    if case == RemovedAtClose {
        view.root().clone().update(view.context(), |host, cx| {
            host.show_field = false;
            cx.notify();
        });
        view.settle();
    }
    if switch {
        view.context().update(|window, cx| {
            let panel = a.popup_element(cx).unwrap().focus;
            assert!(a.close(Default::default(), cx));
            assert!(panel.is_focused(window));
            if case == Unfocused {
                window.blur(cx);
            }
            if case != Delayed {
                drop(b.open(
                    MenuOpenOptions {
                        event: (case != EventlessSwitch).then(|| {
                            InputEvent::Key(gpui::KeyDownEvent {
                                keystroke: gpui::Keystroke::parse("ctrl-k").unwrap(),
                                is_held: false,
                                prefer_character_input: false,
                            })
                        }),
                        anchor: Some(anchor.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                ));
            }
        });
        if case == Delayed {
            view.settle();
            view.context().update(|w, cx| {
                assert!(w.focused(cx).is_none());
                drop(b.open(
                    MenuOpenOptions {
                        anchor: Some(anchor.into()),
                        ..Default::default()
                    },
                    w,
                    cx,
                ));
            });
        }
    } else {
        view.keys("ctrl-k");
    }
    view.settle();
    assert_eq!(a.is_open(), !switch);
    assert!(b.is_open());
    assert_eq!(b.anchor(), Some(Bounds::new(anchor, size(px(0.), px(0.)))));
    view.read(|host, window, cx| {
        assert!(b.popup_element(cx).unwrap().focus.is_focused(window));
        assert_eq!(host.second.read(cx).highlighted().unwrap().value, "second");
    });

    if !switch {
        view.context()
            .update(|_, cx| assert!(a.close(Default::default(), cx)));
        view.settle();
    }
    assert!(!a.is_open());
    if case == Exiting {
        view.read(|host, _, cx| assert!(host.first.as_ref().unwrap().read(cx).exit.is_some()));
    } else {
        assert!(retained.get(), "closed content remained mounted");
    }
    if case == Reopen {
        // A now inherits from B. Its old field must no longer win.
        view.context().update(|w, cx| {
            drop(a.open(
                MenuOpenOptions {
                    focus: MenuInitialFocus::None,
                    ..Default::default()
                },
                w,
                cx,
            ))
        });
        view.settle();
        assert!(a.is_open());
        view.context()
            .update(|_, cx| assert!(a.close(Default::default(), cx)));
        view.settle();
    }
    view.read(|_, window, cx| {
        assert!(b.popup_element(cx).unwrap().focus.is_focused(window));
    });

    let old_button = view.read(|_, _, cx| a.trigger_element(cx).unwrap().focus);
    let remove_field = matches!(
        case,
        FieldRemoved | ReplaceButton | RemovedAtClose | RemovedAfterClose
    );
    view.root().clone().update(view.context(), |host, cx| {
        host.hide_second_trigger =
            !matches!(case, Eventless | Forwarded | SecondButton | EventlessSwitch);
        host.show_field = !remove_field;
        if case == ReplaceButton {
            host.first_id = "replacement";
        }
        if case == OwnerRemoved {
            host.first = None;
        }
        cx.notify();
    });
    view.settle();
    assert!(b.is_open());
    view.read(|_, window, cx| {
        assert!(b.popup_element(cx).unwrap().focus.is_focused(window));
        assert_eq!(field.is_rendered(window), !remove_field);
    });

    if case == SelfReopen {
        view.context().update(|window, cx| {
            assert!(b.close(Default::default(), cx));
            drop(b.open(
                MenuOpenOptions {
                    anchor: Some(anchor.into()),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        assert!(b.is_open());
        view.read(|_, window, cx| assert!(b.popup_element(cx).unwrap().focus.is_focused(window)));
    }
    if case == Release {
        let at = point(px(600.), px(400.));
        view.context()
            .simulate_mouse_down(at, MouseButton::Left, Default::default());
        view.settle();
        assert!(!b.is_open());
        view.read(|_, w, _| assert!(!field.is_focused(w)));
        view.context()
            .simulate_mouse_up(at, MouseButton::Left, Default::default());
    } else {
        view.keys("escape");
    }
    view.settle();
    assert!(!b.is_open());
    assert_eq!(
        closed.get(),
        Some(if case == Release {
            MenuOpenChangeReason::OutsidePress
        } else {
            MenuOpenChangeReason::EscapeKey
        })
    );
    view.read(|host, window, cx| {
        let expected = match case {
            Delayed => {
                assert!(
                    window.focused(cx).is_none(),
                    "{case:?} {:?}",
                    window.focused(cx)
                );
                return;
            }
            RemovedAfterClose => host.neighbour.clone().unwrap(),
            Forwarded | SecondButton => b.trigger_element(cx).unwrap().focus,
            FieldRemoved | ReplaceButton | Reopen | EarlierFocusOnSecondButton | RemovedAtClose => {
                let button = a.trigger_element(cx).unwrap().focus;
                if case == ReplaceButton {
                    assert_ne!(button, old_button);
                }
                button
            }
            Kept | Exiting | Eventless | OwnerRemoved | SameDispatch | SelfReopen | Unfocused
            | EventlessSwitch | Release => field,
        };
        assert!(
            expected.is_focused(window),
            "{case:?} expected {expected:?}, actual {:?}",
            window.focused(cx)
        );
    });
}
