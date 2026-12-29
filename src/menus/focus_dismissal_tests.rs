use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuCloseOptions, MenuContent, MenuContentProps, MenuContextTrigger, MenuController,
    MenuFinalFocus, MenuOptions, MenuTrigger, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::TestAppContext;

#[path = "outside_press_tests.rs"]
mod outside_press;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Visible,
    Hidden,
    Disabled,
    FocusableDisabled,
    Removed,
}

struct Fixture {
    button: Button,
    menu: Entity<Menu>,
    controller: MenuController,
    context_area: bool,
    before: FocusHandle,
    after: FocusHandle,
    before_panel: FocusHandle,
    after_panel: FocusHandle,
    other: Option<Entity<Menu>>,
    clicks: Rc<Cell<usize>>,
    fields: bool,
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let anchor = (self.button != Button::Removed).then(|| {
            if self.context_area {
                MenuContextTrigger::new(Default::default(), |_| div().size(px(48.))).bind(
                    "anchor",
                    &self.controller,
                    window,
                    cx,
                )
            } else {
                MenuTrigger::new(
                    crate::menu::MenuTriggerProps {
                        disabled: matches!(
                            self.button,
                            Button::Disabled | Button::FocusableDisabled
                        ),
                        focusable_when_disabled: self.button == Button::FocusableDisabled,
                        ..Default::default()
                    },
                    |_| div().size(px(48.)),
                )
                .bind("anchor", "Open menu", &self.controller, window, cx)
                .when(self.button == Button::Hidden, |button| button.hidden())
                .into_any_element()
            }
        });
        let clicks = self.clicks.clone();
        let release = self.before.clone();

        div()
            .child(div().track_focus(&self.before).child("Before trigger"))
            .children(anchor)
            .child(div().track_focus(&self.after).child("After trigger"))
            .child(div().track_focus(&self.before_panel).child("Before panel"))
            .child(self.menu.clone())
            .child(div().track_focus(&self.after_panel).child("After panel"))
            .child(
                crate::button::Button::new()
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                    .render(move |props, _, _, _| {
                        props.apply(
                            div().occlude().size(px(60.)).child(
                                div().size_full().debug_selector(|| "outside-button".into()),
                            ),
                        )
                    }),
            )
            .when(self.fields, |page| {
                page.child(
                    div()
                        .w(px(180.))
                        .debug_selector(|| "single".into())
                        .child(crate::input::Input::new()),
                )
                .child(
                    div()
                        .w(px(180.))
                        .debug_selector(|| "multi".into())
                        .child(crate::input::Textarea::new()),
                )
            })
            .child(
                div()
                    .size(px(30.))
                    .debug_selector(|| "take-focus-on-up".into())
                    .on_mouse_up(MouseButton::Left, move |_, w, cx| release.focus(w, cx)),
            )
            .children(self.other.clone())
    }
}

fn fixture(
    cx: &mut TestAppContext,
    context_area: bool,
    options: MenuOptions,
) -> (Mounted<Fixture>, MenuController) {
    fixture_with_target(cx, context_area, options, None)
}

fn fixture_with_target(
    cx: &mut TestAppContext,
    context_area: bool,
    options: MenuOptions,
    target: Option<FocusHandle>,
) -> (Mounted<Fixture>, MenuController) {
    fixture_with_content(cx, context_area, options, target, false)
}

fn fixture_with_content(
    cx: &mut TestAppContext,
    context_area: bool,
    options: MenuOptions,
    target: Option<FocusHandle>,
    keep_mounted: bool,
) -> (Mounted<Fixture>, MenuController) {
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| Fixture {
        button: Button::Visible,
        menu: cx.new(|cx| {
            Menu::from_options(
                "Detached menu",
                MenuOptions {
                    controller: Some(controller.clone()),
                    ..options
                },
                window,
                cx,
            )
            .external_triggers()
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted,
                    final_focus: Some(
                        target
                            .clone()
                            .map_or(MenuFinalFocus::Trigger, MenuFinalFocus::Handle),
                    ),
                    ..Default::default()
                },
                |_| div().w(px(80.)),
            ))
        }),
        controller: controller.clone(),
        context_area,
        before: cx.focus_handle().tab_stop(true),
        after: target.unwrap_or_else(|| cx.focus_handle().tab_stop(true)),
        before_panel: cx.focus_handle().tab_stop(true),
        after_panel: cx.focus_handle().tab_stop(true),
        other: None,
        clicks: Default::default(),
        fields: false,
    });
    view.context().simulate_accessibility_activation();
    view.context().update(|window, _| window.activate_window());
    view.settle();
    (view, controller)
}

