use crate::{
    kernel::{ChangeSource, InputEvent},
    menu::{
        Menu, MenuController, MenuItem, MenuItemProps, MenuOpenChangeReason as Reason, MenuOptions,
        MenuParts, OnMenuItemSelect, create_menu_controller,
    },
    popups::{PopupResultReason, Presentation},
    testing::{Mounted, mount},
};
use futures_channel::oneshot;
use futures_util::FutureExt;
use gpui::{AppContext, ParentElement, SharedString, Task, TestAppContext, div};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const SUBMENU: &[&str] = &["File", "more"];
const SAVE: &[&str] = &["File", "more", "save"];
const SHORTCUT: &[&str] = &["shortcut:save"];

fn fixture(cx: &mut TestAppContext) -> (Mounted<Menu>, MenuController, MenuController) {
    menus(
        cx,
        MenuOptions {
            items: vec![more(MenuItem::action("save", "Save")).into()],
            ..Default::default()
        },
    )
}

fn more(item: MenuItem) -> MenuItem {
    MenuItem::submenu("more", "More", vec![item.into()])
}

fn menus(
    cx: &mut TestAppContext,
    mut options: MenuOptions,
) -> (Mounted<Menu>, MenuController, MenuController) {
    let root = create_menu_controller();
    options.controller = Some(root.clone());
    let mut view = mount(cx, |window, cx| {
        Menu::from_options("File", options, window, cx)
    });
    view.context().update(|window, cx| {
        window.activate_window();
        drop(root.open(Default::default(), window, cx));
    });
    view.settle();
    let child = view.read(|_, _, cx| root.submenu(SUBMENU, cx).unwrap());
    (view, root, child)
}

fn wait(
    view: &mut Mounted<Menu>,
    controller: &MenuController,
    path: &[&str],
) -> (oneshot::Sender<()>, Rc<Cell<bool>>) {
    let (release, pending) = oneshot::channel();
    let delivered = Rc::new(Cell::new(false));
    view.context().update(|_, cx| {
        let task = cx.spawn(async move |_| {
            pending.await.unwrap();
            Ok(())
        });
        let delivered = delivered.clone();
        controller.wait(path, task, move |_| delivered.set(true), cx);
        assert!(controller.is_pending(path, cx));
    });
    (release, delivered)
}

#[gpui::test]
fn named_waits_accept_duplicates_and_keep_menu_scopes_separate(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    set_child_open(&mut view, true);
    let key = "unregistered:α";
    let (first, first_task) = deferred(cx);
    let (second, second_task) = deferred(cx);
    let (child_send, child_task) = deferred(cx);
    let root_completions = Rc::new(Cell::new(0));
    let child_completed = Rc::new(Cell::new(false));
    view.context().update(|_, cx| {
        for task in [first_task.take().unwrap(), second_task.take().unwrap()] {
            let completions = root_completions.clone();
            root.wait(
                key,
                task,
                move |_| completions.set(completions.get() + 1),
                cx,
            );
            assert!(root.is_pending(key, cx));
        }
        let completed = child_completed.clone();
        child.wait(
            key,
            child_task.take().unwrap(),
            move |_| completed.set(true),
            cx,
        );
        assert!(child.is_pending(key, cx));
        assert!(!child.is_pending(SAVE, cx));
    });

    first.send(Err("named failure".into())).unwrap();
    view.settle();
    assert_eq!(root_completions.get(), 0);
    view.context().update(|_, cx| {
        assert!(!root.is_pending(key, cx));
        assert!(child.is_pending(key, cx));
        child.clear_error(key, cx);
        root.clear_error("unregistered:β", cx);
        let owner = root.target().unwrap().upgrade().unwrap();
        let error = super::ActionKey::Named(None, key.into());
        assert_eq!(owner.read(cx).action_errors[&error], "named failure");
        root.clear_error(key, cx);
        root.clear_error(key, cx);
        assert!(!owner.read(cx).action_errors.contains_key(&error));
    });
    second.send(Ok(())).unwrap();
    child_send.send(Ok(())).unwrap();
    view.settle();
    assert_eq!(root_completions.get(), 1);
    assert!(child_completed.get());
    view.read(|_, _, cx| {
        assert!(!root.is_pending(key, cx));
        assert!(!child.is_pending(key, cx));
    });
}

