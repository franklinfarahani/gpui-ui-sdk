use super::*;
use crate::menu::{
    MenuContent, MenuContentProps, MenuContextTrigger, MenuContextTriggerProps, MenuController,
    MenuFinalFocus, MenuOpenOptions, MenuOptions, MenuTrigger, MenuTriggerProps,
    create_menu_controller,
};
use crate::popups::Presentation;
use crate::shortcuts::{SHORTCUTS, bind_shortcuts};
use crate::testing::{Mounted, mount};
use futures_util::FutureExt;
use gpui::{Modifiers, TestAppContext};

struct Fixture {
    menu: Entity<Menu>,
    controller: MenuController,
    context_first: bool,
    button_mounted: bool,
    extra_button: bool,
    context_mounted: bool,
}

fn trigger_box(id: &'static str, open: bool) -> gpui::Div {
    div()
        .size(px(80.))
        .debug_selector(move || id.into())
        .when(open, |element| {
            element.child(
                div()
                    .size_full()
                    .debug_selector(move || format!("{id}-open")),
            )
        })
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(px(120.)).child(self.menu.clone());
        for context in [self.context_first, !self.context_first] {
            if context && self.context_mounted {
                row = row.child(
                    MenuContextTrigger::new(
                        MenuContextTriggerProps {
                            payload: Some("context".into()),
                            ..Default::default()
                        },
                        |state| trigger_box("mixed-context", state.open),
                    )
                    .bind("context", &self.controller, window, cx),
                );
            } else if !context && self.button_mounted {
                row = row.child(
                    MenuTrigger::new(
                        MenuTriggerProps {
                            payload: Some("button".into()),
                            shortcut: Some("ctrl+j".into()),
                            ..Default::default()
                        },
                        |state| trigger_box("mixed-button", state.open),
                    )
                    .bind("button", "Open menu", &self.controller, window, cx),
                );
            }
        }
        if self.extra_button {
            row = row.child(
                MenuTrigger::new(Default::default(), |state| trigger_box("extra", state.open))
                    .bind("extra", "Extra", &self.controller, window, cx),
            );
        }
        bind_shortcuts(row, SHORTCUTS(window, cx), |_, _| Default::default())
    }
}

fn mixed_triggers(
    cx: &mut TestAppContext,
    controller: &MenuController,
    mut options: MenuOptions,
    context_first: bool,
) -> Mounted<Fixture> {
    if options.items.is_empty() {
        options.items.push(MenuItem::action("copy", "Copy").into());
    }
    let mut view = mount(cx, |window, cx| Fixture {
        menu: cx.new(|cx| {
            Menu::from_options(
                "Mixed triggers",
                MenuOptions {
                    controller: Some(controller.clone()),
                    ..options
                },
                window,
                cx,
            )
            .external_triggers()
            .viewport(crate::menu::MenuViewport::new(|state| {
                assert_eq!(state.presentation, Presentation::Sheet);
                div().debug_selector(|| "mixed-viewport".into())
            }))
            .content(MenuContent::new(
                MenuContentProps {
                    final_focus: Some(MenuFinalFocus::Trigger),
                    ..Default::default()
                },
                |_| div().w(px(80.)),
            ))
        }),
        controller: controller.clone(),
        context_first,
        button_mounted: true,
        extra_button: false,
        context_mounted: true,
    });
    view.context().simulate_accessibility_activation();
    view.context().update(|window, _| window.activate_window());
    view.settle();
    view
}

