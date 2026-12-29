use super::pending_tests::announcement_regions;
use super::*;
use crate::kernel::ChangeSource;
use crate::menu::{
    MenuContent, MenuContentProps, MenuController, MenuFinalFocus, MenuOpenOptions, MenuOptions,
    MenuTrigger, MenuTriggerProps,
};
use crate::shortcuts::{SHORTCUTS, bind_shortcuts};
use futures_util::FutureExt;
use gpui::TestAppContext;

struct Host {
    menu: Entity<Menu>,
    controller: MenuController,
    outside: FocusHandle,
    shortcuts: Entity<Shortcuts>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root = div()
            .flex()
            .child(div().track_focus(&self.outside).child("Outside"))
            .child(self.menu.clone());
        for (label, keys) in [("First", "ctrl+j"), ("Second", "ctrl+k")] {
            root = root.child(
                MenuTrigger::new(
                    MenuTriggerProps {
                        payload: Some(label.into()),
                        shortcut: Some(keys.into()),
                        ..Default::default()
                    },
                    |state| div().size(px(60.)).child(state.label),
                )
                .bind(label, label, &self.controller, window, cx)
                .debug_selector(move || label.into()),
            );
        }
        bind_shortcuts(root, self.shortcuts.clone(), |_, _| Default::default())
    }
}

#[gpui::test]
fn detached_trigger_shortcuts_toggle_with_the_invoking_button_and_key(cx: &mut TestAppContext) {
    for controlled in [false, true] {
        for (closing_key, closing_letter) in [("ctrl-k", "k"), ("ctrl-j", "j")] {
            let controller = crate::menu::create_menu_controller();
            let veto = Rc::new(Cell::new(true));
            let opens = Rc::new(RefCell::new(Vec::new()));
            let payloads = Rc::new(RefCell::new(Vec::new()));
            let mut view = crate::testing::mount(cx, |window, cx| Host {
                controller: controller.clone(),
                outside: cx.focus_handle(),
                shortcuts: SHORTCUTS(window, cx),
                menu: cx.new(|cx| {
                    Menu::from_options(
                        "Detached",
                        MenuOptions {
                            controller: Some(controller.clone()),
                            open: controlled.then_some(false),
                            items: vec![
                                MenuItem::action("copy", "Copy").into(),
                                MenuItem::action("paste", "Paste").into(),
                            ],
                            on_open_change: Some(Rc::new({
                                let veto = veto.clone();
                                let opens = opens.clone();
                                move |open, details| {
                                    assert_eq!(details.reason, MenuOpenChangeReason::Shortcut);
                                    assert_eq!(details.source, ChangeSource::Keyboard);
                                    let Some(InputEvent::Key(event)) = &details.event else {
                                        panic!("expected the invoking keydown");
                                    };
                                    assert!(event.keystroke.modifiers.control);
                                    opens.borrow_mut().push((open, event.keystroke.key.clone()));
                                    if veto.get() {
                                        details.cancel();
                                    }
                                }
                            })),
                            on_payload_change: Some(Rc::new({
                                let payloads = payloads.clone();
                                move |payload, details| {
                                    assert_eq!(details.reason, MenuPayloadChangeReason::Shortcut);
                                    assert_eq!(details.source, ChangeSource::Keyboard);
                                    let Some(InputEvent::Key(event)) = &details.event else {
                                        panic!("expected the payload's invoking keydown");
                                    };
                                    assert_eq!(event.keystroke.key, "k");
                                    payloads.borrow_mut().push(payload.cloned());
                                }
                            })),
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                    .external_triggers()
                }),
            });
            let (outside, menu) = view.read(|host, _, _| (host.outside.clone(), host.menu.clone()));
            let second = view.part("Second").unwrap();
            view.context().update(|window, cx| {
                window.activate_window();
                outside.focus(window, cx);
            });
            view.settle();
            view.keys("ctrl-k");
            view.settle();
            assert_eq!(*opens.borrow(), [(true, "k".into())]);
            assert!(!controller.is_open());
            assert_eq!(controller.get_payload(), None);
            assert!(view.read(|_, window, _| outside.is_focused(window)));

            veto.set(false);
            view.keys("ctrl-k");
            view.settle();
            if controlled {
                assert!(!controller.is_open());
                assert!(view.read(|_, window, _| outside.is_focused(window)));
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
                view.settle();
            }
            assert!(controller.is_open());
            assert_eq!(controller.get_payload(), Some("Second".into()));
            assert_eq!(
                *payloads.borrow(),
                [Some("Second".into()), None, Some("Second".into())]
            );
            assert!(controller.anchor().unwrap().contains(&second));
            view.read(|_, window, cx| {
                assert!(menu.read(cx).focus.is_focused(window));
                assert_eq!(menu.read(cx).highlighted().unwrap().value, "copy");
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
            view.keys(closing_key);
            view.settle();
            assert!(controller.is_open());
            assert!(result.as_mut().now_or_never().is_none());
            assert_eq!(controller.get_payload(), Some("Second".into()));
            assert!(controller.anchor().unwrap().contains(&second));
            assert!(view.read(|_, window, cx| menu.read(cx).focus.is_focused(window)));

            veto.set(false);
            view.keys(closing_key);
            view.settle();
            if controlled {
                assert!(controller.is_open());
                assert!(result.as_mut().now_or_never().is_none());
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(false, cx)
                });
                view.settle();
            }
            assert!(!controller.is_open());
            let result = result.now_or_never().unwrap();
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::Shortcut)
            );
            assert_eq!(result.source, ChangeSource::Keyboard);
            assert_eq!(result.return_value, None);
            view.read(|_, window, cx| {
                let opener = controller.trigger_element(cx).unwrap();
                assert!(opener.bounds.contains(&second));
                assert!(outside.is_focused(window));
            });
            assert_eq!(
                *opens.borrow(),
                [
                    (true, "k".into()),
                    (true, "k".into()),
                    (false, closing_letter.into()),
                    (false, closing_letter.into())
                ]
            );
        }
    }
}

struct DetachedMenubar {
    options: crate::menubar::MenubarOptions,
    menus: [(Entity<Menu>, MenuController); 2],
    outside: FocusHandle,
    shortcuts: Entity<Shortcuts>,
}

