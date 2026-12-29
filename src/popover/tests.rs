use super::*;
use crate::shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts};
use gpui::{
    Context, Entity, IntoElement, Render, StatefulInteractiveElement, TestAppContext, div, px,
};
use std::cell::RefCell;

struct Fixture {
    root: Popover,
    shortcut: Option<SharedString>,
    shortcuts: Entity<Shortcuts>,
    focus: FocusHandle,
    content_focus: FocusHandle,
    description: Rc<RefCell<Vec<PopoverOpenChangeReason>>>,
    show_trigger: bool,
}

struct LinkPopover {
    root: Rc<Popover>,
    trigger: FocusHandle,
    content: FocusHandle,
    titled: bool,
    visits: Rc<std::cell::Cell<usize>>,
}

impl Render for LinkPopover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let visits = self.visits.clone();
        let trigger = PopoverTrigger::bind(
            Some(&self.root),
            "profile-link".into(),
            self.trigger.clone(),
            None,
            PopoverTriggerProps {
                label: Some("Profile".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("profile-popover-link")
                    .role(gpui::Role::Link)
                    .debug_selector(|| "profile-popover-link".into())
                    .h(px(30.))
                    .child("Profile")
                    .on_key_down(move |event, _, _| {
                        if event.keystroke.key == "enter" {
                            visits.set(visits.get() + 1);
                        }
                    })
            },
        );
        let titled = self.titled;
        let root = self.root.clone();
        let content_root = root.clone();
        let content = PopoverContent::bind(
            &root,
            self.content.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            move |_| {
                div().w(px(120.)).h(px(55.)).children(titled.then(|| {
                    PopoverTitle::bind(
                        &content_root,
                        "Account settings",
                        div().child("Account settings"),
                    )
                }))
            },
        );
        div().child(trigger).children(content)
    }
}

#[gpui::test]
fn popover_preserves_link_activation_and_follows_the_mounted_title(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| LinkPopover {
        root: Rc::new(Popover::new(Default::default(), window, cx)),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
        titled: false,
        visits: Rc::default(),
    });
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    cx.update(|window, cx| view.read(cx).trigger.clone().focus(window, cx));
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |view, _| {
        assert_eq!(view.visits.get(), 1);
        assert!(!view.root.api().is_open());
    });
    let link = cx.debug_bounds("profile-popover-link").unwrap().center();
    cx.simulate_click(link, gpui::Modifiers::default());
    for (titled, expected) in [
        (false, "Profile"),
        (true, "Account settings"),
        (false, "Profile"),
    ] {
        view.update(cx, |view, cx| {
            view.titled = titled;
            cx.notify();
        });
        crate::testing::settle(cx);
        view.read_with(cx, |view, _| {
            assert!(view.root.api().is_open());
            assert_eq!(view.root.api().popup.state().titled, Some(titled));
        });
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            assert!(
                nodes.values().any(|node| {
                    node["aria"]["role"] == "Link" && node["aria"]["label"] == "Profile"
                }),
                "{tree}"
            );
            assert!(
                nodes.values().any(|node| {
                    node["aria"]["role"] == "Dialog" && node["aria"]["label"] == expected
                }),
                "{tree}"
            );
        });
    }
}

#[gpui::test]
fn initially_open_popover_discovers_its_title_on_mount(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let root = Popover::new(
            PopoverOptions {
                default_open: true,
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(root.api().is_open());
        assert_eq!(root.api().popup.state().titled, None);
        LinkPopover {
            root: Rc::new(root),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            titled: false,
            visits: Rc::default(),
        }
    });
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    assert_eq!(
        view.read_with(cx, |v, _| v.root.api().popup.state().titled),
        Some(false)
    );
    cx.update(|window, _| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        assert!(
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["role"] == "Dialog" && node["aria"]["label"] == "Profile")
        );
    });
}

#[gpui::test]
async fn external_trigger_cannot_keep_a_removed_popover_alive(cx: &mut TestAppContext) {
    let controller = create_popover_controller::<usize, String>();
    struct External {
        api: PopoverController<usize>,
        trigger: FocusHandle,
    }
    impl Render for External {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            PopoverTrigger::bind(
                None,
                "external".into(),
                self.trigger.clone(),
                None,
                PopoverTriggerProps {
                    controller: Some(self.api.clone()),
                    payload: Some(7),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().debug_selector(|| "external".into()).size(px(32.)),
            )
        }
    }
    let (_, cx) = cx.add_window_view(|_, cx| External {
        api: controller.clone(),
        trigger: cx.focus_handle(),
    });
    let trigger = cx.debug_bounds("external").unwrap().center();
    let mount = |window: &mut Window, cx: &mut App| {
        Popover::new(
            PopoverOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            window,
            cx,
        )
    };
    assert!(!cx.update(|w, cx| controller.toggle(Default::default(), w, cx)));
    let root = cx.update(mount);
    cx.simulate_click(trigger, Default::default());
    assert_eq!(controller.get_payload(), Some(7));
    let result = cx.update(|w, cx| controller.open(Default::default(), w, cx));
    drop(root);
    assert!(!controller.is_open());
    assert_eq!(result.await.reason, PopupResultReason::Unmount);
    assert_eq!(controller.get_payload(), None);
    cx.simulate_click(trigger, Default::default());
    assert!(!controller.is_open());
    assert_eq!(
        cx.update(|w, cx| controller.open(Default::default(), w, cx))
            .await
            .reason,
        PopupResultReason::Unmount
    );
    let _next = cx.update(mount);
    cx.simulate_click(trigger, Default::default());
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some(7));
}