fn options() -> MenuOptions {
    MenuOptions {
        items: vec![MenuItem::action("copy", "Copy").into()],
        ..Default::default()
    }
}

fn assert_tab_exit(cx: &mut TestAppContext, context_area: bool, backwards: bool) {
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (mut view, controller) = fixture(
        cx,
        context_area,
        MenuOptions {
            on_open_change: Some(Rc::new({
                let changes = changes.clone();
                move |open, details| {
                    if !open {
                        changes.borrow_mut().push(details.interaction.clone());
                    }
                }
            })),
            ..options()
        },
    );
    view.context().update(|window, cx| {
        let trigger = controller.trigger_element(cx).unwrap().focus;
        trigger.focus(window, cx);
        assert!(trigger.is_focused(window));
    });

    view.keys(if context_area { "shift-f10" } else { "enter" });
    view.settle();
    assert!(controller.is_open());
    view.read(|_, window, cx| {
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
        assert!(
            !controller
                .trigger_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
    });

    let key = if backwards { "shift-tab" } else { "tab" };
    view.keys(key);
    assert!(!controller.is_open());
    let assert_destination = |fixture: &Fixture, window: &Window, _: &App| {
        let destination = if backwards {
            &fixture.before
        } else {
            &fixture.after
        };
        assert!(
            destination.is_focused(window),
            "{key} should move from the trigger"
        );
    };
    view.read(assert_destination);
    view.settle();
    view.read(assert_destination);

    let changes = changes.borrow();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].reason, MenuOpenChangeReason::FocusOut);
    assert_eq!(changes[0].source, ChangeSource::Keyboard);
    assert!(matches!(
        &changes[0].event,
        Some(InputEvent::Key(event))
            if event.keystroke.key == "tab" && event.keystroke.modifiers.shift == backwards
    ));
}

#[gpui::test]
fn tab_exits_from_detached_menu_button(cx: &mut TestAppContext) {
    assert_tab_exit(cx, false, false);
}

#[gpui::test]
fn shift_tab_exits_from_detached_menu_button(cx: &mut TestAppContext) {
    assert_tab_exit(cx, false, true);
}

#[gpui::test]
fn tab_exits_from_detached_menu_context_area(cx: &mut TestAppContext) {
    assert_tab_exit(cx, true, false);
}

#[gpui::test]
fn shift_tab_exits_from_detached_menu_context_area(cx: &mut TestAppContext) {
    assert_tab_exit(cx, true, true);
}