#[gpui::test]
fn named_shortcut_waits_share_the_root_data_shortcut_key(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    set_child_open(&mut view, true);
    let (first, first_task) = deferred(cx);
    let (second, second_task) = deferred(cx);
    let completions = Rc::new(Cell::new(0));
    view.context().update(|_, cx| {
        for task in [first_task.take().unwrap(), second_task.take().unwrap()] {
            let completions = completions.clone();
            root.wait(
                "shortcut:save",
                task,
                move |_| completions.set(completions.get() + 1),
                cx,
            );
        }
        assert!(root.is_pending(SHORTCUT, cx));
        assert!(!child.is_pending("shortcut:save", cx));
        root.wait(
            SHORTCUT,
            Task::ready(Ok(())),
            |_| panic!("pending path"),
            cx,
        );
    });
    second.send(Ok(())).unwrap();
    view.settle();
    assert_eq!(completions.get(), 1);
    assert!(!view.read(|_, _, cx| root.is_pending(SHORTCUT, cx)));
    first.send(Ok(())).unwrap();
    view.settle();
    assert_eq!(completions.get(), 2);
}

#[gpui::test]
fn a_named_wait_cannot_clear_the_replacement_submenu_store(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    set_child_open(&mut view, true);
    let (old, old_task) = deferred(cx);
    let key = "sync";
    view.context().update(|_, cx| {
        child.wait(
            key,
            old_task.take().unwrap(),
            |_| panic!("rejected wait"),
            cx,
        );
        assert!(child.is_pending(key, cx));
        assert!(root.hide(cx));
    });
    view.settle();
    view.context().update(|window, cx| {
        drop(root.open(Default::default(), window, cx));
    });
    view.settle();
    assert!(child.is_open());

    let (current, current_task) = deferred(cx);
    view.context().update(|_, cx| {
        assert!(!child.is_pending(key, cx));
        child.wait(key, current_task.take().unwrap(), |_| {}, cx);
    });
    old.send(Err("stale".into())).unwrap();
    view.settle();
    view.context().update(|_, cx| {
        assert!(child.is_pending(key, cx));
        assert!(
            root.target()
                .unwrap()
                .upgrade()
                .unwrap()
                .read(cx)
                .action_errors
                .is_empty()
        );
    });
    current.send(Ok(())).unwrap();
    view.settle();
    assert!(!view.read(|_, _, cx| child.is_pending(key, cx)));
}

fn set_child_open(view: &mut Mounted<Menu>, open: bool) {
    view.root().clone().update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(SUBMENU, open, cx));
    });
    view.settle();
}

#[gpui::test]
fn submenu_wait_ignores_a_reopened_child_but_root_shortcut_wait_survives(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    view.context().update(|window, cx| {
        drop(child.open(Default::default(), window, cx));
        assert!(child.is_open());
    });
    view.settle();
    let (release_child, old_child) = wait(&mut view, &child, SAVE);
    let (release_shortcut, shortcut) = wait(&mut view, &root, SHORTCUT);

    view.context().update(|window, cx| {
        assert!(child.hide(cx));
        assert!(root.is_open());
        drop(child.open(Default::default(), window, cx));
        assert!(child.is_open());
        assert!(child.is_pending(SAVE, cx));
    });
    release_child.send(()).unwrap();
    release_shortcut.send(()).unwrap();
    view.settle();

    assert!(!old_child.get());
    assert!(shortcut.get());
    assert!(root.is_open());
    assert!(child.is_open());
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));

    let (release, current_child) = wait(&mut view, &child, SAVE);
    release.send(()).unwrap();
    view.settle();
    assert!(current_child.get());
}

#[gpui::test]
fn submenu_wait_rechecks_its_session_after_pending_observers_run(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    set_child_open(&mut view, true);
    assert!(child.is_open());

    let (release, completed) = wait(&mut view, &child, SAVE);
    let observed = Rc::new(Cell::new(false));
    let menu = view.root().clone();
    let _watch = view.context().update(|_, cx| {
        let observed = observed.clone();
        let child = child.clone();
        cx.observe(&menu, move |menu, cx| {
            if child.is_pending(SAVE, cx) || observed.replace(true) {
                return;
            }
            menu.update(cx, |menu, cx| {
                assert!(menu.set_controlled_submenu_open(SUBMENU, false, cx));
                assert!(!child.is_open());
                assert!(menu.set_controlled_submenu_open(SUBMENU, true, cx));
                assert!(child.is_open());
            });
        })
    });
    release.send(()).unwrap();
    view.settle();

    assert!(observed.get());
    assert!(!completed.get());
    assert!(root.is_open());
    assert!(child.is_open());
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));
}