impl Render for DetachedMenubar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = crate::menubar::Menubar::from_options(self.options.clone()).flex();
        for ((menu, controller), (label, keys, disabled)) in self
            .menus
            .iter()
            .zip([("File", "ctrl+j", true), ("Edit", "ctrl+k", false)])
        {
            bar = bar.child(menu.clone()).child(
                MenuTrigger::new(
                    MenuTriggerProps {
                        disabled,
                        payload: Some(label.into()),
                        shortcut: Some(keys.into()),
                        ..Default::default()
                    },
                    |state| div().size(px(60.)).child(state.label),
                )
                .bind(label, label, controller, window, cx)
                .debug_selector(move || label.into()),
            );
        }
        bind_shortcuts(
            div()
                .child(bar)
                .child(div().track_focus(&self.outside).child("Outside")),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
}

#[gpui::test]
fn detached_menubar_shortcuts_follow_live_disabled_state_and_roving(cx: &mut TestAppContext) {
    cx.update(|cx| crate::platform::set_platform(cx, ShortcutPlatform::Other));
    let bar = crate::menubar::create_menubar_controller();
    let mut view = crate::testing::mount(cx, |window, cx| DetachedMenubar {
        options: crate::menubar::MenubarOptions {
            controller: Some(bar.clone()),
            disabled: true,
            ..Default::default()
        },
        menus: ["File", "Edit"].map(|label| {
            let controller = crate::menu::create_menu_controller();
            let menu = cx.new(|cx| {
                Menu::from_options(
                    label,
                    MenuOptions {
                        controller: Some(controller.clone()),
                        items: vec![MenuItem::action("first", "First").into()],
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .external_triggers()
            });
            (menu, controller)
        }),
        outside: cx.focus_handle(),
        shortcuts: SHORTCUTS(window, cx),
    });
    let [(_, file), (edit_menu, edit)] = view.read(|host, _, _| host.menus.clone());
    let outside = view.read(|host, _, _| host.outside.clone());
    view.context().update(|window, cx| {
        window.activate_window();
        outside.focus(window, cx);
    });
    view.settle();
    view.keys("ctrl-k");
    view.settle();
    assert!(!edit.is_open());
    assert!(view.read(|_, window, _| outside.is_focused(window)));

    let root = view.root().clone();
    root.update(view.context(), |host, cx| {
        host.options.disabled = false;
        cx.notify();
    });
    view.settle();
    view.keys("ctrl-k");
    view.settle();
    assert!(bar.is_open());
    assert!(edit.is_open());
    assert_eq!(edit.get_payload(), Some("Edit".into()));
    assert!(edit.anchor().unwrap().contains(&view.part("Edit").unwrap()));
    view.read(|_, window, cx| {
        assert!(edit_menu.read(cx).focus.is_focused(window));
        assert_eq!(edit_menu.read(cx).highlighted().unwrap().value, "first");
    });
    view.keys("ctrl-k");
    view.settle();
    assert!(!bar.is_open());
    assert!(!edit.is_open());
    assert!(view.read(|_, window, _| outside.is_focused(window)));

    view.context().update(|window, cx| edit.focus(window, cx));
    view.keys("left");
    view.settle();
    assert!(
        view.read(|_, window, cx| { file.trigger_element(cx).unwrap().focus.is_focused(window) })
    );
    view.keys("ctrl-j down");
    view.settle();
    assert!(!file.is_open());
    assert!(!bar.is_open());
    view.keys("right");
    view.settle();
    assert!(
        view.read(|_, window, cx| { edit.trigger_element(cx).unwrap().focus.is_focused(window) })
    );
}

struct Page {
    menu: Entity<Menu>,
    controller: MenuController,
    outside: FocusHandle,
    final_target: Option<FocusHandle>,
    button: Option<(MenuController, MenuTriggerProps)>,
    show: bool,
    bar: Option<crate::menubar::MenubarOptions>,
    panel: Option<FocusHandle>,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().child(div().track_focus(&self.outside).child("Outside"));
        if self.show {
            content = if let Some(options) = &self.bar {
                content.child(
                    crate::menubar::Menubar::from_options(options.clone()).child(self.menu.clone()),
                )
            } else {
                content.child(self.menu.clone())
            };
            if let Some((controller, props)) = &self.button {
                content = content.child(
                    MenuTrigger::new(props.clone(), |s| div().child(s.label))
                        .bind("file", "File", controller, window, cx),
                );
            }
        }
        if let Some(panel) = &self.panel {
            content = div().child(crate::platform::bind_dialog_layer(
                content.id("dialog").track_focus(panel),
                true,
                crate::platform::DialogLayer {
                    panel: Some(panel.clone()),
                    ..Default::default()
                },
                Rc::new(|_| true),
                |_, _, _, _| {},
            ));
        }
        if let Some(final_target) = &self.final_target {
            content = content.child(div().track_focus(final_target).child("Final target"));
        }
        bind_shortcuts(
            content.child(crate::platform::prepare_announcements(window, cx)),
            SHORTCUTS(window, cx),
            |_, _| Default::default(),
        )
    }
}

fn page(
    cx: &mut TestAppContext,
    detached: bool,
    chord: Option<&'static str>,
    options: MenuOptions,
) -> crate::testing::Mounted<Page> {
    page_with_final_focus(cx, detached, chord, options, false)
}

fn page_with_final_focus(
    cx: &mut TestAppContext,
    detached: bool,
    chord: Option<&'static str>,
    options: MenuOptions,
    explicit_final_focus: bool,
) -> crate::testing::Mounted<Page> {
    cx.update(|cx| crate::platform::set_platform(cx, ShortcutPlatform::Other));
    let mut view = crate::testing::mount(cx, |window, cx| {
        let controller = crate::menu::create_menu_controller();
        let final_target = explicit_final_focus.then(|| cx.focus_handle());
        let props = MenuTriggerProps {
            shortcut: chord.map(Into::into),
            payload: Some("Initial".into()),
            ..Default::default()
        };
        Page {
            menu: cx.new(|cx| {
                let menu = Menu::from_options(
                    "File",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        ..options
                    },
                    window,
                    cx,
                );
                let menu = if let Some(target) = &final_target {
                    menu.content(MenuContent::new(
                        MenuContentProps {
                            final_focus: Some(MenuFinalFocus::Handle(target.clone())),
                            ..Default::default()
                        },
                        |_| div(),
                    ))
                } else {
                    menu
                };
                if detached {
                    menu.external_triggers()
                } else {
                    menu.trigger(
                        MenuTrigger::new(props.clone(), |s| div().child(s.label)),
                        window,
                        cx,
                    )
                }
            }),
            controller: controller.clone(),
            outside: cx.focus_handle(),
            final_target,
            button: detached.then_some((controller, props)),
            show: true,
            bar: None,
            panel: None,
        }
    });
    let outside = view.read(|page, _, _| page.outside.clone());
    view.context().update(|window, cx| {
        window.activate_window();
        outside.focus(window, cx);
    });
    view.settle();
    view
}

