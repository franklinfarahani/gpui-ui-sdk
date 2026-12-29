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
            .child(
                MenuTrigger::new(Default::default(), |state| {
                    div().size(px(40.)).child(state.label)
                })
                .bind("b", "Edit", &self.b, window, cx)
                .when(self.hide_second_trigger, |trigger| trigger.hidden()),
            )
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
        eventless: case == Eventless,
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

    view.keys("ctrl-k");
    view.settle();
    assert!(a.is_open());
    assert!(b.is_open());
    assert_eq!(b.anchor(), Some(Bounds::new(anchor, size(px(0.), px(0.)))));
    view.read(|host, window, cx| {
        assert!(b.popup_element(cx).unwrap().focus.is_focused(window));
        assert_eq!(host.second.read(cx).highlighted().unwrap().value, "second");
    });

    view.context()
        .update(|_, cx| assert!(a.close(Default::default(), cx)));
    view.settle();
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
    let remove_field = matches!(case, FieldRemoved | ReplaceButton);
    view.root().clone().update(view.context(), |host, cx| {
        host.hide_second_trigger = !matches!(case, Eventless | Forwarded);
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

    view.keys("escape");
    view.settle();
    assert!(!b.is_open());
    assert_eq!(closed.get(), Some(MenuOpenChangeReason::EscapeKey));
    view.read(|_, window, cx| {
        let expected = match case {
            Forwarded => b.trigger_element(cx).unwrap().focus,
            FieldRemoved | ReplaceButton | Reopen | EarlierFocusOnSecondButton => {
                let button = a.trigger_element(cx).unwrap().focus;
                if case == ReplaceButton {
                    assert_ne!(button, old_button);
                }
                button
            }
            Kept | Exiting | Eventless | OwnerRemoved => field,
        };
        assert!(expected.is_focused(window), "{case:?}");
    });
}