#[gpui::test]
fn submenu_wait_follows_its_controlled_owner_through_parent_close(cx: &mut TestAppContext) {
    let (mut view, root, child) = fixture(cx);
    set_child_open(&mut view, true);
    assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
    let (release, retained) = wait(&mut view, &child, SAVE);

    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.settle();
    assert!(!root.is_open());
    assert!(!child.is_open());
    assert!(view.read(|_, _, cx| child.popup_element(cx).is_none()));
    view.context()
        .update(|window, cx| drop(root.open(Default::default(), window, cx)));
    view.settle();
    assert!(child.is_open());
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));
    let (finish, replacement) = wait(&mut view, &child, SAVE);
    release.send(()).unwrap();
    view.settle();
    assert!(retained.get());
    assert!(view.read(|_, _, cx| child.is_pending(SAVE, cx)));
    finish.send(()).unwrap();
    view.settle();
    assert!(replacement.get());
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));

    let (release, obsolete) = wait(&mut view, &child, SAVE);
    set_child_open(&mut view, false);
    assert!(!child.is_open());
    set_child_open(&mut view, true);
    assert!(child.is_open());
    release.send(()).unwrap();
    view.settle();
    assert!(!obsolete.get());
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));
}

fn save(select: Rc<OnMenuItemSelect>) -> MenuItem {
    MenuItem::from_props(MenuItemProps {
        value: "save".into(),
        label: "Save".into(),
        disabled: false,
        close_on_select: true,
        destructive: false,
        shortcut: None,
        on_select: Some(select),
    })
}

type Outcome = Result<(), SharedString>;

fn deferred(cx: &TestAppContext) -> (oneshot::Sender<Outcome>, Cell<Option<Task<Outcome>>>) {
    let (send, receive) = oneshot::channel();
    (
        send,
        Cell::new(Some(cx.spawn(async move |_| receive.await.unwrap()))),
    )
}

#[gpui::test]
fn submenu_action_success_leaves_a_reopened_child_or_new_sibling_open(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for switch in [false, true] {
            let (send, task) = deferred(cx);
            let (mut view, root, child) = menus(
                cx,
                MenuOptions {
                    presentation,
                    items: vec![
                        more(MenuItem::action("save", "Save")).into(),
                        MenuItem::submenu(
                            "edit",
                            "Edit",
                            vec![MenuItem::action("undo", "Undo").into()],
                        )
                        .into(),
                    ],
                    on_action: Some(Rc::new(move |value, _| {
                        assert_eq!(value, "save");
                        Some(task.take().unwrap())
                    })),
                    ..Default::default()
                },
            );
            view.keys("right enter");
            let mut result = Box::pin(view.context().update(|window, cx| {
                assert!(child.is_open() && child.is_pending(SAVE, cx));
                let next = if switch {
                    root.submenu(&["File", "edit"], cx).unwrap()
                } else {
                    assert!(child.hide(cx));
                    child.clone()
                };
                let result = next.open(Default::default(), window, cx);
                assert!(next.is_open());
                assert_eq!(child.is_open(), !switch);
                result
            }));
            send.send(Ok(())).unwrap();
            view.settle();
            assert!(root.is_open());
            assert_eq!(child.is_open(), !switch);
            assert!(!view.read(|_, _, cx| root.is_pending(SAVE, cx)));
            assert!((&mut result).now_or_never().is_none());
            assert!(view.context().update(|_, cx| root.hide(cx)));
            assert_eq!(
                result.now_or_never().unwrap().reason,
                PopupResultReason::Closed(Reason::ParentClose)
            );
        }
    }
}