#[gpui::test]
fn mixed_external_triggers_open_from_their_focused_elements(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let mut view = mixed_triggers(cx, &controller, MenuOptions::default(), false);
    let button = view.part("mixed-button").unwrap();
    let area = view.part("mixed-context").unwrap();
    let button_focus = view.context().update(|window, cx| {
        let part = controller.trigger_element(cx).unwrap();
        assert_eq!(part.bounds.center(), button);
        controller.focus_trigger(window, cx);
        assert!(part.focus.is_focused(window));
        part.focus
    });
    view.settle();
    view.keys("enter");
    view.settle();
    assert_eq!(view.part("mixed-button-open"), Some(button));
    assert_eq!(view.part("mixed-context-open"), None);
    assert_eq!(controller.get_payload(), Some("button".into()));

    view.keys("escape");
    view.settle();
    view.context().update(|window, cx| {
        assert!(button_focus.is_focused(window));
        window.focus_next(cx);
    });
    view.settle();
    view.keys("shift-f10");
    view.settle();
    assert_eq!(view.part("mixed-context-open"), Some(area));
    assert_eq!(view.part("mixed-button-open"), None);
    assert_eq!(controller.get_payload(), Some("context".into()));
    view.read(|fixture, _, cx| {
        assert_eq!(
            controller.trigger_element(cx).unwrap().bounds.center(),
            area
        );
        assert_eq!(fixture.menu.read(cx).highlighted().unwrap().value, "copy");
    });
}

fn change(view: &mut Mounted<Fixture>, edit: impl FnOnce(&mut Fixture)) {
    view.root().clone().update(view.context(), |fixture, cx| {
        edit(fixture);
        cx.notify();
    });
    view.settle();
}

fn press(view: &mut Mounted<Fixture>, at: Point<Pixels>, button: MouseButton) {
    view.context()
        .simulate_mouse_down(at, button, Modifiers::none());
    view.context()
        .simulate_mouse_up(at, button, Modifiers::none());
    view.settle();
}

fn watch(view: &mut Mounted<Fixture>) -> impl Future<Output = MenuResult> + Unpin + use<> {
    let controller = view.read(|f, _, _| f.controller.clone());
    view.context()
        .update(|window, cx| {
            controller.open(
                MenuOpenOptions {
                    focus: MenuInitialFocus::None,
                    ..Default::default()
                },
                window,
                cx,
            )
        })
        .boxed_local()
}

fn sheet() -> MenuOptions {
    MenuOptions {
        presentation: Presentation::Sheet,
        ..Default::default()
    }
}

#[gpui::test]
fn closed_button_removal_leaves_an_unselected_area_as_the_controller_anchor(
    cx: &mut TestAppContext,
) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        let button = view.part("mixed-button").unwrap();
        press(&mut view, button, MouseButton::Left);
        assert_eq!(view.part("mixed-button-open"), Some(button));
        view.keys("escape");
        view.settle();
        assert!(!controller.is_open());
        change(&mut view, |f| f.button_mounted = false);
        let area = view.part("mixed-context").unwrap();
        view.context().update(|window, cx| {
            let part = controller.trigger_element(cx).unwrap();
            assert_eq!(part.bounds.center(), area);
            controller.focus_trigger(window, cx);
            assert!(part.focus.is_focused(window));
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        assert_eq!(controller.anchor().unwrap().center(), area);
        assert_eq!(controller.get_payload(), None);
        assert_eq!(view.part("mixed-context-open"), None);
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(Presentation::Sheet)
        );
        press(&mut view, area, MouseButton::Left);
        assert!(controller.is_open());
        press(&mut view, area, MouseButton::Right);
        assert_eq!(view.part("mixed-context-open"), Some(area));
        assert_eq!(controller.get_payload(), Some("context".into()));
        assert!(view.part("mixed-viewport").is_some());
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(Presentation::Sheet)
        );
        press(&mut view, area, MouseButton::Left);
        assert!(!controller.is_open());
    }
}

#[gpui::test]
fn orphaned_key_does_not_fall_back_to_another_kind_on_controller_open(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        for context in [false, true] {
            let controller = create_menu_controller();
            let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
            let button = view.part("mixed-button").unwrap();
            let area = view.part("mixed-context").unwrap();
            if context {
                press(&mut view, area, MouseButton::Right);
            } else {
                press(&mut view, button, MouseButton::Left);
            }
            let mut result = watch(&mut view);
            change(&mut view, |f| {
                f.context_mounted = !context;
                f.button_mounted = context;
            });
            assert!(view.read(|_, _, cx| controller.trigger_element(cx).is_none()));
            assert_eq!(controller.is_open(), context);
            if context {
                assert!((&mut result).now_or_never().is_none());
                assert_eq!(controller.anchor().unwrap().origin, area);
                view.context().update(|_, cx| assert!(controller.hide(cx)));
                view.settle();
            }
            assert_eq!(
                result.now_or_never().unwrap().reason,
                PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
            );
            view.context()
                .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
            view.settle();
            assert!(controller.is_open());
            assert_eq!(controller.anchor(), None);
            assert_eq!(view.part("mixed-button-open"), None);
            assert_eq!(view.part("mixed-context-open"), None);
            assert_eq!(
                view.read(|_, _, cx| controller.presentation(cx)),
                Some(Presentation::Popover)
            );
        }
    }
}