#[gpui::test]
fn popover_initial_focus_falls_back_to_content_and_uses_the_live_replacement(
    cx: &mut TestAppContext,
) {
    struct FocusFixture {
        root: Popover,
        trigger: FocusHandle,
        content: FocusHandle,
        unusable: FocusHandle,
        cancel: FocusHandle,
        disabled_button: bool,
        use_cancel: bool,
    }

    impl Render for FocusFixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let trigger = PopoverTrigger::bind(
                Some(&self.root),
                "open".into(),
                self.trigger.clone(),
                None,
                PopoverTriggerProps::default(),
                window,
                cx,
                |_| div().child("Open"),
            );
            // GPUI takes a handle in place of a selector. Neither a disabled
            // button nor ordinary text renders the requested focus handle.
            let initial = if self.use_cancel {
                self.cancel.clone()
            } else {
                self.unusable.clone()
            };
            let cancel = self.cancel.clone();
            let disabled_button = self.disabled_button;
            let content = PopoverContent::bind(
                &self.root,
                self.content.clone(),
                PopoverContentProps {
                    initial_focus: PopoverInitialFocus::Handle(initial),
                    ..Default::default()
                },
                window,
                cx,
                move |_| {
                    div()
                        .child(if disabled_button {
                            crate::button::Button::new()
                                .disabled(true)
                                .child("Save")
                                .into_any_element()
                        } else {
                            div().child("Saved").into_any_element()
                        })
                        .child(
                            div()
                                .id("cancel")
                                .role(gpui::Role::Button)
                                .track_focus(&cancel)
                                .tab_stop(true)
                                .child("Cancel"),
                        )
                },
            );
            div().child(trigger).children(content)
        }
    }

    for disabled_button in [true, false] {
        let (view, cx) = cx.add_window_view(|window, cx| FocusFixture {
            root: Popover::new(Default::default(), window, cx),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            unusable: cx.focus_handle(),
            cancel: cx.focus_handle().tab_stop(true),
            disabled_button,
            use_cancel: false,
        });
        crate::testing::settle(cx);
        for use_cancel in [false, true] {
            view.update(cx, |view, cx| {
                view.use_cancel = use_cancel;
                cx.notify();
            });
            cx.update(|window, cx| view.read(cx).trigger.clone().focus(window, cx));
            cx.simulate_keystrokes("enter");
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let view = view.read(cx);
                assert!(view.root.api().is_open());
                assert!(!view.unusable.is_rendered(window));
                assert!(view.cancel.is_rendered(window));
                assert_eq!(view.content.is_focused(window), !use_cancel);
                assert_eq!(view.cancel.is_focused(window), use_cancel);
            });
            cx.simulate_keystrokes("escape");
            crate::testing::settle(cx);
            view.read_with(cx, |view, _| assert!(!view.root.api().is_open()));
        }
    }
}

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let trigger = self.show_trigger.then(|| {
            PopoverTrigger::bind(
                Some(&self.root),
                "share".into(),
                self.focus.clone(),
                None,
                PopoverTriggerProps {
                    shortcut: self.shortcut.clone(),
                    label: Some("Share".into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().h(px(30.)).child("Share"),
            )
        });
        let content = PopoverContent::bind(
            &self.root,
            self.content_focus.clone(),
            PopoverContentProps::default(),
            window,
            cx,
            |_| {
                div()
                    .debug_selector(|| "popover-copy-link".into())
                    .w(px(100.))
                    .h(px(100.))
                    .child("Copy link")
            },
        );
        bind_shortcuts(
            div().children(trigger).children(content),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
}

#[gpui::test]
async fn mounted_popover_close_value_reaches_typed_callback_and_waiter(cx: &mut TestAppContext) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        root: Popover::new(
            PopoverOptions {
                on_open_change: Some(Rc::new({
                    let heard = heard.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, PopoverOpenChangeReason::ClosePress);
                            heard.borrow_mut().push(details.return_value.cloned());
                            if details.return_value.is_some_and(|value| value == "refuse") {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        ),
        shortcut: None,
        shortcuts: SHORTCUTS(window, cx),
        focus: cx.focus_handle().tab_stop(true),
        content_focus: cx.focus_handle(),
        description: Rc::default(),
        show_trigger: true,
    });
    let popup = view.read_with(cx, |view, _| view.root.api().clone());
    let closed = cx.update(|window, cx| popup.open(Default::default(), window, cx));
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let options = crate::popups::PopupChangeOptions {
            reason: Some(PopoverOpenChangeReason::ClosePress),
            event: None,
        };
        assert!(!popup.close(options.clone(), Some("refuse".to_owned()), window, cx));
        assert!(popup.is_open());
        assert!(popup.close(options, Some("accepted".to_owned()), window, cx));
    });
    let result = closed.await;
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(PopoverOpenChangeReason::ClosePress)
    );
    assert_eq!(result.return_value.as_deref(), Some("accepted"));
    assert_eq!(
        *heard.borrow(),
        [Some("refuse".to_owned()), Some("accepted".to_owned())]
    );
}