fn change(
    view: &mut crate::testing::Mounted<Page>,
    update: impl FnOnce(&mut Page, &mut Context<Page>),
) {
    view.root().clone().update(view.context(), |page, cx| {
        update(page, cx);
        cx.notify();
    });
    view.settle();
}

fn aria_keys(view: &mut crate::testing::Mounted<Page>, role: &str) -> Value {
    view.accessibility_tree().unwrap()["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .find(|aria| aria["label"] == "File" && aria["role"] == role)
        .unwrap()["keyboard_shortcut"]
        .clone()
}

fn save(actions: Rc<Cell<usize>>) -> MenuOptions {
    let mut save = MenuItem::action("save", "Save");
    save.shortcut = Some("mod+s".into());
    MenuOptions {
        items: vec![save.into()],
        on_action: Some(Rc::new(move |value, details| {
            assert_eq!(value.as_str(), "save");
            assert_eq!(details.source, ChangeSource::Keyboard);
            assert!(details.event.is_none());
            actions.set(actions.get() + 1);
            None
        })),
        ..Default::default()
    }
}

#[gpui::test]
fn closed_menu_runs_data_shortcuts_and_a_live_trigger_chord(cx: &mut TestAppContext) {
    let actions = Rc::new(Cell::new(0));
    let mut view = page(cx, true, None, save(actions.clone()));
    let menu = view.read(|page, _, _| page.menu.clone());
    change(&mut view, |page, _| {
        page.button.as_mut().unwrap().1.shortcut = Some("mod+f".into())
    });
    view.keys("ctrl-s");
    assert_eq!(actions.get(), 1);
    assert!(!menu.read_with(view.context(), |menu, _| menu.is_open()));
    view.keys("ctrl-f");
    view.settle();
    assert!(menu.read_with(view.context(), |menu, _| menu.is_open()));
    assert_eq!(aria_keys(&mut view, "Button"), "Control+F");
    view.keys("ctrl-s");
    assert_eq!(actions.get(), 2);
    assert!(menu.read_with(view.context(), |menu, _| menu.is_open()));
    view.keys("ctrl-f");
    view.settle();
    let registry = view.context().update(|window, cx| SHORTCUTS(window, cx));
    let fallback = Rc::new(Cell::new(0));
    let id = registry.update(view.context(), |registry, _| {
        let fallback = fallback.clone();
        registry.register(
            "ctrl+j",
            move |_, _, _| fallback.set(fallback.get() + 1),
            Default::default(),
        )
    });
    change(&mut view, |page, _| {
        let props = &mut page.button.as_mut().unwrap().1;
        props.shortcut = Some("ctrl+j".into());
        props.disabled = true;
    });
    assert_eq!(aria_keys(&mut view, "Button"), "Control+J");
    view.keys("ctrl-f ctrl-j");
    assert_eq!(fallback.get(), 0);
    assert!(!menu.read_with(view.context(), |menu, _| menu.is_open()));
    change(&mut view, |page, _| {
        let props = &mut page.button.as_mut().unwrap().1;
        props.disabled = false;
        props.payload = Some("Updated".into());
    });
    view.keys("ctrl-j");
    view.settle();
    assert_eq!(
        menu.read_with(view.context(), |menu, _| menu.get_payload()),
        Some("Updated".into())
    );
    view.keys("ctrl-j");
    view.settle();
    change(&mut view, |page, _| page.button = None);
    let outside = view.read(|page, _, _| page.outside.clone());
    view.context()
        .update(|window, cx| outside.focus(window, cx));
    view.keys("ctrl-j ctrl-s");
    assert_eq!(fallback.get(), 1);
    assert_eq!(actions.get(), 2);
    registry.update(view.context(), |registry, _| registry.unregister(id));
    view.context().update(|window, cx| {
        assert!(
            SHORTCUTS(window, cx)
                .read(cx)
                .list(Default::default())
                .is_empty()
        )
    });
}

#[gpui::test]
fn inline_trigger_shortcut_toggles_and_respects_live_disabling(cx: &mut TestAppContext) {
    let proposals = Rc::new(RefCell::new(Vec::new()));
    let mut view = page(
        cx,
        false,
        Some("ctrl+f"),
        MenuOptions {
            on_open_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |open, details| {
                    assert_eq!(details.reason, MenuOpenChangeReason::Shortcut);
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    assert!(
                        matches!(&details.event, Some(InputEvent::Key(e)) if e.keystroke.key == "f")
                    );
                    proposals.borrow_mut().push(open);
                }
            })),
            ..save(Rc::default())
        },
    );
    let menu = view.read(|page, _, _| page.menu.clone());
    view.keys("ctrl-f");
    view.settle();
    view.read(|_, window, cx| {
        assert!(menu.read(cx).focus.is_focused(window));
        assert_eq!(menu.read(cx).highlighted().unwrap().value, "save");
    });
    view.keys("ctrl-f");
    view.settle();
    assert_eq!(*proposals.borrow(), [true, false]);
    menu.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(true, cx)
    });
    view.settle();
    assert_eq!(aria_keys(&mut view, "Button"), "Control+F");
    view.keys("ctrl-f");
    menu.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(false, cx)
    });
    change(&mut view, |page, _| {
        page.bar = Some(crate::menubar::MenubarOptions {
            disabled: true,
            ..Default::default()
        })
    });
    assert_eq!(aria_keys(&mut view, "MenuItem"), "Control+F");
    view.keys("ctrl-f");
    assert_eq!(*proposals.borrow(), [true, false]);
    change(&mut view, |page, _| {
        page.bar.as_mut().unwrap().disabled = false
    });
    view.keys("ctrl-f");
    view.settle();
    assert_eq!(*proposals.borrow(), [true, false, true]);
}