#[gpui::test]
fn submenu_success_waits_for_both_tasks_then_closes_with_the_originating_key(
    cx: &mut TestAppContext,
) {
    let (selected, select) = deferred(cx);
    let (acted, action) = deferred(cx);
    let closes = Rc::new(RefCell::new(Vec::new()));
    let row = save(Rc::new(move |_, _, details| {
        assert_eq!(details.source, ChangeSource::Keyboard);
        Some(select.take().unwrap())
    }));
    let (mut view, root, child) = menus(
        cx,
        MenuOptions {
            items: vec![
                more(row)
                    .on_submenu_open_change({
                        let closes = closes.clone();
                        move |open, d| {
                            if !open {
                                assert!(d.event.is_none());
                                closes.borrow_mut().push((d.reason, d.source));
                            }
                        }
                    })
                    .into(),
            ],
            on_action: Some(Rc::new(move |value, details| {
                assert_eq!(value, "save");
                assert_eq!(details.source, ChangeSource::Keyboard);
                assert!(
                    matches!(details.event, Some(InputEvent::Key(ref k)) if k.keystroke.key == "enter")
                );
                Some(action.take().unwrap())
            })),
            on_open_change: Some(Rc::new({
                let closes = closes.clone();
                move |open, d| {
                    if !open {
                        assert!(
                            matches!(&d.event, Some(InputEvent::Key(k)) if k.keystroke.key == "enter")
                        );
                        closes.borrow_mut().push((d.reason, d.source));
                    }
                }
            })),
            ..Default::default()
        },
    );
    let (top, nested) = view.context().update(|window, cx| {
        (
            root.open(Default::default(), window, cx),
            child.open(Default::default(), window, cx),
        )
    });
    view.settle();
    view.keys("enter enter");
    acted.send(Ok(())).unwrap();
    view.settle();
    assert!(view.read(|_, _, cx| root.is_pending(SAVE, cx)));
    assert!(closes.borrow().is_empty());
    selected.send(Ok(())).unwrap();
    view.settle();
    assert_eq!(
        *closes.borrow(),
        [
            (Reason::ParentClose, ChangeSource::Keyboard),
            (Reason::ItemPress, ChangeSource::Keyboard)
        ]
    );
    for (result, reason) in [
        (nested.now_or_never().unwrap(), Reason::ParentClose),
        (top.now_or_never().unwrap(), Reason::ItemPress),
    ] {
        assert_eq!(result.reason, PopupResultReason::Closed(reason));
        assert_eq!(result.source, ChangeSource::Keyboard);
        assert_eq!(result.return_value, None);
    }
}

#[gpui::test]
fn submenu_pending_observer_can_close_before_success_requests_dismissal(cx: &mut TestAppContext) {
    let (send, task) = deferred(cx);
    let (mut view, root, child) = menus(
        cx,
        MenuOptions {
            items: vec![more(MenuItem::action("save", "Save")).into()],
            on_action: Some(Rc::new(move |_, _| task.take())),
            ..Default::default()
        },
    );
    view.keys("right enter");
    let menu = view.root().clone();
    let seen = Rc::new(Cell::new(false));
    let _watch = view.context().update(|_, cx| {
        let child = child.clone();
        let seen = seen.clone();
        assert!(child.is_pending(SAVE, cx));
        cx.observe(&menu, move |_, cx| {
            if !child.is_pending(SAVE, cx) && !seen.replace(true) {
                assert!(child.hide(cx));
            }
        })
    });
    send.send(Ok(())).unwrap();
    view.settle();
    assert!(seen.get());
    assert!(!child.is_open());
    assert!(root.is_open());
}

#[gpui::test]
fn menu_item_select_rejection_reports_the_error_until_retry(cx: &mut TestAppContext) {
    let (send, task) = deferred(cx);
    let (retry, second) = deferred(cx);
    let row = save(Rc::new(move |_, _, _| {
        task.take().or_else(|| second.take())
    }));
    let state = Rc::new(RefCell::new(None));
    let mut view = mount(cx, |window, cx| {
        let state = state.clone();
        Menu::new("File", vec![row.into()], window, cx).parts(MenuParts {
            item: Rc::new(move |item| {
                state.replace(Some((item.pending, item.error)));
                div().child(item.item.label)
            }),
            ..Default::default()
        })
    });
    view.keys("tab down enter");
    assert_eq!(*state.borrow(), Some((true, None)));
    send.send(Err("offline".into())).unwrap();
    view.settle();
    assert!(view.read(|menu, _, _| menu.is_open()));
    assert_eq!(*state.borrow(), Some((false, Some("offline".into()))));
    view.keys("enter");
    assert_eq!(*state.borrow(), Some((true, None)));
    retry.send(Ok(())).unwrap();
    view.settle();
    assert!(!view.read(|menu, _, _| menu.is_open()));
}