#[gpui::test]
fn programmatic_focus_outside_is_not_a_menu_dismissal(cx: &mut TestAppContext) {
    for context in [false, true] {
        let (mut view, controller) = fixture(cx, context, options());
        view.context().update(|window, cx| {
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        let outside = view.read(|host, window, cx| {
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            host.after.clone()
        });
        view.context()
            .update(|window, cx| outside.focus(window, cx));
        view.settle();
        assert!(controller.is_open());
        view.read(|_, window, _| assert!(outside.is_focused(window)));
    }
}

#[gpui::test]
fn tab_moves_once_even_when_the_owner_keeps_the_menu_open(cx: &mut TestAppContext) {
    for policy in ["delayed", "veto", "locked", "sheet"] {
        let calls = Rc::new(Cell::new(0));
        let (mut view, controller) = fixture(
            cx,
            false,
            MenuOptions {
                open: (policy == "delayed").then_some(false),
                dismissible: policy != "locked",
                presentation: if policy == "sheet" {
                    crate::popups::Presentation::Sheet
                } else {
                    crate::popups::Presentation::Popover
                },
                on_dismiss_attempt: Some(Rc::new(|_| panic!("focus dismissal must be silent"))),
                on_open_change: Some(Rc::new({
                    let calls = calls.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::FocusOut, "{policy}");
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            calls.set(calls.get() + 1);
                            if policy == "veto" {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..options()
            },
        );
        let menu = view.read(|host, _, _| host.menu.clone());
        let mut result = Box::pin(
            view.context()
                .update(|window, cx| controller.open(Default::default(), window, cx)),
        );
        if policy == "delayed" {
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
        }
        view.settle();
        view.read(|_, window, cx| {
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            assert_eq!(menu.read(cx).resolved_sheet, policy == "sheet");
        });
        view.keys("tab");
        view.settle();
        view.read(|host, window, _| assert!(host.after.is_focused(window), "{policy}"));
        assert_eq!(calls.get(), usize::from(policy != "locked"), "{policy}");
        assert_eq!(controller.is_open(), policy != "sheet");
        if policy != "sheet" {
            assert!((&mut result).now_or_never().is_none());
        }
        if policy == "delayed" {
            // Moving back to the panel while waiting must not arm a late return.
            view.context().update(|window, cx| {
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .focus(window, cx)
            });
            view.settle();
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(false, cx)
            });
            view.settle();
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
        if matches!(policy, "sheet" | "delayed") {
            let closed = result.now_or_never().unwrap();
            assert_eq!(
                closed.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::FocusOut)
            );
            assert_eq!(closed.source, ChangeSource::Keyboard);
        }
    }
}

#[gpui::test]
fn submenu_tab_asks_children_before_the_root_and_moves_from_its_trigger(cx: &mut TestAppContext) {
    for veto in [None, Some("child"), Some("root")] {
        let order = Rc::new(RefCell::new(Vec::new()));
        let child = MenuItem::submenu(
            "more",
            "More",
            vec![MenuItem::action("copy", "Copy").into()],
        )
        .on_submenu_open_change({
            let order = order.clone();
            move |open, details| {
                if !open {
                    assert_eq!(details.reason, MenuOpenChangeReason::ParentClose);
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    assert!(details.event.is_none());
                    order.borrow_mut().push("child");
                    if veto == Some("child") {
                        details.cancel();
                    }
                }
            }
        });
        let (mut view, controller) = fixture(
            cx,
            false,
            MenuOptions {
                items: vec![child.into()],
                on_open_change: Some(Rc::new({
                    let order = order.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::FocusOut);
                            assert!(
                                matches!(&details.event, Some(InputEvent::Key(key)) if key.keystroke.modifiers.shift)
                            );
                            order.borrow_mut().push("root");
                            if veto == Some("root") {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
        );
        view.context()
            .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        view.keys("right");
        view.settle();
        let child =
            view.read(|_, _, cx| controller.submenu(&["Detached menu", "more"], cx).unwrap());
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
        view.keys("shift-tab");
        view.settle();
        view.read(|host, window, cx| {
            assert!(host.before.is_focused(window));
            assert_eq!(child.popup_element(cx).is_some(), veto == Some("child"));
        });
        assert_eq!(controller.is_open(), veto.is_some());
        if veto == Some("child") {
            assert_eq!(*order.borrow(), ["child"]);
        } else {
            assert_eq!(*order.borrow(), ["child", "root"]);
        }
    }
}

#[gpui::test]
fn a_vetoed_sheet_keeps_the_page_out_of_tab_order(cx: &mut TestAppContext) {
    let calls = Rc::new(Cell::new(0));
    let (mut view, controller) = fixture(
        cx,
        false,
        MenuOptions {
            presentation: crate::popups::Presentation::Sheet,
            on_open_change: Some(Rc::new({
                let calls = calls.clone();
                move |open, details| {
                    if !open {
                        assert_eq!(details.reason, MenuOpenChangeReason::FocusOut);
                        calls.set(calls.get() + 1);
                        details.cancel();
                    }
                }
            })),
            ..options()
        },
    );
    view.context()
        .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
    view.settle();
    view.keys("shift-tab");
    view.settle();
    assert_eq!(calls.get(), 1);
    assert!(controller.is_open());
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
fn window_deactivation_skips_menu_focus_return_even_after_owner_delay(cx: &mut TestAppContext) {
    for context in [false, true] {
        for delayed in [false, true] {
            let target = delayed.then(|| cx.update(|cx| cx.focus_handle()));
            let calls = Rc::new(Cell::new(0));
            let (mut view, controller) = fixture_with_target(
                cx,
                context,
                MenuOptions {
                    open: delayed.then_some(false),
                    on_open_change: Some(Rc::new({
                        let calls = calls.clone();
                        move |open, details| {
                            if !open {
                                assert_eq!(details.reason, MenuOpenChangeReason::WindowBlur);
                                assert_eq!(details.source, ChangeSource::Mouse);
                                assert!(details.event.is_none());
                                calls.set(calls.get() + 1);
                            }
                        }
                    })),
                    ..options()
                },
                target,
            );
            let menu = view.read(|host, _, _| host.menu.clone());
            view.context()
                .simulate_click(point(px(420.), px(420.)), Default::default());
            let mut result = Box::pin(
                view.context()
                    .update(|window, cx| controller.open(Default::default(), window, cx)),
            );
            if delayed {
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
            }
            view.settle();
            let trigger = view.read(|host, window, cx| {
                assert!(window.is_window_active());
                assert!(
                    controller
                        .popup_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                );
                assert!(host.after.is_rendered(window));
                controller.trigger_element(cx).unwrap().focus
            });
            view.context().deactivate_window();
            view.settle();
            assert_eq!(calls.get(), 1);
            assert_eq!(controller.is_open(), delayed);
            let check_focus = |host: &Fixture, window: &Window, _: &App| {
                assert!(!trigger.is_focused(window), "focus returned to trigger");
                assert!(
                    !host.after.is_focused(window),
                    "focus returned to final handle"
                );
            };
            view.read(|_, window, _| assert!(!window.is_window_active()));
            view.read(check_focus);
            view.context().update(|window, _| window.activate_window());
            view.settle();
            if delayed {
                assert!((&mut result).now_or_never().is_none());
                view.read(|_, window, cx| {
                    assert!(
                        controller
                            .popup_element(cx)
                            .unwrap()
                            .focus
                            .is_focused(window)
                    );
                });
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(false, cx)
                });
                view.settle();
            }
            view.read(check_focus);
            let closed = result.now_or_never().unwrap();
            assert_eq!(
                closed.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::WindowBlur)
            );
            assert_eq!(closed.source, ChangeSource::Mouse);
            assert_eq!(closed.return_value, None);
            assert_eq!(calls.get(), 1);
        }
    }
}

#[gpui::test]
fn controller_window_blur_reason_still_returns_menu_focus(cx: &mut TestAppContext) {
    let target = cx.update(|cx| cx.focus_handle());
    let (mut view, controller) = fixture_with_target(cx, false, options(), Some(target.clone()));
    let result = view
        .context()
        .update(|window, cx| controller.open(Default::default(), window, cx));
    view.keys("down");
    view.settle();
    view.context().update(|window, cx| {
        assert!(
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        );
        assert!(controller.close(
            MenuCloseOptions {
                reason: Some(MenuOpenChangeReason::WindowBlur),
                return_value: Some("explicit".into()),
                ..Default::default()
            },
            cx
        ));
    });
    view.settle();
    view.read(|_, window, _| assert!(target.is_focused(window)));
    let closed = result.now_or_never().unwrap();
    assert_eq!(closed.source, ChangeSource::Programmatic);
    assert_eq!(closed.return_value.as_deref(), Some("explicit"));
}

#[gpui::test]
fn window_blur_respects_submenu_and_root_veto_and_silently_refuses_locked_menus(
    cx: &mut TestAppContext,
) {
    for veto in ["locked", "child", "root", "none"] {
        let order = Rc::new(RefCell::new(Vec::new()));
        let child = MenuItem::submenu(
            "more",
            "More",
            vec![MenuItem::action("copy", "Copy").into()],
        )
        .on_submenu_open_change({
            let order = order.clone();
            move |open, details| {
                if !open {
                    assert_eq!(details.reason, MenuOpenChangeReason::ParentClose);
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    assert!(details.event.is_none());
                    order.borrow_mut().push("child");
                    if veto == "child" {
                        details.cancel();
                    }
                }
            }
        });
        let (mut view, controller) = fixture(
            cx,
            false,
            MenuOptions {
                items: vec![child.into()],
                dismissible: veto != "locked",
                on_dismiss_attempt: Some(Rc::new(|_| panic!("window blur must be silent"))),
                on_open_change: Some(Rc::new({
                    let order = order.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::WindowBlur);
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            order.borrow_mut().push("root");
                            if veto == "root" {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
        );
        let mut result = Box::pin(
            view.context()
                .update(|window, cx| controller.open(Default::default(), window, cx)),
        );
        view.keys("right");
        view.settle();
        let child = view.read(|_, window, cx| {
            assert!(window.is_window_active());
            controller.submenu(&["Detached menu", "more"], cx).unwrap()
        });
        assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
        view.context().deactivate_window();
        view.settle();
        let expected: &[&str] = match veto {
            "locked" => &[],
            "child" => &["child"],
            _ => &["child", "root"],
        };
        assert_eq!(*order.borrow(), expected);
        assert_eq!(controller.is_open(), veto != "none");
        assert_eq!((&mut result).now_or_never().is_none(), veto != "none");
        view.read(|host, window, cx| {
            assert!(!window.is_window_active());
            if veto == "root" {
                assert_eq!(host.menu.read(cx).highlighted().unwrap().value, "more");
            }
            assert_eq!(
                child.popup_element(cx).is_some(),
                matches!(veto, "locked" | "child")
            );
            assert!(
                !controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }
}

#[gpui::test]
fn only_full_menus_shield_the_page_and_keep_their_trigger_eligible(cx: &mut TestAppContext) {
    use crate::popups::Presentation::{Popover, Sheet};
    for presentation in [Popover, Sheet] {
        for modal in [
            None,
            Some(MenubarModal::None),
            Some(MenubarModal::Pointer),
            Some(MenubarModal::Full),
        ] {
            let full = modal.map_or(presentation == Sheet, |mode| mode == MenubarModal::Full);
            let (mut view, menu) = fixture(
                cx,
                false,
                MenuOptions {
                    presentation,
                    modal,
                    ..options()
                },
            );
            let (before, after, trigger) = view.read(|host, _, cx| {
                (
                    host.before.clone(),
                    host.after.clone(),
                    menu.trigger_element(cx).unwrap().focus,
                )
            });
            view.context().update(|w, cx| {
                before.focus(w, cx);
                drop(menu.open(
                    crate::menu::MenuOpenOptions {
                        focus: MenuInitialFocus::None,
                        ..Default::default()
                    },
                    w,
                    cx,
                ));
            });
            view.settle();
            let panel = view.read(|_, w, cx| {
                assert_eq!(w.focused(cx).is_none(), full, "{presentation:?} {modal:?}");
                assert_eq!(before.is_focused(w), !full);
                menu.popup_element(cx).unwrap().focus
            });
            for allowed in [&panel, &trigger, &panel] {
                view.context().update(|w, cx| allowed.focus(w, cx));
                view.settle();
                view.read(|_, w, _| assert!(allowed.is_focused(w)));
                view.context().update(|w, cx| after.focus(w, cx));
                view.settle();
                view.read(|_, w, _| {
                    assert_eq!(allowed.is_focused(w), full, "{presentation:?} {modal:?}");
                    assert_eq!(after.is_focused(w), !full);
                });
                assert!(menu.is_open());
            }
            view.context().update(|w, cx| panel.focus(w, cx));
            view.keys("escape");
            view.settle();
            assert!(!menu.is_open());
            view.read(|_, w, _| assert!(before.is_focused(w), "{presentation:?} {modal:?}"));
        }
    }
}

#[gpui::test]
fn full_owner_open_releases_page_focus_during_exit_and_captures_a_new_return_on_reversal(
    cx: &mut TestAppContext,
) {
    let (mut view, menu) = fixture_with_content(
        cx,
        false,
        MenuOptions {
            modal: Some(MenubarModal::Full),
            open: Some(false),
            exit_duration: Duration::from_millis(500),
            ..options()
        },
        None,
        true,
    );
    let (owner, before, after) =
        view.read(|host, _, _| (host.menu.clone(), host.before.clone(), host.after.clone()));
    for destination in [before, after] {
        view.context().update(|w, cx| destination.focus(w, cx));
        view.settle();
        view.read(|_, w, _| assert!(destination.is_focused(w)));
        owner.update(view.context(), |root, cx| {
            root.set_controlled_open(true, cx)
        });
        view.settle();
        assert!(menu.is_open());
        view.read(|_, w, cx| assert!(w.focused(cx).is_none()));
        owner.update(view.context(), |root, cx| {
            root.set_controlled_open(false, cx)
        });
        view.settle();
        view.read(|host, w, cx| {
            assert!(host.menu.read(cx).exit.is_some());
            assert!(destination.is_focused(w));
        });
    }
}

fn forwarded_key() -> InputEvent {
    InputEvent::Key(KeyDownEvent {
        keystroke: gpui::Keystroke::parse("ctrl-j").unwrap(),
        is_held: false,
        prefer_character_input: false,
    })
}

#[gpui::test]
fn forwarded_key_tab_uses_the_trigger_and_escape_skips_a_removed_origin(cx: &mut TestAppContext) {
    for key in ["tab", "shift-tab", "escape"] {
        let (mut view, controller) = fixture(cx, false, options());
        let origin = view.read(|host, _, _| host.before_panel.clone());
        view.context().update(|w, cx| {
            origin.focus(w, cx);
            assert!(controller.set_open(
                true,
                crate::menu::MenuChangeOptions {
                    event: Some(forwarded_key()),
                    ..Default::default()
                },
                w,
                cx
            ));
        });
        view.settle();
        view.read(|_, w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        if key == "escape" {
            view.root().clone().update(view.context(), |host, cx| {
                host.before_panel = cx.focus_handle().tab_stop(true);
                cx.notify();
            });
            view.settle();
            view.read(|_, w, _| assert!(!origin.is_rendered(w)));
        }
        view.keys(key);
        view.settle();
        assert!(!controller.is_open());
        view.read(|host, w, cx| {
            let expected = match key {
                "tab" => host.after.clone(),
                "shift-tab" => host.before.clone(),
                _ => controller.trigger_element(cx).unwrap().focus,
            };
            assert!(expected.is_focused(w), "{key}");
        });
    }
}

#[gpui::test]
fn forwarded_key_from_a_popover_prefers_the_menu_button_then_the_popup_origin(
    cx: &mut TestAppContext,
) {
    use crate::popups::{self, POPOVER_PRESET, PopupController};

    struct Page {
        popover: PopupController,
        opener: FocusHandle,
        panel: FocusHandle,
        field: FocusHandle,
        menu: Entity<Menu>,
    }

    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let field = self.field.clone();
            div()
                .child(div().track_focus(&self.opener).child("Outside"))
                .children(popups::popup_content(
                    &self.popover,
                    self.panel.clone(),
                    Default::default(),
                    window,
                    cx,
                    move |_| {
                        div()
                            .size(px(80.))
                            .child(div().track_focus(&field).child("Field"))
                    },
                ))
                .child(self.menu.clone())
        }
    }

    for (close_first, button) in [(false, true), (true, true), (false, false), (true, false)] {
        let controller = create_menu_controller();
        let popover = popups::create_popup(POPOVER_PRESET, None, None);
        let mut view = mount(cx, |window, cx| Page {
            popover: popover.clone(),
            opener: cx.focus_handle(),
            panel: cx.focus_handle(),
            field: cx.focus_handle().tab_stop(true),
            menu: cx.new(|cx| {
                let menu = Menu::from_options(
                    "Menu",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        ..options()
                    },
                    window,
                    cx,
                );
                if button {
                    menu
                } else {
                    menu.external_triggers()
                }
            }),
        });
        let (opener, field) = view.read(|host, _, _| (host.opener.clone(), host.field.clone()));
        view.context().update(|window, cx| {
            window.activate_window();
            opener.focus(window, cx);
            drop(popover.open(Default::default(), window, cx));
        });
        view.settle();
        view.context().update(|window, cx| {
            assert!(field.is_rendered(window));
            field.focus(window, cx);
            if close_first {
                assert!(popover.close(Default::default(), None, window, cx));
                if button {
                    opener.focus(window, cx);
                } else {
                    window.blur(cx);
                }
            }
            drop(controller.open(
                crate::menu::MenuOpenOptions {
                    event: Some(forwarded_key()),
                    anchor: Some(point(px(200.), px(150.)).into()),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        view.read(|_, w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        if !button && !close_first {
            // Moving to the independent Menu already dismissed the Popover on focus out.
            assert!(!popover.is_open());
            view.read(|_, w, _| assert!(!field.is_rendered(w)));
        }
        view.keys("escape");
        view.settle();
        assert!(!controller.is_open());
        view.read(|_, w, cx| {
            let target = if button {
                controller.trigger_element(cx).unwrap().focus
            } else {
                opener.clone()
            };
            assert!(
                target.is_focused(w),
                "close_first={close_first} button={button}"
            )
        });
    }
}