#[gpui::test]
fn shortcut_rebinds_and_releases_with_the_trigger(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let description = Rc::new(RefCell::new(Vec::new()));
        let observed = description.clone();
        Fixture {
            root: Popover::new(
                PopoverOptions {
                    on_open_change: Some(Rc::new(move |_, details| {
                        observed.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                },
                window,
                cx,
            ),
            shortcut: Some("ctrl+i".into()),
            shortcuts: SHORTCUTS(window, cx),
            focus: cx.focus_handle().tab_stop(true),
            content_focus: cx.focus_handle(),
            description,
            show_trigger: true,
        }
    });
    let focus = view.read_with(cx, |view, _| view.focus.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("ctrl-i");
    crate::testing::settle(cx);
    cx.update(|window, _| {
        let tree: serde_json::Value =
            serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
        let aria = |role| {
            &tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == role)
                .unwrap()["aria"]
        };
        assert_eq!(aria("Button")["keyboard_shortcut"], "Control+I");
        assert_eq!(aria("Dialog")["label"], "Share");
        assert!(aria("Dialog")["description"].is_null());
    });
    view.read_with(cx, |view, _| {
        assert!(view.root.api().is_open());
        assert_eq!(
            *view.description.borrow(),
            vec![PopoverOpenChangeReason::Shortcut]
        );
    });

    view.update(cx, |view, cx| {
        view.shortcut = Some("ctrl+y".into());
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-i");
    view.read_with(cx, |view, _| assert!(view.root.api().is_open()));
    cx.simulate_keystrokes("ctrl-y");
    view.read_with(cx, |view, _| assert!(!view.root.api().is_open()));

    for keys in [None, Some("ctrl+y"), None, Some("ctrl+y")] {
        view.update(cx, |view, cx| {
            view.shortcut = keys.map(Into::into);
            cx.notify();
        });
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.shortcuts.read(cx).registration_count(),
                usize::from(keys.is_some())
            );
        });
        if keys.is_none() {
            cx.simulate_keystrokes("ctrl-y");
            view.read_with(cx, |view, _| assert!(!view.root.api().is_open()));
        }
    }

    view.update(cx, |view, cx| {
        view.show_trigger = false;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        assert!(view.shortcuts.read(cx).list(Default::default()).is_empty());
    });
    cx.simulate_keystrokes("ctrl-y");
    view.read_with(cx, |view, _| assert!(!view.root.api().is_open()));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn mounted_popover_warns_only_for_accepted_unanswered_owner_requests(cx: &mut TestAppContext) {
    use crate::kernel::dev::{enabled, events};

    if !enabled() {
        return;
    }
    events::take("popover");
    let options = |open, cancel| PopoverOptions {
        open: Some(open),
        on_open_change: Some(Rc::new(move |_, details| {
            if cancel {
                details.cancel();
            }
        })),
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        root: Popover::new(options(false, false), window, cx),
        shortcut: None,
        shortcuts: SHORTCUTS(window, cx),
        focus: cx.focus_handle().tab_stop(true),
        content_focus: cx.focus_handle(),
        description: Rc::default(),
        show_trigger: true,
    });
    crate::testing::settle(cx);

    let created = events::take("popover");
    let id = created
        .iter()
        .find(|event| event["action"] == "create")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    let request = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            let api = view.read(cx).root.api().clone();
            drop(api.open(Default::default(), window, cx));
        })
    };
    let configure = |cx: &mut gpui::VisualTestContext, open, cancel| {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.root.configure(options(open, cancel), window, cx);
                cx.notify();
            });
        });
    };
    let advance = |cx: &mut gpui::VisualTestContext, millis| {
        cx.executor().advance_clock(Duration::from_millis(millis));
        cx.run_until_parked();
    };
    let warnings = || {
        events::take("popover")
            .into_iter()
            .filter(|event| event["id"] == id && event["type"] == "warn")
            .collect::<Vec<_>>()
    };

    request(cx);
    advance(cx, 600);
    configure(cx, false, false);
    assert!(warnings().is_empty());
    advance(cx, 500);
    let missed = warnings();
    assert_eq!(missed.len(), 1, "{missed:?}");
    let message = missed[0]["message"].as_str().unwrap();
    assert!(message.contains("asked to open (`imperative`, `programmatic`)"));
    assert!(message.contains("`open` stayed false"));
    assert!(message.contains("`on_open_change`"));

    for delay in [0, 600] {
        request(cx);
        advance(cx, delay);
        configure(cx, true, false);
        view.read_with(cx, |view, _| assert!(view.root.api().is_open()));
        configure(cx, false, false);
        advance(cx, 1500);
        assert!(warnings().is_empty());
    }

    configure(cx, false, true);
    request(cx);
    advance(cx, 1500);
    let events = events::take("popover");
    assert!(
        events.iter().all(|event| event["type"] != "warn"),
        "{events:?}"
    );
    assert!(events.iter().any(|event| {
        event["id"] == id
            && event["type"] == "change"
            && event["canceled"] == true
            && event["controlled"] == true
    }));
    view.read_with(cx, |view, _| assert!(!view.root.api().is_open()));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn popover_root_drop_clears_warning_with_the_controller_retained(cx: &mut TestAppContext) {
    use crate::kernel::dev::{enabled, events};

    if !enabled() {
        return;
    }
    struct Empty;
    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    events::take("popover");
    let controller = cx.update(|window, cx| {
        let root = Popover::<(), String>::new(
            PopoverOptions {
                open: Some(false),
                ..Default::default()
            },
            window,
            cx,
        );
        let controller = root.api().clone();
        drop(controller.open(Default::default(), window, cx));
        assert!(!controller.is_open());
        drop(root);
        controller
    });
    cx.executor().advance_clock(Duration::from_millis(1500));
    cx.run_until_parked();
    assert!(controller.popup.detached());
    let events = events::take("popover");
    assert!(events.iter().any(|event| event["type"] == "change"));
    assert!(
        events.iter().all(|event| event["type"] != "warn"),
        "{events:?}"
    );
}