#[gpui::test]
fn explicit_shortcut_for_a_hidden_submenu_cannot_close_a_new_root_session(cx: &mut TestAppContext) {
    use crate::{
        platform::ShortcutPlatform,
        shortcuts::{ShortcutContext, Shortcuts},
    };
    for reopen in [false, true] {
        let (send, task) = deferred(cx);
        let (mut view, root, child) = menus(
            cx,
            MenuOptions {
                items: vec![more(MenuItem::action("save", "Save")).into()],
                on_action: Some(Rc::new(move |_, _| task.take())),
                ..Default::default()
            },
        );
        let menu = view.root().clone();
        view.context().update(|window, cx| {
            let registry = cx.new(|_| Shortcuts::default());
            menu.update(cx, |menu, cx| {
                menu.register_shortcut(
                    SAVE,
                    "ctrl+s",
                    ShortcutPlatform::Other,
                    &registry,
                    Default::default(),
                    cx,
                )
            })
            .unwrap();
            assert!(Shortcuts::dispatch(
                &registry,
                &gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("ctrl-s").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                ShortcutContext::default(),
                window,
                cx
            ));
            assert!(root.is_pending(SAVE, cx));
            assert!(!child.is_open());
            if reopen {
                assert!(root.hide(cx));
                drop(root.open(Default::default(), window, cx));
            }
        });
        send.send(Ok(())).unwrap();
        view.settle();
        assert!(!view.read(|_, _, cx| root.is_pending(SAVE, cx)));
        assert_eq!(root.is_open(), reopen);
    }
}