#[gpui::test]
fn moving_focus_to_a_button_keeps_the_context_session_for_arrow_and_click(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        let area = view.part("mixed-context").unwrap();
        let button = view.part("mixed-button").unwrap();
        press(&mut view, button, MouseButton::Left);
        let button_focus = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
        view.keys("escape");
        view.settle();
        press(&mut view, area, MouseButton::Right);
        let mut result = watch(&mut view);
        for from_area in [false, true] {
            if from_area {
                view.context()
                    .update(|window, cx| controller.focus_trigger(window, cx));
                view.settle();
            }
            view.context().update(|window, cx| {
                if !from_area {
                    assert!(
                        controller
                            .popup_element(cx)
                            .unwrap()
                            .focus
                            .is_focused(window)
                    );
                }
                button_focus.focus(window, cx);
                assert!(button_focus.is_focused(window));
            });
            view.settle();
            assert!(controller.is_open());
            view.keys(if from_area { "enter" } else { "down" });
            view.settle();
            assert!((&mut result).now_or_never().is_none());
            if !from_area {
                assert_eq!(view.part("mixed-context-open"), Some(area));
                assert_eq!(controller.get_payload(), Some("context".into()));
                view.read(|f, _, cx| {
                    assert_eq!(f.menu.read(cx).highlighted().unwrap().value, "copy")
                });
            }
        }
        assert_eq!(view.part("mixed-button-open"), Some(button));
        assert_eq!(controller.get_payload(), Some("button".into()));
        assert_eq!(controller.anchor().unwrap().center(), button);
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(Presentation::Popover)
        );
    }
}

#[gpui::test]
fn unselected_fallback_prefers_the_remaining_button_even_after_an_earlier_area(
    cx: &mut TestAppContext,
) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        change(&mut view, |f| f.extra_button = true);
        let button = view.part("mixed-button").unwrap();
        press(&mut view, button, MouseButton::Left);
        view.keys("escape");
        view.settle();
        change(&mut view, |f| f.button_mounted = false);
        let extra = view.part("extra").unwrap();
        view.context().update(|window, cx| {
            assert_eq!(
                controller.trigger_element(cx).unwrap().bounds.center(),
                extra
            );
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        assert_eq!(view.part("extra-open"), Some(extra));
        assert_eq!(view.part("mixed-context-open"), None);
        assert_eq!(controller.anchor().unwrap().center(), extra);
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(Presentation::Sheet)
        );
    }
}

#[gpui::test]
fn initially_open_session_precedes_bindings_and_reopen_uses_the_selected_kind(
    cx: &mut TestAppContext,
) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(
            cx,
            &controller,
            MenuOptions {
                default_open: true,
                ..sheet()
            },
            context_first,
        );
        let first = view
            .part(if context_first {
                "mixed-context"
            } else {
                "mixed-button"
            })
            .unwrap();
        assert_eq!(
            view.part("mixed-context-open"),
            context_first.then_some(first)
        );
        assert_eq!(
            view.part("mixed-button-open"),
            (!context_first).then_some(first)
        );
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(Presentation::Sheet)
        );
        view.context().update(|window, cx| {
            assert_eq!(
                controller.trigger_element(cx).unwrap().bounds.center(),
                first
            );
            assert!(controller.hide(cx));
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        assert_eq!(
            view.read(|_, _, cx| controller.presentation(cx)),
            Some(if context_first {
                Presentation::Popover
            } else {
                Presentation::Sheet
            })
        );
    }
}