#[cfg(debug_assertions)]
#[gpui::test]
fn popover_owner_close_unmounts_content_and_completes_once(cx: &mut TestAppContext) {
    let completed = Rc::new(RefCell::new(Vec::new()));
    let on_complete: Rc<dyn Fn(bool)> = {
        let completed = completed.clone();
        Rc::new(move |open| completed.borrow_mut().push(open))
    };
    let options = |open| PopoverOptions {
        open: Some(open),
        on_open_change_complete: Some(on_complete.clone()),
        ..Default::default()
    };
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        root: Popover::new(options(false), window, cx),
        shortcut: None,
        shortcuts: SHORTCUTS(window, cx),
        focus: cx.focus_handle().tab_stop(true),
        content_focus: cx.focus_handle(),
        description: Rc::default(),
        show_trigger: true,
    });
    crate::testing::settle(cx);
    assert!(cx.debug_bounds("popover-copy-link").is_none());
    assert!(completed.borrow().is_empty());

    for open in [true, false, false] {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.root.configure(options(open), window, cx);
                cx.notify();
            });
        });
        crate::testing::settle(cx);
        view.read_with(cx, |view, _| {
            assert_eq!(view.root.api().is_open(), open);
            assert_eq!(view.root.api().popup.state().mounted, open);
        });
        assert_eq!(cx.debug_bounds("popover-copy-link").is_some(), open);
    }
    assert_eq!(*completed.borrow(), [true, false]);
}

#[gpui::test]
fn canceled_popover_stays_closed_and_accepted_close_finishes_after_exit(cx: &mut TestAppContext) {
    use std::cell::Cell;

    let veto = Rc::new(Cell::new(true));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (view, cx) = cx.add_window_view(|window, cx| Fixture {
        root: Popover::new(
            PopoverOptions {
                exit_duration: Duration::from_millis(160),
                on_open_change: Some({
                    let veto = veto.clone();
                    Rc::new(move |_, details| {
                        if veto.get() {
                            details.cancel();
                        }
                    })
                }),
                on_open_change_complete: Some({
                    let changes = changes.clone();
                    Rc::new(move |open| changes.borrow_mut().push(open))
                }),
                ..Default::default()
            },
            window,
            cx,
        ),
        shortcut: Some("ctrl+i".into()),
        shortcuts: SHORTCUTS(window, cx),
        focus: cx.focus_handle().tab_stop(true),
        content_focus: cx.focus_handle(),
        description: Rc::default(),
        show_trigger: true,
    });
    let focus = view.read_with(cx, |view, _| view.focus.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_keystrokes("ctrl-i");
    assert!(changes.borrow().is_empty());
    assert!(!view.read_with(cx, |view, _| view.root.api().popup.state().mounted));
    veto.set(false);
    cx.simulate_keystrokes("ctrl-i");
    crate::testing::settle(cx);
    assert_eq!(*changes.borrow(), [true]);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |view, _| {
        assert!(!view.root.api().is_open());
        assert!(view.root.api().popup.state().mounted);
    });
    assert_eq!(*changes.borrow(), [true]);
    cx.executor().advance_clock(Duration::from_millis(160));
    crate::testing::settle(cx);
    assert!(!view.read_with(cx, |view, _| view.root.api().popup.state().mounted));
    assert_eq!(*changes.borrow(), [true, false]);
}