#[gpui::test]
fn submenu_mouse_completion_respects_child_veto_and_delayed_owner_close(cx: &mut TestAppContext) {
    for veto in [true, false] {
        let (send, task) = deferred(cx);
        let root = create_menu_controller();
        let attempts = Rc::new(Cell::new(0));
        let mut view = mount(cx, |window, cx| {
            let attempts = attempts.clone();
            let row =
                more(MenuItem::action("save", "Save")).on_submenu_open_change(move |open, d| {
                    if !open && d.reason == Reason::ParentClose {
                        assert!(d.event.is_none());
                        if attempts.get() == 0 {
                            assert_eq!(d.source, ChangeSource::Mouse);
                        }
                        attempts.set(attempts.get() + 1);
                        if veto {
                            d.cancel();
                        }
                    }
                });
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    items: vec![row.into()],
                    on_action: Some(Rc::new(move |_, details| {
                        assert_eq!(details.source, ChangeSource::Mouse);
                        Some(task.take().unwrap())
                    })),
                    on_open_change: Some(Rc::new(move |open, d| {
                        if !open {
                            assert!(!veto);
                            assert_eq!(d.reason, Reason::ItemPress);
                            assert_eq!(d.source, ChangeSource::Mouse);
                            assert!(matches!(d.event, Some(InputEvent::Click(_))));
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let mut result = Box::pin(view.context().update(|window, cx| {
            window.activate_window();
            root.open(Default::default(), window, cx)
        }));
        view.settle();
        let child = view.read(|_, _, cx| root.submenu(SUBMENU, cx).unwrap());
        set_child_open(&mut view, true);
        let mut nested = Box::pin(
            view.context()
                .update(|window, cx| child.open(Default::default(), window, cx)),
        );
        view.settle();
        let position = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds.center());
        view.click(position, gpui::Modifiers::none());
        assert!(view.read(|_, _, cx| root.is_pending(SAVE, cx)));
        assert!(view.context().update(|_, cx| child.hide(cx)));
        assert!(child.is_open());
        send.send(Ok(())).unwrap();
        view.settle();
        assert!(!view.read(|_, _, cx| root.is_pending(SAVE, cx)));
        assert_eq!(root.is_open(), veto);
        assert_eq!(child.is_open(), veto);
        if veto {
            assert!((&mut nested).now_or_never().is_none());
            assert_eq!(attempts.get(), 1);
            assert!((&mut result).now_or_never().is_none());
        } else {
            assert_eq!(attempts.get(), 2);
            assert_eq!(result.now_or_never().unwrap().source, ChangeSource::Mouse);
            assert_eq!(
                nested.now_or_never().unwrap().reason,
                PopupResultReason::Unmount
            );
            set_child_open(&mut view, false);
        }
    }
}

#[gpui::test]
fn stale_submenu_rejection_updates_error_and_late_success_cannot_end_a_retry(
    cx: &mut TestAppContext,
) {
    let (reject, first) = deferred(cx);
    let (resolve, late) = deferred(cx);
    let (retry, next) = deferred(cx);
    let row = save(Rc::new(move |_, _, _| first.take().or_else(|| next.take())));
    let (mut view, root, child) = menus(
        cx,
        MenuOptions {
            items: vec![more(row).into()],
            on_action: Some(Rc::new(move |_, _| late.take())),
            ..Default::default()
        },
    );
    view.keys("right enter");
    assert!(view.read(|_, _, cx| child.is_pending(SAVE, cx)));
    view.keys("left");
    assert!(!child.is_open());
    view.keys("right");
    assert!(child.is_open());
    reject.send(Err("offline".into())).unwrap();
    view.settle();
    view.read(|menu, _, cx| {
        assert!(!root.is_pending(SAVE, cx));
        assert_eq!(menu.action_error(SAVE).unwrap(), "offline");
    });
    view.keys("enter");
    resolve.send(Ok(())).unwrap();
    view.settle();
    view.read(|menu, _, cx| {
        assert!(menu.action_error(SAVE).is_none());
        assert!(root.is_pending(SAVE, cx));
        assert!(child.is_open() && root.is_open());
    });
    retry.send(Ok(())).unwrap();
    view.settle();
    assert!(!root.is_open());
}

#[gpui::test]
fn prevented_submenu_selection_stays_pending_without_running_the_root_action(
    cx: &mut TestAppContext,
) {
    let (send, task) = deferred(cx);
    let row = save(Rc::new(move |_, prevent, _| {
        *prevent = true;
        Some(task.take().unwrap())
    }));
    let (mut view, root, child) = menus(
        cx,
        MenuOptions {
            items: vec![more(row).into()],
            on_action: Some(Rc::new(|_, _| {
                panic!("prevented selection reached on_action")
            })),
            ..Default::default()
        },
    );
    view.keys("right enter enter");
    assert!(view.read(|_, _, cx| child.is_pending(SAVE, cx)));
    send.send(Ok(())).unwrap();
    view.settle();
    assert!(!view.read(|_, _, cx| child.is_pending(SAVE, cx)));
    assert!(child.is_open() && root.is_open());
}

#[gpui::test]
fn held_child_action_settles_against_its_original_store_after_remount(cx: &mut TestAppContext) {
    for succeed in [true, false] {
        let (send, task) = deferred(cx);
        let (mut view, root, child) = menus(
            cx,
            MenuOptions {
                items: vec![more(MenuItem::action("save", "Save")).into()],
                on_action: Some(Rc::new(move |_, _| Some(task.take().unwrap()))),
                ..Default::default()
            },
        );
        set_child_open(&mut view, true);
        let at = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds.center());
        view.click(at, gpui::Modifiers::none());
        assert!(view.read(|_, _, cx| child.is_pending(SAVE, cx)));
        assert!(view.context().update(|_, cx| root.hide(cx)));
        view.settle();
        assert!(!child.is_open());
        let result = view
            .context()
            .update(|window, cx| root.open(Default::default(), window, cx));
        view.settle();
        assert!(child.is_open());
        let (release, done) = wait(&mut view, &child, SAVE);
        send.send(if succeed { Ok(()) } else { Err("old".into()) })
            .unwrap();
        view.settle();
        if succeed {
            // Only an actual child close suppresses the old action's callback.
            // Its root is still the same menu and receives the close request.
            assert!(!root.is_open());
            let closed = result.now_or_never().unwrap();
            assert_eq!(closed.reason, PopupResultReason::Closed(Reason::ItemPress));
            assert_eq!(closed.source, ChangeSource::Mouse);
        } else {
            assert!(root.is_open());
            assert!(view.read(
                |menu, _, cx| child.is_pending(SAVE, cx) && menu.action_error(SAVE).is_none()
            ));
        }
        release.send(()).unwrap();
        view.settle();
        assert!(done.get());
    }
}