#[gpui::test]
fn shortcut_closes_the_area_before_opening_its_own_button(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        let area = view.part("mixed-context").unwrap();
        let button = view.part("mixed-button").unwrap();
        press(&mut view, area, MouseButton::Right);
        let result = watch(&mut view);
        press(&mut view, button, MouseButton::Right);
        assert_eq!(view.part("mixed-context-open"), Some(area));
        assert!(controller.is_open());
        view.context().update(|window, cx| {
            drop(controller.open(
                MenuOpenOptions {
                    focus: MenuInitialFocus::Popup,
                    ..Default::default()
                },
                window,
                cx,
            ))
        });
        view.settle();
        view.keys("ctrl-j");
        view.settle();
        let closed = result.now_or_never().unwrap();
        assert_eq!(
            closed.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Shortcut)
        );
        assert_eq!(closed.source, crate::kernel::ChangeSource::Keyboard);
        assert_eq!(controller.get_payload(), Some("context".into()));
        view.read(|_, window, cx| {
            let part = controller.trigger_element(cx).unwrap();
            assert_eq!(part.bounds.center(), area);
            assert!(part.focus.is_focused(window));
        });
        view.keys("ctrl-j");
        view.settle();
        assert_eq!(view.part("mixed-button-open"), Some(button));
        assert_eq!(controller.get_payload(), Some("button".into()));
        view.read(|f, window, cx| {
            assert_eq!(controller.presentation(cx), Some(Presentation::Sheet));
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            assert_eq!(f.menu.read(cx).highlighted().unwrap().value, "copy");
        });
    }
}