#[gpui::test]
fn active_popover_trigger_replaces_the_controllers_virtual_anchor(cx: &mut TestAppContext) {
    struct Example {
        card: Popover<usize>,
        first: FocusHandle,
        trigger: FocusHandle,
        content: FocusHandle,
    }

    impl Render for Example {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let first = PopoverTrigger::bind(
                Some(&self.card),
                "view".into(),
                self.first.clone(),
                None,
                PopoverTriggerProps {
                    shortcut: Some("ctrl+v".into()),
                    payload: Some(1),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().w(px(100.)).h(px(24.)).child("View"),
            );
            let trigger = PopoverTrigger::bind(
                None,
                "edit".into(),
                self.trigger.clone(),
                None,
                PopoverTriggerProps {
                    controller: Some(self.card.api().clone()),
                    payload: Some(2),
                    ..Default::default()
                },
                window,
                cx,
                |_| div().w(px(80.)).h(px(24.)).child("Edit"),
            );
            let content = PopoverContent::bind(
                &self.card,
                self.content.clone(),
                Default::default(),
                window,
                cx,
                |_| div().w(px(85.)).h(px(60.)).child("Editor"),
            );
            bind_shortcuts(
                div().child(first).child(trigger).children(content),
                SHORTCUTS(window, cx),
                |_, _| Default::default(),
            )
        }
    }

    let controller = create_popover_controller::<usize, String>();
    let (example, cx) = cx.add_window_view(|window, cx| Example {
        card: Popover::new(
            PopoverOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            window,
            cx,
        ),
        first: cx.focus_handle().tab_stop(true),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let _finished = controller.open(
            crate::popups::PopupOpenOptions {
                payload: Some(1),
                anchor: Some(gpui::point(px(180.), px(100.)).into()),
                ..Default::default()
            },
            window,
            cx,
        );
    });
    crate::testing::settle(cx);
    assert_eq!(controller.popup.geometry().unwrap().anchor.width, px(0.));
    assert_eq!(controller.popup.state().trigger.as_deref(), Some("view"));
    let focus = example.read_with(cx, |example, _| example.trigger.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    crate::testing::settle(cx);
    assert_eq!(controller.get_payload(), Some(2));
    assert_eq!(controller.popup.state().trigger, Some("edit".into()));
    assert_eq!(controller.popup.geometry().unwrap().anchor.width, px(80.));

    // The shortcut belongs to View, but Edit owns the open panel.
    cx.simulate_keystrokes("ctrl-v");
    crate::testing::settle(cx);
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), Some(2));
    assert_eq!(controller.popup.state().trigger.as_deref(), Some("edit"));
    cx.simulate_keystrokes("ctrl-v");
    crate::testing::settle(cx);
    assert!(controller.is_open());
    assert_eq!(controller.get_payload(), Some(1));
    assert_eq!(controller.popup.state().trigger.as_deref(), Some("view"));
}

#[gpui::test]
fn shortcut_slot_uses_explicit_keys_before_trigger_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert!(
            PopoverShortcut::bind::<(), String>(None, Default::default(), cx, |_| panic!(
                "absent shortcut rendered"
            ),)
            .is_none()
        );
        let props = PopoverTriggerProps::<(), String> {
            shortcut: Some("ctrl+i".into()),
            ..Default::default()
        };
        for (shortcut, expected) in [(Some("ctrl+y".into()), "Y"), (None, "I")] {
            let result = PopoverShortcut::bind(
                Some(&props),
                PopoverShortcutProps { shortcut },
                cx,
                |state| {
                    assert!(
                        state.text.trim_end_matches('\u{2069}').ends_with(expected),
                        "{}",
                        state.text
                    );
                    div().into_any_element()
                },
            );
            assert!(result.is_some());
        }
    });
}