#[gpui::test]
fn registered_trigger_shortcut_returns_focus_to_the_opening_location(cx: &mut TestAppContext) {
    use crate::popups::Presentation::{Popover, Sheet};

    for presentation in [Popover, Sheet] {
        for detached in [false, true] {
            for controlled in [false, true] {
                for explicit_final_focus in [false, true] {
                    let mut view = page_with_final_focus(
                        cx,
                        detached,
                        Some("ctrl+f"),
                        MenuOptions {
                            presentation,
                            open: controlled.then_some(false),
                            ..save(Rc::default())
                        },
                        explicit_final_focus,
                    );
                    let (menu, controller, outside, trigger, final_target) =
                        view.read(|page, _, cx| {
                            (
                                page.menu.clone(),
                                page.controller.clone(),
                                page.outside.clone(),
                                page.controller.trigger_element(cx).unwrap().focus,
                                page.final_target.clone(),
                            )
                        });

                    for origin in [&outside, &trigger] {
                        view.context().update(|window, cx| origin.focus(window, cx));
                        view.keys("ctrl-f");
                        view.settle();
                        if controlled {
                            assert!(!controller.is_open());
                            assert!(view.read(|_, window, _| origin.is_focused(window)));
                            menu.update(view.context(), |menu, cx| {
                                menu.set_controlled_open(true, cx)
                            });
                            view.settle();
                        }
                        assert!(controller.is_open());
                        let panel = view.read(|_, window, cx| {
                            let panel = controller.popup_element(cx).unwrap().focus;
                            assert!(panel.is_focused(window));
                            assert_eq!(menu.read(cx).highlighted().unwrap().value, "save");
                            panel
                        });

                        view.keys("escape");
                        view.settle();
                        if controlled {
                            assert!(controller.is_open());
                            assert!(view.read(|_, window, _| panel.is_focused(window)));
                            menu.update(view.context(), |menu, cx| {
                                menu.set_controlled_open(false, cx)
                            });
                            view.settle();
                        }
                        assert!(!controller.is_open());
                        let expected = final_target.as_ref().unwrap_or(origin);
                        assert!(view.read(|_, window, _| expected.is_focused(window)));
                    }
                }
            }
        }
    }
}

#[gpui::test]
fn menu_shortcut_conflicts_follow_registration_order(cx: &mut TestAppContext) {
    for detached in [false, true] {
        for item_shortcuts in [true, false] {
            let actions = Rc::new(Cell::new(0));
            let mut view = page(
                cx,
                detached,
                Some("mod+s"),
                MenuOptions {
                    item_shortcuts,
                    ..save(actions.clone())
                },
            );
            view.keys("ctrl-s");
            view.settle();
            assert_eq!(actions.get(), usize::from(item_shortcuts));
            assert_eq!(
                view.read(|page, _, cx| page.menu.read(cx).is_open()),
                !item_shortcuts
            );
            if detached && item_shortcuts {
                change(&mut view, |page, _| {
                    page.button.as_mut().unwrap().1.shortcut = None
                });
                assert!(aria_keys(&mut view, "Button").is_null());
                change(&mut view, |page, _| {
                    page.button.as_mut().unwrap().1.shortcut = Some("ctrl+s".into())
                });
                view.keys("ctrl-s");
                view.settle();
                assert!(view.read(|page, _, cx| page.menu.read(cx).is_open()));
                assert_eq!(actions.get(), 1);
            }
        }
    }
}

#[gpui::test]
fn an_active_dialog_blocks_an_outside_final_target_until_its_layer_leaves(cx: &mut TestAppContext) {
    let mut view = page_with_final_focus(cx, true, Some("ctrl+f"), save(Rc::default()), true);
    for modal in [true, false] {
        change(&mut view, |page, cx| {
            page.panel = modal.then(|| cx.focus_handle())
        });
        view.keys("ctrl-f");
        view.settle();
        assert!(view.read(|page, _, _| page.controller.is_open()));
        view.keys("escape");
        view.settle();
        view.read(|page, window, cx| {
            assert!(!page.controller.is_open());
            let expected = if modal {
                page.controller.trigger_element(cx).unwrap().focus
            } else {
                page.final_target.clone().unwrap()
            };
            assert!(expected.is_focused(window));
        });
    }
}