#[gpui::test]
fn secondary_press_reopens_at_area_but_primary_button_press_takes_over(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        let area = view.part("mixed-context").unwrap();
        let button = view.part("mixed-button").unwrap();
        let setting =
            |view: &mut Mounted<Fixture>| view.read(|_, _, cx| controller.modal_setting(cx));
        assert_eq!(setting(&mut view), Some(MenubarModal::Full));
        press(&mut view, button, MouseButton::Left);
        assert!(view.part("mixed-viewport").is_some());
        assert_eq!(setting(&mut view), Some(MenubarModal::Full));
        let result = watch(&mut view);
        press(&mut view, area, MouseButton::Right);
        let closed = result.now_or_never().unwrap();
        assert_eq!(
            closed.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
        );
        assert_eq!(closed.source, crate::kernel::ChangeSource::Mouse);
        assert_eq!(view.part("mixed-context-open"), Some(area));
        assert!(view.part("mixed-viewport").is_none());
        assert_eq!(setting(&mut view), Some(MenubarModal::Pointer));
        let mut current = watch(&mut view);
        assert!(view.read(|_, window, cx| {
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        }));
        press(&mut view, button, MouseButton::Left);
        assert!((&mut current).now_or_never().is_none());
        assert_eq!(view.part("mixed-button-open"), Some(button));
        assert_eq!(controller.get_payload(), Some("button".into()));
        assert!(view.part("mixed-viewport").is_none());
        assert_eq!(controller.anchor().unwrap().center(), button);
        view.read(|_, window, cx| {
            assert!(
                controller
                    .popup_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            assert_eq!(controller.presentation(cx), Some(Presentation::Popover));
            assert_eq!(controller.modal_setting(cx), Some(MenubarModal::Pointer));
        });
        view.keys("escape");
        view.settle();
        assert_eq!(setting(&mut view), Some(MenubarModal::Pointer));
        assert_eq!(
            current.now_or_never().unwrap().reason,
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
}

#[gpui::test]
fn context_reopen_returns_to_the_live_area_only_when_it_reuses_the_panel(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for (exit_ms, nested) in [(0, false), (320, false), (0, true), (320, true)] {
            let controller = create_menu_controller();
            let mut view = mixed_triggers(
                cx,
                &controller,
                MenuOptions {
                    modal: Some(MenubarModal::Full),
                    presentation,
                    items: vec![
                        MenuItem::submenu(
                            "more",
                            "More",
                            vec![MenuItem::action("copy", "Copy").into()],
                        )
                        .into(),
                    ],
                    exit_duration: Duration::from_millis(exit_ms),
                    ..Default::default()
                },
                false,
            );
            let button = view.part("mixed-button").unwrap();
            let area = view.part("mixed-context").unwrap();
            press(&mut view, button, MouseButton::Left);
            let result = watch(&mut view);
            if nested {
                let child = view
                    .read(|_, _, cx| controller.submenu(&["Mixed triggers", "more"], cx).unwrap());
                view.context()
                    .update(|w, cx| drop(child.open(Default::default(), w, cx)));
                view.settle();
                assert!(child.is_open());
            }
            view.context()
                .simulate_mouse_down(area, MouseButton::Right, Modifiers::none());
            view.settle();
            let closed = result.now_or_never().unwrap();
            assert_eq!(
                closed.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(view.part("mixed-context-open"), Some(area));
            view.read(|_, w, cx| {
                assert!(controller.popup_element(cx).unwrap().focus.is_focused(w))
            });
            view.context()
                .simulate_mouse_up(area, MouseButton::Right, Modifiers::none());
            view.settle();
            view.read(|_, w, cx| {
                let reused = presentation == Presentation::Popover && exit_ms > 0;
                let current = controller.trigger_element(cx).unwrap();
                assert_eq!(current.bounds.center(), area);
                assert_eq!(
                    current.focus.is_focused(w),
                    reused,
                    "{presentation:?} {exit_ms}"
                );
                assert_eq!(
                    controller.popup_element(cx).unwrap().focus.is_focused(w),
                    !reused
                );
            });
        }
    }
}

#[gpui::test]
fn full_menus_keep_only_the_selected_trigger_targetable(cx: &mut TestAppContext) {
    for (presentation, modal, frozen) in [
        (Presentation::Popover, Some(MenubarModal::Full), true),
        (Presentation::Sheet, None, true),
        (Presentation::Sheet, Some(MenubarModal::Pointer), false),
        (Presentation::Popover, None, false),
        (Presentation::Popover, Some(MenubarModal::None), false),
    ] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(
            cx,
            &controller,
            MenuOptions {
                presentation,
                modal,
                ..Default::default()
            },
            false,
        );
        change(&mut view, |f| f.extra_button = true);
        let button = view.part("mixed-button").unwrap();
        let extra = view.part("extra").unwrap();
        press(&mut view, button, MouseButton::Left);
        let mut result = watch(&mut view);
        view.context()
            .simulate_mouse_down(extra, MouseButton::Left, Modifiers::none());
        view.settle();
        assert_eq!(controller.is_open(), !frozen, "{presentation:?} {modal:?}");
        if frozen {
            let closed = result.now_or_never().unwrap();
            assert_eq!(
                closed.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::OutsidePress)
            );
            assert_eq!(closed.source, crate::kernel::ChangeSource::Mouse);
            assert_eq!(controller.get_payload(), Some("button".into()));
            view.read(|_, w, cx| assert!(w.focused(cx).is_none()));
        } else {
            assert!((&mut result).now_or_never().is_none());
            assert_eq!(view.part("extra-open"), Some(extra));
        }
        view.context()
            .simulate_mouse_up(extra, MouseButton::Left, Modifiers::none());
        view.settle();
        if frozen {
            view.read(|_, w, cx| {
                assert!(controller.trigger_element(cx).unwrap().focus.is_focused(w))
            });
            press(&mut view, extra, MouseButton::Left);
        }
        assert_eq!(view.part("extra-open"), Some(extra));
        press(&mut view, extra, MouseButton::Left);
        assert!(!controller.is_open());
    }
}

#[gpui::test]
fn veto_keeps_the_context_area_inert_until_the_page_thaws(cx: &mut TestAppContext) {
    for modal in [None, Some(MenubarModal::Pointer)] {
        let controller = create_menu_controller();
        let proposals = Rc::new(Cell::new(0));
        let mut view = mixed_triggers(
            cx,
            &controller,
            MenuOptions {
                modal,
                on_open_change: Some(Rc::new({
                    let proposals = proposals.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                            assert!(
                                matches!(&details.event, Some(InputEvent::MouseDown(e)) if e.button == MouseButton::Right)
                            );
                            proposals.set(proposals.get() + 1);
                            details.cancel();
                        }
                    }
                })),
                ..sheet()
            },
            false,
        );
        let button = view.part("mixed-button").unwrap();
        let area = view.part("mixed-context").unwrap();
        press(&mut view, button, MouseButton::Left);
        let mut result = watch(&mut view);
        press(&mut view, area, MouseButton::Right);
        assert_eq!(proposals.get(), 1);
        assert!((&mut result).now_or_never().is_none());
        assert_eq!(
            view.part("mixed-button-open"),
            modal.is_none().then_some(button)
        );
        assert_eq!(
            view.part("mixed-context-open"),
            modal.is_some().then_some(area)
        );
        assert_eq!(
            controller.get_payload(),
            Some(if modal.is_none() { "button" } else { "context" }.into())
        );
    }
}