#[gpui::test]
fn popover_arrow_tracks_the_resolved_side_and_offset(cx: &mut TestAppContext) {
    use crate::platform::{PhysicalSide, PopupGeometry};
    struct Example {
        card: Rc<Popover>,
        focus: FocusHandle,
        seen: Rc<RefCell<Option<PopupGeometry>>>,
        graphic: Option<gpui::Size<gpui::Pixels>>,
        side: Side,
        anchor: gpui::Point<gpui::Pixels>,
    }
    impl Render for Example {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let card = self.card.clone();
            let seen = self.seen.clone();
            let graphic = self.graphic;
            let content = PopoverContent::bind(
                &self.card,
                self.focus.clone(),
                PopoverContentProps {
                    side: Some(self.side),
                    anchor: Some(self.anchor.into()),
                    arrow_padding: Some(px(12.)),
                    ..Default::default()
                },
                window,
                cx,
                move |_| {
                    div()
                        .debug_selector(|| "arrow-panel".into())
                        .w(px(100.))
                        .h(px(60.))
                        .children(graphic.map(|size| {
                            PopoverArrow::bind(&card, |arrow| {
                                seen.replace(arrow.geometry);
                                div()
                                    .debug_selector(|| "arrow-graphic".into())
                                    .w(size.width)
                                    .h(size.height)
                                    .into_any_element()
                            })
                        }))
                },
            );
            div().children(content)
        }
    }
    for (side, x, y, placed, arrow_offset, clamped) in [
        (Side::Top, 120., 2., PhysicalSide::Bottom, 50., false),
        (Side::Top, 120., 120., PhysicalSide::Top, 50., false),
        (Side::Bottom, 2., 90., PhysicalSide::Bottom, 12., true),
        (Side::Right, 120., 90., PhysicalSide::Right, 30., false),
        (Side::Left, 220., 90., PhysicalSide::Left, 30., false),
    ] {
        let seen = Rc::new(RefCell::new(None));
        let (view, cx) = cx.add_window_view(|w, cx| Example {
            card: Rc::new(Popover::new(
                PopoverOptions {
                    default_open: true,
                    exit_duration: std::time::Duration::from_millis(200),
                    ..Default::default()
                },
                w,
                cx,
            )),
            focus: cx.focus_handle(),
            graphic: None,
            seen: seen.clone(),
            side,
            anchor: gpui::point(px(x), px(y)),
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        assert!(seen.borrow().is_none());
        for (width, height) in [(12., 6.), (18., 10.)] {
            crate::popups::LAST_ARROW_HIDDEN.set(None);
            view.update(cx, |v, cx| {
                v.graphic = Some(gpui::size(px(width), px(height)));
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(crate::popups::LAST_ARROW_HIDDEN.take(), Some(true));
            let geometry = seen.borrow().expect("positioned arrow");
            assert_eq!(geometry.side, placed);
            assert_eq!(geometry.arrow_offset, px(arrow_offset));
            let expected = match placed {
                PhysicalSide::Right | PhysicalSide::Left => 30. - height / 2.,
                _ if clamped => 12.,
                _ => 50. - width / 2.,
            };
            #[cfg(debug_assertions)]
            {
                let panel = cx.debug_bounds("arrow-panel").unwrap();
                let graphic = cx.debug_bounds("arrow-graphic").unwrap();
                if matches!(placed, PhysicalSide::Right | PhysicalSide::Left) {
                    assert_eq!(
                        graphic.center().x,
                        if placed == PhysicalSide::Right {
                            panel.left()
                        } else {
                            panel.right()
                        }
                    );
                    assert_eq!(graphic.top() - panel.top(), px(expected));
                } else {
                    assert_eq!(
                        graphic.center().y,
                        if placed == PhysicalSide::Bottom {
                            panel.top()
                        } else {
                            panel.bottom()
                        }
                    );
                    assert_eq!(graphic.left() - panel.left(), px(expected));
                }
            }
            let placement = view.read_with(cx, |v, _| {
                v.card.api().popup.geometry().unwrap().arrow.unwrap()
            });
            assert_eq!(placement.offset, px(expected));
            assert_eq!(placement.clamped, clamped);
            cx.update(|w, cx| {
                w.simulate_next_frame(cx);
            });
            crate::testing::settle(cx);
            assert_eq!(seen.borrow().unwrap().arrow, Some(placement));
        }
        #[cfg(debug_assertions)]
        {
            let graphic = cx.debug_bounds("arrow-graphic").unwrap();
            let popup = view.read_with(cx, |v, _| v.card.api().clone());
            cx.update(|w, cx| assert!(popup.close(Default::default(), None, w, cx)));
            crate::testing::settle(cx);
            assert!(popup.popup.state().mounted);
            assert_eq!(cx.debug_bounds("arrow-graphic"), Some(graphic));
            cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
            crate::testing::settle(cx);
        }
        view.update(cx, |v, cx| {
            v.graphic = None;
            cx.notify();
        });
        crate::testing::settle(cx);
        view.read_with(cx, |v, _| {
            assert!(v.card.api().popup.geometry().unwrap().arrow.is_none())
        });
    }
}

#[cfg(debug_assertions)]
mod delayed_hover {
    use super::*;
    use gpui::{Modifiers, point};

    struct HoverFixture {
        popup: Popover,
        disabled: bool,
        cancel_hover: bool,
        trigger: FocusHandle,
        content: FocusHandle,
    }

    impl Render for HoverFixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let cancel = self.cancel_hover;
            let trigger = PopoverTrigger::bind(
                Some(&self.popup),
                "share".into(),
                self.trigger.clone(),
                None,
                PopoverTriggerProps {
                    disabled: self.disabled,
                    shortcut: Some("ctrl+i".into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| {
                    div()
                        .debug_selector(|| "hover-share".into())
                        .w(px(80.))
                        .h(px(32.))
                        .child(
                            div()
                                .size_full()
                                .on_mouse_move(move |_, window, _| {
                                    if cancel {
                                        window.prevent_default();
                                    }
                                })
                                .child("Share"),
                        )
                },
            );
            let panel = PopoverContent::bind(
                &self.popup,
                self.content.clone(),
                Default::default(),
                window,
                cx,
                |_| div().w(px(120.)).h(px(40.)).child("Copy link"),
            );
            bind_shortcuts(
                div().child(trigger).children(panel),
                SHORTCUTS(window, cx),
                |_, _| Default::default(),
            )
        }
    }

    fn options(open_on_hover: bool) -> PopoverOptions {
        PopoverOptions {
            open_on_hover,
            delay: Some(Duration::from_millis(200)),
            ..Default::default()
        }
    }

    #[gpui::test]
    fn shortcut_closes_a_hover_preview_but_controller_open_keeps_it_open(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| HoverFixture {
            popup: Popover::new(options(true), window, cx),
            disabled: false,
            cancel_hover: false,
            trigger: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let controller = view.read_with(cx, |view, _| view.popup.api().clone());
        let trigger = cx.debug_bounds("hover-share").unwrap().center();
        let outside = point(px(400.), px(300.));
        let focus = view.read_with(cx, |view, _| view.trigger.clone());
        for shortcut in [false, true] {
            cx.update(|window, cx| focus.focus(window, cx));
            cx.simulate_mouse_move(trigger, None, Modifiers::default());
            clock.advance_clock(Duration::from_millis(200));
            crate::testing::settle(cx);
            assert!(controller.is_open());
            if shortcut {
                cx.simulate_keystrokes("ctrl-i");
                crate::testing::settle(cx);
                assert!(!controller.is_open());
            } else {
                cx.update(|window, cx| drop(controller.open(Default::default(), window, cx)));
                cx.simulate_mouse_move(outside, None, Modifiers::default());
                crate::testing::settle(cx);
                assert!(
                    controller.is_open(),
                    "a controller claimed the hover preview"
                );
                cx.update(|window, cx| {
                    assert!(controller.close(Default::default(), None, window, cx))
                });
                crate::testing::settle(cx);
            }
        }
    }

    #[gpui::test]
    fn controller_open_supersedes_the_pending_hover_even_after_close(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| HoverFixture {
            popup: Popover::new(options(true), window, cx),
            disabled: false,
            cancel_hover: false,
            trigger: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let controller = view.read_with(cx, |view, _| view.popup.api().clone());
        let trigger = cx.debug_bounds("hover-share").unwrap().center();
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!controller.is_open());
        cx.update(|window, cx| {
            drop(controller.open(Default::default(), window, cx));
            assert!(controller.close(Default::default(), None, window, cx));
        });
        clock.advance_clock(Duration::from_millis(150));
        crate::testing::settle(cx);
        assert!(!controller.is_open());
    }

    #[gpui::test]
    async fn pre_aborted_open_preserves_the_pending_hover_deadline(cx: &mut TestAppContext) {
        use crate::{kernel::ChangeSource, popups::PopupOpenOptions};
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| HoverFixture {
            popup: Popover::new(options(true), window, cx),
            disabled: false,
            cancel_hover: false,
            trigger: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let controller = view.read_with(cx, |view, _| view.popup.api().clone());
        let trigger = cx.debug_bounds("hover-share").unwrap().center();
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        let (abort, signal) = futures_channel::oneshot::channel();
        abort.send(()).unwrap();
        let result = cx
            .update(|window, cx| {
                controller.open(
                    PopupOpenOptions {
                        signal: Some(signal),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            })
            .await;
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(PopoverOpenChangeReason::Imperative)
        );
        assert_eq!(result.source, ChangeSource::Programmatic);
        assert!(result.return_value.is_none());
        assert!(!controller.is_open());
        clock.advance_clock(Duration::from_millis(99));
        cx.run_until_parked();
        assert!(!controller.is_open());
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(controller.is_open());
    }

    #[gpui::test]
    fn canceled_pointer_entry_does_not_start_the_popover_hover_timer(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| HoverFixture {
            popup: Popover::new(options(true), window, cx),
            disabled: false,
            cancel_hover: true,
            trigger: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let controller = view.read_with(cx, |view, _| view.popup.api().clone());
        // Leave the initial pointer position before exercising a real entry.
        cx.simulate_mouse_move(point(px(350.), px(120.)), None, Modifiers::default());
        crate::testing::settle(cx);
        let trigger = cx.debug_bounds("hover-share").unwrap().center();
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(!controller.is_open());
        cx.simulate_mouse_move(point(px(350.), px(120.)), None, Modifiers::default());
        view.update(cx, |view, cx| {
            view.cancel_hover = false;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(controller.is_open());
    }

    #[gpui::test]
    fn popover_checks_live_hover_policy_and_trigger_disable_during_delay(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (view, cx) = cx.add_window_view(|window, cx| HoverFixture {
            popup: Popover::new(options(false), window, cx),
            disabled: false,
            cancel_hover: false,
            trigger: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let controller = view.read_with(cx, |view, _| view.popup.api().clone());
        let trigger = cx.debug_bounds("hover-share").unwrap().center();
        let outside = point(px(350.), px(120.));
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(!controller.is_open());

        cx.simulate_mouse_move(outside, None, Modifiers::default());
        view.update_in(cx, |view, window, cx| {
            view.popup.configure(options(true), window, cx)
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!controller.is_open());

        // Reenabling a disabled trigger does not revive an old hover.
        for disabled in [true, false] {
            view.update(cx, |view, cx| {
                view.disabled = disabled;
                cx.notify();
            });
            cx.run_until_parked();
        }
        clock.advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert!(!controller.is_open());

        cx.simulate_mouse_move(outside, None, Modifiers::default());
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        view.update_in(cx, |view, window, cx| {
            view.popup.configure(options(false), window, cx)
        });
        clock.advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        assert!(!controller.is_open());

        cx.simulate_mouse_move(outside, None, Modifiers::default());
        view.update_in(cx, |view, window, cx| {
            view.popup.configure(options(true), window, cx)
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(trigger, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        assert!(controller.is_open());
    }
}

#[gpui::test]
fn popover_restores_editor_focus_with_reversed_or_app_replaced_selection(cx: &mut TestAppContext) {
    use crate::input::{Input, InputController, create_input_controller};
    use gpui::EntityInputHandler;
    struct Editor {
        root: Popover,
        content: FocusHandle,
        opener: InputController,
        url: InputController,
    }
    impl Render for Editor {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let url = self.url.clone();
            let content = PopoverContent::bind(
                &self.root,
                self.content.clone(),
                Default::default(),
                window,
                cx,
                move |_| {
                    div()
                        .w(px(180.))
                        .h(px(35.))
                        .child(Input::new().controller(&url).default_value("example.org"))
                },
            );
            div()
                .child(
                    Input::new()
                        .controller(&self.opener)
                        .default_value("Hello world"),
                )
                .children(content)
        }
    }
    for replace in [false, true] {
        let mut page = crate::testing::mount(cx, |window, cx| Editor {
            root: Popover::new(Default::default(), window, cx),
            content: cx.focus_handle(),
            opener: create_input_controller(),
            url: create_input_controller(),
        });
        let (popup, opener, url) = page.read(|view, _, _| {
            (
                view.root.api().clone(),
                view.opener.clone(),
                view.url.clone(),
            )
        });
        page.context().update(|window, cx| opener.focus(window, cx));
        page.keys("end");
        if !replace {
            page.keys("shift-left shift-left shift-left shift-left shift-left");
        }
        page.context()
            .update(|window, cx| drop(popup.open(Default::default(), window, cx)));
        page.settle();
        page.context().update(|window, cx| {
            assert!(url.is_focused(window, cx));
            url.editor().unwrap().update(cx, |editor, cx| {
                let selection = editor.selected_text_range(false, window, cx).unwrap();
                assert_eq!(selection.range, 0.."example.org".len());
            });
            if replace {
                assert!(opener.set_value("Hello world link", Default::default(), window, cx));
            }
        });
        page.settle();
        let editor = opener.editor().unwrap();
        if replace {
            editor.update_in(page.context(), |editor, window, cx| {
                editor.set_selected_text_range(16..16, window, cx)
            });
        }
        page.keys("escape");
        assert!(!popup.is_open());
        page.context()
            .update(|window, cx| assert!(opener.is_focused(window, cx)));
        editor.update_in(page.context(), |editor, window, cx| {
            let selection = editor.selected_text_range(false, window, cx).unwrap();
            assert_eq!(selection.range, if replace { 16..16 } else { 6..11 });
            assert_eq!(selection.reversed, !replace);
        });
    }
}