#[gpui::test]
fn menu_shortcuts_belong_to_the_trigger_dialog_layer(cx: &mut TestAppContext) {
    for detached in [false, true] {
        let actions = Rc::new(Cell::new(0));
        let mut view = page(cx, detached, Some("ctrl+f"), save(actions.clone()));
        view.context().update(|window, cx| {
            SHORTCUTS(window, cx).update(cx, |registry, _| {
                registry.register(
                    "ctrl+b",
                    |_, _, _| panic!("background shortcut"),
                    Default::default(),
                )
            });
        });
        change(&mut view, |page, cx| page.panel = Some(cx.focus_handle()));
        view.read(|page, window, _| assert!(page.outside.is_focused(window)));
        view.keys("ctrl-b ctrl-s ctrl-f");
        view.settle();
        assert_eq!(actions.get(), 1);
        assert!(view.read(|page, _, cx| page.menu.read(cx).is_open()));
        view.keys("ctrl-f");
        view.settle();
        assert!(!view.read(|page, _, cx| page.menu.read(cx).is_open()));
        view.read(|page, window, cx| {
            assert!(
                page.controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
        change(&mut view, |page, _| page.show = false);
        view.context().update(|window, cx| {
            let registry = SHORTCUTS(window, cx);
            assert_eq!(registry.read(cx).list(Default::default()).len(), 1);
        });
        change(&mut view, |page, _| page.show = true);
        let outside = view.read(|page, _, _| page.outside.clone());
        view.context()
            .update(|window, cx| outside.focus(window, cx));
        view.keys("ctrl-s");
        assert_eq!(actions.get(), 2);
    }
}

#[gpui::test]
fn registered_root_shortcut_preserves_scope_and_focus_on_veto(cx: &mut TestAppContext) {
    let veto = Rc::new(Cell::new(true));
    let mut view = page(
        cx,
        false,
        None,
        MenuOptions {
            on_open_change: Some(Rc::new({
                let veto = veto.clone();
                move |_, details| {
                    assert_eq!(details.reason, MenuOpenChangeReason::Shortcut);
                    if veto.get() {
                        details.cancel()
                    }
                }
            })),
            ..save(Rc::default())
        },
    );
    let (menu, outside) = view.read(|page, _, _| (page.menu.clone(), page.outside.clone()));
    let registry = view.context().update(|window, cx| SHORTCUTS(window, cx));
    menu.update(view.context(), |menu, cx| {
        menu.register_shortcut(
            &["File"],
            "ctrl+f",
            ShortcutPlatform::Other,
            &registry,
            ShortcutOptions {
                scope: Some("files".into()),
                ..Default::default()
            },
            cx,
        )
        .unwrap();
    });
    view.keys("ctrl-f");
    assert!(!view.read(|_, _, cx| menu.read(cx).is_open()));
    registry.update(view.context(), |registry, _| {
        registry.set_scope("files", true)
    });
    view.keys("ctrl-f");
    view.settle();
    assert!(view.read(|_, window, _| outside.is_focused(window)));
    veto.set(false);
    view.keys("ctrl-f");
    view.settle();
    assert!(view.read(|_, _, cx| menu.read(cx).is_open()));
    registry.update(view.context(), |registry, _| {
        registry.set_scope("files", false)
    });
    view.keys("ctrl-f");
    assert!(view.read(|_, _, cx| menu.read(cx).is_open()));
    registry.update(view.context(), |registry, _| {
        registry.set_scope("files", true)
    });
    view.keys("ctrl-f");
    assert!(!view.read(|_, _, cx| menu.read(cx).is_open()));
}

#[gpui::test]
fn menu_trigger_shortcuts_follow_the_current_button_owner(cx: &mut TestAppContext) {
    let old_actions = Rc::new(Cell::new(0));
    let new_actions = Rc::new(Cell::new(0));
    let mut view = page(cx, true, Some("ctrl+f"), save(old_actions.clone()));
    let original = view.read(|page, _, _| page.menu.clone());
    let controller = crate::menu::create_menu_controller();
    let other = view.context().update(|window, cx| {
        cx.new(|cx| {
            Menu::from_options(
                "Other",
                MenuOptions {
                    controller: Some(controller.clone()),
                    ..save(new_actions.clone())
                },
                window,
                cx,
            )
            .external_triggers()
        })
    });
    change(&mut view, |page, _| {
        page.button.as_mut().unwrap().0 = controller.clone();
        page.menu = other.clone();
    });
    view.keys("ctrl-s ctrl-f");
    view.settle();
    assert_eq!(old_actions.get(), 0);
    assert_eq!(new_actions.get(), 1);
    assert!(controller.is_open());
    assert!(!original.read_with(view.context(), |menu, _| menu.is_open()));
    view.context().update(|window, cx| {
        assert_eq!(
            SHORTCUTS(window, cx)
                .read(cx)
                .list(Default::default())
                .len(),
            2
        );
    });
}

fn shortcut_event(keys: &'static str) -> KeyDownEvent {
    KeyDownEvent {
        keystroke: gpui::Keystroke::parse(keys).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

#[gpui::test]
fn disabled_submenu_releases_its_shortcut_to_the_root(cx: &mut TestAppContext) {
    for (detached, chord) in [
        (true, Some("ctrl+s")),
        (false, Some("ctrl+s")),
        (false, None),
    ] {
        let actions = Rc::new(Cell::new(0));
        let mut options = save(actions.clone());
        options.items = vec![MenuItem::submenu("more", "More", options.items).into()];
        let mut view = page(cx, detached, chord, options);
        let menu = view.read(|page, _, _| page.menu.clone());
        let registry = view.context().update(|window, cx| SHORTCUTS(window, cx));
        if chord.is_none() {
            // Mount the data shortcut after its explicit fallback in the same layer.
            change(&mut view, |page, _| page.show = false);
            menu.update(view.context(), |menu, cx| {
                menu.register_shortcut(
                    &["File"],
                    "ctrl+s",
                    ShortcutPlatform::Other,
                    &registry,
                    Default::default(),
                    cx,
                )
                .unwrap();
            });
            change(&mut view, |page, _| page.show = true);
        }

        let event = shortcut_event("ctrl-s");
        for disabled in [false, true, false] {
            let dispatch = |window: &mut Window, cx: &mut App| {
                let before = actions.get();
                let was_open = menu.read(cx).is_open();
                assert!(Shortcuts::dispatch(
                    &registry,
                    &event,
                    Default::default(),
                    window,
                    cx,
                ));
                assert_eq!(actions.get(), before + usize::from(!disabled));
                assert_eq!(menu.read(cx).is_open(), was_open ^ disabled);
                assert_eq!(
                    registry.read(cx).list(Default::default()).len(),
                    1 + usize::from(!disabled)
                );
            };
            view.context().update(|window, cx| {
                menu.update(cx, |menu, cx| {
                    assert!(menu.set_submenu_disabled(&["File", "more"], disabled, cx));
                });
                dispatch(window, cx);
            });
            view.settle();
            let before = actions.get();
            view.keys("ctrl-s");
            view.settle();
            assert_eq!(actions.get(), before + usize::from(!disabled));
            view.read(|_, _, cx| {
                assert!(!menu.read(cx).is_open());
                assert_eq!(
                    registry.read(cx).list(Default::default()).len(),
                    1 + usize::from(!disabled)
                );
            });
        }
    }
}

#[gpui::test]
fn nested_shortcuts_match_a_fresh_mount_without_a_trigger_chord(cx: &mut TestAppContext) {
    let mount = |cx: &mut TestAppContext, outer, inner| {
        let actions = Rc::new(Cell::new(0));
        let mut options = save(actions.clone());
        let mut more = MenuItem::submenu("more", "More", options.items);
        more.disabled = inner;
        let group = MenuEntry::Group(None, vec![more.into()]);
        let mut tools = MenuItem::submenu("tools", "Tools", vec![group]);
        tools.disabled = outer;
        options.items = vec![tools.into()];
        let mut view = page(cx, true, None, options);
        change(&mut view, |page, cx| page.panel = Some(cx.focus_handle()));
        (view, actions)
    };
    let dispatch = |actions: &Cell<usize>, window: &mut Window, cx: &mut App| {
        let registry = SHORTCUTS(window, cx);
        let before = actions.get();
        let handled = Shortcuts::dispatch(
            &registry,
            &shortcut_event("ctrl-s"),
            Default::default(),
            window,
            cx,
        );
        let keys = registry
            .read(cx)
            .list(Default::default())
            .into_iter()
            .map(|info| info.keys)
            .collect::<Vec<_>>();
        (handled, actions.get() - before, keys)
    };
    let (mut view, actions) = mount(cx, true, true);
    let menu = view.read(|page, _, _| page.menu.clone());
    for (outer, inner) in [
        (true, false),
        (false, false),
        (false, true),
        (true, true),
        (false, true),
        (false, false),
        (true, false),
    ] {
        let (mut fresh, fresh_actions) = mount(cx, outer, inner);
        let expected = fresh
            .context()
            .update(|window, cx| dispatch(&fresh_actions, window, cx));
        if outer || inner {
            assert_eq!(expected, (false, 0, vec![]));
        } else {
            assert_eq!(expected, (true, 1, vec!["mod+s".to_string()]));
        }
        view.context().update(|window, cx| {
            menu.update(cx, |menu, cx| {
                assert!(menu.set_submenu_disabled(&["File", "tools"], outer, cx));
                assert!(menu.set_submenu_disabled(&["File", "tools", "more"], inner, cx));
            });
            assert_eq!(dispatch(&actions, window, cx), expected);
        });
        view.settle();
        view.context()
            .update(|window, cx| assert_eq!(dispatch(&actions, window, cx), expected));
    }
    change(&mut view, |page, _| page.button = None);
    view.context().update(|window, cx| {
        menu.update(cx, |menu, cx| {
            assert!(menu.set_submenu_disabled(&["File", "tools"], false, cx));
        });
        assert_eq!(dispatch(&actions, window, cx), (false, 0, vec![]));
    });
}

#[gpui::test]
fn changing_data_refreshes_only_item_registrations_on_each_trigger(cx: &mut TestAppContext) {
    let actions = Rc::new(Cell::new(0));
    let mut options = save(actions.clone());
    let mut item = MenuItem::action("other", "Other");
    item.shortcut = Some("ctrl+o".into());
    options
        .items
        .push(MenuItem::submenu("more", "More", vec![item.into()]).into());
    let controller = crate::menu::create_menu_controller();
    options.controller = Some(controller.clone());
    cx.update(|cx| crate::platform::set_platform(cx, ShortcutPlatform::Other));
    let mut view = crate::testing::mount(cx, |window, cx| Host {
        controller,
        outside: cx.focus_handle(),
        shortcuts: SHORTCUTS(window, cx),
        menu: cx.new(|cx| Menu::from_options("File", options, window, cx).external_triggers()),
    });
    view.settle();
    let (menu, registry) = view.read(|host, _, _| (host.menu.clone(), host.shortcuts.clone()));
    let list = |cx: &App| {
        registry
            .read(cx)
            .list(Default::default())
            .into_iter()
            .map(|info| info.keys)
            .collect::<Vec<_>>()
    };
    view.context().update(|window, cx| {
        assert_eq!(
            list(cx),
            ["ctrl+j", "mod+s", "ctrl+o", "ctrl+k", "mod+s", "ctrl+o"]
        );
        registry.update(cx, |registry, _| {
            registry.register(
                "ctrl+s",
                |_, _, _| panic!("stale item order"),
                Default::default(),
            );
        });
        menu.update(cx, |menu, cx| {
            assert!(menu.set_submenu_disabled(&["File", "more"], true, cx));
        });
        assert_eq!(list(cx), ["ctrl+j", "ctrl+k", "ctrl+s", "mod+s", "mod+s"]);
        assert!(Shortcuts::dispatch(
            &registry,
            &shortcut_event("ctrl-s"),
            Default::default(),
            window,
            cx
        ));
        assert_eq!(actions.get(), 1);
    });
    view.settle();
    view.read(|_, _, cx| assert_eq!(list(cx), ["ctrl+j", "ctrl+k", "ctrl+s", "mod+s", "mod+s"]));
}

#[gpui::test]
fn inline_shortcut_reads_enabled_state_before_repaint(cx: &mut TestAppContext) {
    let mut view = page(cx, false, Some("ctrl+f"), save(Rc::default()));
    let menu = view.read(|page, _, _| page.menu.clone());
    menu.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(true, cx)
    });
    view.settle();
    view.context().update(|window, cx| {
        let registry = SHORTCUTS(window, cx);
        menu.update(cx, |menu, cx| menu.set_trigger_disabled(false, cx));
        assert!(Shortcuts::dispatch(
            &registry,
            &shortcut_event("ctrl-f"),
            Default::default(),
            window,
            cx
        ));
        assert!(menu.read(cx).is_open());
    });
}

type SaveCalls = Rc<RefCell<Vec<futures_channel::oneshot::Sender<Result<(), SharedString>>>>>;

fn deferred_save(
    cx: &mut TestAppContext,
) -> (crate::testing::Mounted<Page>, MenuController, SaveCalls) {
    let executor = cx.executor();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let shortcut = |keys: &'static str| {
        let mut item = MenuItem::action("save", "Save");
        item.shortcut = Some(keys.into());
        item
    };
    let mut disabled = shortcut("ctrl+d");
    disabled.disabled = true;
    let mut folder = MenuItem::submenu("folder", "Folder", vec![shortcut("ctrl+h").into()]);
    folder.disabled = true;
    let mut view = page(
        cx,
        true,
        Some("ctrl+f"),
        MenuOptions {
            items: vec![
                shortcut("ctrl+s").into(),
                shortcut("ctrl+j").into(),
                disabled.into(),
                folder.into(),
            ],
            on_action: Some(Rc::new({
                let calls = calls.clone();
                move |value, details| {
                    assert_eq!(value, "save");
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    let (send, receive) = futures_channel::oneshot::channel();
                    calls.borrow_mut().push(send);
                    Some(executor.spawn(async move { receive.await.unwrap() }))
                }
            })),
            ..Default::default()
        },
    );
    let controller = view.read(|page, _, _| page.button.as_ref().unwrap().0.clone());
    (view, controller, calls)
}

const SAVE_ROW: &[&str] = &["File", "save"];
const SAVE_SHORTCUT: &[&str] = &["shortcut:save"];

#[gpui::test]
fn a_shortcut_handler_can_restore_a_pending_data_binding_and_dispatch_again(
    cx: &mut TestAppContext,
) {
    let (mut view, controller, calls) = deferred_save(cx);
    let menu = view.read(|page, _, _| page.menu.clone());
    let fallback = Rc::new(Cell::new(0));
    view.context().update(|window, cx| {
        let registry = SHORTCUTS(window, cx);
        registry.update(cx, |registry, _| {
            let fallback = fallback.clone();
            let menu = menu.downgrade();
            registry.register(
                "ctrl+h",
                move |event, window, cx| {
                    assert_eq!(fallback.replace(1), 0, "the restored shortcut must win");
                    menu.update(cx, |menu, cx| {
                        assert!(menu.set_submenu_disabled(&["File", "folder"], false, cx));
                    })
                    .unwrap();
                    assert!(Shortcuts::dispatch(
                        &SHORTCUTS(window, cx),
                        event,
                        Default::default(),
                        window,
                        cx
                    ));
                },
                Default::default(),
            );
        });
    });
    view.keys("ctrl-s ctrl-h");
    assert_eq!(fallback.get(), 1);
    assert_eq!(calls.borrow().len(), 1);
    view.read(|_, _, cx| assert!(controller.is_pending(SAVE_SHORTCUT, cx)));
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.settle();
    view.keys("ctrl-h");
    assert_eq!(calls.borrow().len(), 1);
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.settle();
}

#[gpui::test]
fn closed_data_shortcut_announces_only_after_continuous_pending(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (mut view, controller, calls) = deferred_save(cx);
    assert!(view.accessibility_tree().is_some());
    let empty = (String::new(), String::new());
    assert_eq!(announcement_regions(&mut view), empty);

    view.keys("ctrl-s ctrl-s ctrl-j");
    assert_eq!(calls.borrow().len(), 1);
    assert!(!controller.is_open());
    view.read(|_, _, cx| assert!(controller.is_pending(SAVE_SHORTCUT, cx)));
    clock.advance_clock(Duration::from_millis(500));
    calls
        .borrow_mut()
        .pop()
        .unwrap()
        .send(Err("offline".into()))
        .unwrap();
    view.context().run_until_parked();
    view.read(|page, _, cx| {
        assert!(!controller.is_pending(SAVE_SHORTCUT, cx));
        assert_eq!(
            page.menu.read(cx).action_error(SAVE_SHORTCUT).unwrap(),
            "offline"
        );
    });

    let started = clock.now();
    view.keys("ctrl-j");
    assert_eq!(calls.borrow().len(), 1);
    view.read(|page, _, cx| {
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
        assert_eq!(page.menu.read(cx).action_error(SAVE_SHORTCUT), None);
    });
    clock.advance_clock(Duration::from_millis(999) - (clock.now() - started));
    assert_eq!(announcement_regions(&mut view), empty);
    clock.advance_clock(Duration::from_millis(1));
    clock.advance_clock(Duration::from_millis(99));
    assert_eq!(announcement_regions(&mut view), empty);
    clock.advance_clock(Duration::from_millis(1));
    assert_eq!(
        announcement_regions(&mut view),
        ("Loading".into(), String::new())
    );

    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.context().run_until_parked();
    assert!(!controller.is_open());
    view.read(|_, _, cx| assert!(!controller.is_pending(SAVE_SHORTCUT, cx)));
}

#[gpui::test]
fn released_closed_data_shortcut_cannot_announce_in_its_old_window(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (mut view, controller, calls) = deferred_save(cx);
    assert!(view.accessibility_tree().is_some());
    view.keys("ctrl-s");
    view.read(|_, _, cx| assert!(controller.is_pending(SAVE_SHORTCUT, cx)));
    let weak = view.read(|page, _, _| page.menu.downgrade());
    clock.advance_clock(Duration::from_millis(500));
    let root = view.root().clone();
    view.context().update(|window, cx| {
        root.update(cx, |page, cx| {
            page.show = false;
            page.button = None;
            page.menu = cx.new(|cx| Menu::new("Replacement", vec![], window, cx));
            cx.notify();
        });
    });
    view.settle();
    assert!(weak.upgrade().is_none());
    clock.advance_clock(Duration::from_millis(500));
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(
        announcement_regions(&mut view),
        (String::new(), String::new())
    );
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.context().run_until_parked();
}

#[gpui::test]
fn data_shortcuts_deduplicate_by_value_until_settlement(cx: &mut TestAppContext) {
    let (mut view, controller, calls) = deferred_save(cx);
    view.keys("ctrl-d ctrl-h");
    assert!(calls.borrow().is_empty());
    view.keys("ctrl-s ctrl-s ctrl-j");
    view.settle();
    assert_eq!(calls.borrow().len(), 1);
    view.read(|page, _, cx| {
        assert!(!controller.is_open());
        assert_eq!(page.menu.read(cx).pending_actions.len(), 1);
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
        assert!(!controller.is_pending(SAVE_ROW, cx));
    });
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.settle();
    view.read(|page, _, cx| {
        assert!(page.menu.read(cx).pending_actions.is_empty());
        assert!(!controller.is_pending(SAVE_SHORTCUT, cx));
    });
    view.keys("ctrl-j");
    assert_eq!(calls.borrow().len(), 1);
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.settle();
}

#[gpui::test]
fn a_closed_shortcut_keeps_the_root_deadline_when_the_row_settles(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (mut view, controller, calls) = deferred_save(cx);
    view.accessibility_tree().unwrap();
    view.keys("ctrl-f");
    view.settle();
    view.keys("enter");
    clock.advance_clock(Duration::from_millis(500));
    view.keys("ctrl-s");
    calls.borrow_mut().remove(0).send(Ok(())).unwrap();
    view.context().run_until_parked();
    assert!(!controller.is_open());
    view.read(|_, _, cx| {
        assert!(!controller.is_pending(SAVE_ROW, cx));
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
    });
    clock.advance_clock(Duration::from_millis(600));
    let loading = ("Loading".to_owned(), String::new());
    assert_eq!(announcement_regions(&mut view), loading);
    clock.advance_clock(Duration::from_millis(400));
    assert_eq!(announcement_regions(&mut view), loading);
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.context().run_until_parked();
}

#[gpui::test]
fn data_shortcut_and_row_wait_independently_in_either_order(cx: &mut TestAppContext) {
    for shortcut_first in [true, false] {
        let (mut view, controller, calls) = deferred_save(cx);
        if shortcut_first {
            view.keys("ctrl-s ctrl-f");
            view.settle();
            view.keys("enter");
        } else {
            view.keys("ctrl-f");
            view.settle();
            view.keys("enter ctrl-s");
        }
        view.settle();
        view.keys("ctrl-s enter");
        assert_eq!(calls.borrow().len(), 2);
        view.read(|_, _, cx| {
            assert!(controller.is_pending(SAVE_ROW, cx));
            assert!(controller.is_pending(SAVE_SHORTCUT, cx));
        });
        calls.borrow_mut().remove(0).send(Ok(())).unwrap();
        view.settle();
        view.read(|_, _, cx| {
            assert_eq!(controller.is_open(), shortcut_first);
            assert_eq!(controller.is_pending(SAVE_ROW, cx), shortcut_first);
            assert_eq!(controller.is_pending(SAVE_SHORTCUT, cx), !shortcut_first);
        });
        if !shortcut_first {
            view.keys("ctrl-f");
            view.settle();
            assert!(controller.is_open());
        }
        calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
        view.settle();
        assert_eq!(controller.is_open(), !shortcut_first);
        view.read(|page, _, cx| assert!(page.menu.read(cx).pending_actions.is_empty()));
    }
}

#[gpui::test]
fn rejected_data_shortcut_settles_without_failing_the_row(cx: &mut TestAppContext) {
    let (mut view, controller, calls) = deferred_save(cx);
    let reject = |view: &mut crate::testing::Mounted<Page>, reason: &'static str| {
        calls
            .borrow_mut()
            .pop()
            .unwrap()
            .send(Err(reason.into()))
            .unwrap();
        view.settle();
    };
    view.keys("ctrl-s");
    reject(&mut view, "offline");
    view.read(|page, _, cx| {
        let menu = page.menu.read(cx);
        assert!(!controller.is_pending(SAVE_SHORTCUT, cx));
        assert_eq!(menu.action_error(SAVE_ROW), None);
        assert_eq!(menu.action_error(SAVE_SHORTCUT).unwrap(), "offline");
    });
    view.keys("ctrl-f");
    view.settle();
    view.keys("enter");
    view.read(|page, _, cx| {
        assert_eq!(
            page.menu.read(cx).action_error(SAVE_SHORTCUT).unwrap(),
            "offline"
        );
    });
    reject(&mut view, "row error");
    view.keys("ctrl-j");
    view.read(|page, _, cx| {
        let menu = page.menu.read(cx);
        assert_eq!(menu.action_error(SAVE_SHORTCUT), None);
        assert_eq!(menu.action_error(SAVE_ROW).unwrap(), "row error");
    });
    reject(&mut view, "still offline");
    view.read(|page, _, cx| {
        let menu = page.menu.read(cx);
        assert_eq!(menu.action_error(SAVE_SHORTCUT).unwrap(), "still offline");
        assert_eq!(menu.action_error(SAVE_ROW), None);
    });
    view.keys("ctrl-s");
    view.read(|page, _, cx| assert_eq!(page.menu.read(cx).action_error(SAVE_SHORTCUT), None));
    reject(&mut view, "last failure");
    view.context().update(|_, cx| {
        let owner = controller.target().unwrap().upgrade().unwrap();
        controller.clear_error(SAVE_ROW, cx);
        assert_eq!(
            owner.read(cx).action_error(SAVE_SHORTCUT).unwrap(),
            "last failure"
        );
        controller.clear_error(SAVE_SHORTCUT, cx);
        controller.clear_error(SAVE_SHORTCUT, cx);
        assert!(owner.read(cx).action_error(SAVE_SHORTCUT).is_none());
    });
    assert!(controller.is_open());
}

#[gpui::test]
fn data_shortcut_settles_after_unbind_without_retaining_the_menu(cx: &mut TestAppContext) {
    let (mut view, controller, calls) = deferred_save(cx);
    view.keys("ctrl-s");
    change(&mut view, |page, _| page.show = false);
    view.context().update(|window, cx| {
        assert!(
            SHORTCUTS(window, cx)
                .read(cx)
                .list(Default::default())
                .is_empty()
        );
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
    });
    change(&mut view, |page, _| page.show = true);
    view.keys("ctrl-j");
    assert_eq!(calls.borrow().len(), 1);
    change(&mut view, |page, _| page.show = false);
    calls
        .borrow_mut()
        .pop()
        .unwrap()
        .send(Err("late".into()))
        .unwrap();
    view.settle();
    view.read(|page, _, cx| {
        assert!(!controller.is_pending(SAVE_SHORTCUT, cx));
        assert_eq!(
            page.menu.read(cx).action_error(SAVE_SHORTCUT).unwrap(),
            "late"
        );
    });

    change(&mut view, |page, _| page.show = true);
    view.keys("ctrl-j");
    let weak = view.read(|page, _, _| page.menu.downgrade());
    drop(view);
    assert!(weak.upgrade().is_none());
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn data_shortcut_uses_the_root_error_slot_and_controller_key(cx: &mut TestAppContext) {
    let (mut view, controller, calls) = deferred_save(cx);
    let child = &["File", "folder", "save"];
    view.context().update(|_, cx| {
        controller.wait(child, Task::ready(Err("child".into())), |_| panic!(), cx);
        controller.wait(
            SAVE_SHORTCUT,
            Task::ready(Err("root".into())),
            |_| panic!(),
            cx,
        );
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
        assert!(!controller.is_pending(SAVE_ROW, cx));
    });
    view.settle();
    view.read(|page, _, cx| {
        let menu = page.menu.read(cx);
        assert_eq!(menu.action_error(child).unwrap(), "child");
        assert_eq!(menu.action_error(SAVE_SHORTCUT).unwrap(), "root");
    });
    view.keys("ctrl-j");
    view.context().update(|_, cx| {
        controller.wait(SAVE_SHORTCUT, Task::ready(Ok(())), |_| panic!(), cx);
        let owner = controller.target().unwrap().upgrade().unwrap();
        assert!(controller.is_pending(SAVE_SHORTCUT, cx));
        assert!(owner.read(cx).action_error(SAVE_SHORTCUT).is_none());
        controller.clear_error(SAVE_SHORTCUT, cx);
        assert_eq!(owner.read(cx).action_error(child).unwrap(), "child");
        controller.clear_error(child, cx);
        assert!(owner.read(cx).action_error(child).is_none());
    });
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.settle();
}