#[gpui::test]
fn full_sheet_shields_the_inactive_context_trigger_during_a_held_press(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        let controller = create_menu_controller();
        let mut view = mixed_triggers(cx, &controller, sheet(), context_first);
        let button = view.part("mixed-button").unwrap();
        let area = view.part("mixed-context").unwrap();
        press(&mut view, area, MouseButton::Right);
        let context = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
        view.keys("escape");
        view.settle();
        view.context()
            .simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
        view.settle();
        view.context().update(|w, cx| context.focus(w, cx));
        view.settle();
        view.read(|_, w, cx| assert!(controller.popup_element(cx).unwrap().focus.is_focused(w)));
        view.keys("shift-f10");
        view.settle();
        assert_eq!(view.part("mixed-button-open"), Some(button));
        assert_eq!(view.part("mixed-context-open"), None);
        assert_eq!(controller.anchor().unwrap().center(), button);
        view.context()
            .simulate_mouse_up(button, MouseButton::Left, Modifiers::none());
        view.settle();
        assert!(controller.is_open());
    }
}

#[gpui::test]
fn held_button_release_survives_keyboard_context_takeover(cx: &mut TestAppContext) {
    for context_first in [false, true] {
        for (target, moved) in [
            ("mixed-button", false),
            ("menu-item-0", false),
            ("menu-item-0", true),
            ("mixed-context", true),
            ("mixed-button", true),
        ] {
            let controller = create_menu_controller();
            // Keep the outside press policy while allowing the context area to take focus.
            let mut view = mixed_triggers(
                cx,
                &controller,
                MenuOptions {
                    modal: Some(MenubarModal::Pointer),
                    ..sheet()
                },
                context_first,
            );
            let button = view.part("mixed-button").unwrap();
            let area = view.part("mixed-context").unwrap();
            press(&mut view, area, MouseButton::Right);
            let area_focus = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
            view.keys("escape");
            view.settle();
            view.context()
                .simulate_mouse_down(button, MouseButton::Left, Modifiers::none());
            view.settle();
            let mut result = watch(&mut view);
            view.context()
                .update(|window, cx| area_focus.focus(window, cx));
            view.settle();
            view.keys("shift-f10");
            view.settle();
            assert_eq!(view.part("mixed-context-open"), Some(area));
            assert_eq!(view.part("mixed-button-open"), None);
            assert_eq!(controller.anchor().unwrap().center(), area);
            assert_eq!(
                view.read(|_, _, cx| controller.presentation(cx)),
                Some(Presentation::Sheet)
            );
            assert!((&mut result).now_or_never().is_none());
            let release = view.part(target).unwrap();
            if moved {
                view.context()
                    .simulate_mouse_move(release, MouseButton::Left, Modifiers::none());
                view.settle();
            }
            view.context()
                .executor()
                .advance_clock(Duration::from_millis(200));
            view.context()
                .simulate_mouse_up(release, MouseButton::Left, Modifiers::none());
            view.settle();
            if target == "mixed-button" {
                assert!(controller.is_open());
                assert!(result.now_or_never().is_none());
            } else {
                let closed = result.now_or_never().unwrap();
                assert_eq!(closed.source, crate::kernel::ChangeSource::Mouse);
                assert_eq!(
                    closed.reason,
                    PopupResultReason::Closed(if target == "menu-item-0" {
                        MenuOpenChangeReason::ItemPress
                    } else {
                        MenuOpenChangeReason::TriggerRelease
                    })
                );
            }
        }
    }
}
