use super::*;
use crate::{
    dialog::{DialogContent, DialogContentProps, DialogOptions},
    platform::{ShortcutPlatform, format_shortcut},
    popups::{Modal, PopupChangeOptions, PopupOpenOptions},
    shortcuts::{SHORTCUTS, bind_shortcuts},
    testing::{Mounted, mount},
};
use gpui::{
    App, Context, FocusHandle, KeyDownEvent, Keystroke, MouseButton, PlatformInput, Render,
    TestAppContext, Window, div, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type Root = Drawer<&'static str>;

struct SharedDrawer {
    drawer: Root,
    opener: FocusHandle,
    alternate: FocusHandle,
    panel: FocusHandle,
    after: FocusHandle,
    before: FocusHandle,
    successor: Dialog,
    successor_panel: FocusHandle,
    show_trigger: bool,
    prevent_pointer_focus: bool,
    show_before: bool,
    before_takes_focus: bool,
    show_title: bool,
    show_description: bool,
    shortcut: Rc<RefCell<String>>,
}

impl SharedDrawer {
    fn new(drawer: Root, window: &mut Window, cx: &mut App) -> Self {
        Self {
            drawer,
            opener: cx.focus_handle(),
            alternate: cx.focus_handle(),
            panel: cx.focus_handle(),
            after: cx.focus_handle().tab_stop(true),
            before: cx.focus_handle(),
            successor: Dialog::new(DialogOptions::default(), window, cx),
            successor_panel: cx.focus_handle(),
            show_trigger: true,
            prevent_pointer_focus: false,
            show_before: true,
            before_takes_focus: true,
            show_title: false,
            show_description: false,
            shortcut: Rc::default(),
        }
    }
}

impl Render for SharedDrawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drawer = &self.drawer;
        let shortcut = Rc::clone(&self.shortcut);
        let trigger = self.show_trigger.then(|| {
            DrawerTrigger::bind(
                drawer,
                "open".into(),
                self.opener.clone(),
                DrawerTriggerProps {
                    label: Some("Filters".into()),
                    payload: Some("Ada"),
                    shortcut: Some("ctrl+shift+y".into()),
                    ..Default::default()
                },
                window,
                cx,
                |_| {
                    div()
                        .debug_selector(|| "drawer-open".into())
                        .size(px(48.))
                        .when(self.prevent_pointer_focus, |trigger| {
                            trigger.on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default()
                            })
                        })
                        .child(DrawerShortcut::bind(Default::default(), |state| {
                            shortcut.replace(state.text.clone());
                            div().child(state.text)
                        }))
                },
            )
        });
        let alternate = DrawerTrigger::bind(
            drawer,
            "alternate".into(),
            self.alternate.clone(),
            DrawerTriggerProps {
                label: Some("Other filters".into()),
                payload: Some("Grace"),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .debug_selector(|| "drawer-alternate".into())
                    .size(px(48.))
            },
        );
        let panel = DrawerContent::bind(
            drawer,
            self.panel.clone(),
            DrawerContentProps::default(),
            window,
            cx,
            |_, _, _| {
                div()
                    .debug_selector(|| "sheet-content".into())
                    .size(px(160.))
                    .when(self.show_title, |content| {
                        content.child(DrawerTitle::bind(drawer, "Sort and filter".into(), div()))
                    })
                    .when(self.show_description, |content| {
                        content.child(DrawerDescription::bind(
                            drawer,
                            "Narrow this list".into(),
                            div(),
                        ))
                    })
            },
        );
        let viewport =
            DrawerViewport::bind(drawer, div().debug_selector(|| "drawer-viewport".into()));
        let veil = DrawerBackdrop::bind(drawer, |_| {
            div().debug_selector(|| "drawer-backdrop".into())
        });
        let successor = DialogContent::bind(
            &self.successor,
            self.successor_panel.clone(),
            DialogContentProps::default(),
            window,
            cx,
            |_, _, _| div().size(px(128.)),
        );
        let content = div()
            .size_full()
            .when(self.show_before, |page| {
                page.child(div().id("before").when(self.before_takes_focus, |before| {
                    before.track_focus(&self.before.clone().tab_stop(true))
                }))
            })
            .children(trigger)
            .child(div().id("after").track_focus(&self.after))
            .child(alternate)
            .children(viewport)
            .children(veil)
            .children(panel)
            .children(successor);
        bind_shortcuts(content, SHORTCUTS(window, cx), |_, _| Default::default())
    }
}

fn mount_drawer(
    cx: &mut TestAppContext,
    options: DrawerOptions<&'static str>,
) -> Mounted<SharedDrawer> {
    mount(cx, |window, cx| {
        SharedDrawer::new(Drawer::new(options, window, cx), window, cx)
    })
}

#[gpui::test]
fn drawer_parts_remain_asleep_until_activated(cx: &mut TestAppContext) {
    let mut view = mount_drawer(cx, Default::default());
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let trigger = view.part("drawer-open").unwrap();
    assert!(api.model().asleep.get());
    for part in ["drawer-viewport", "drawer-backdrop", "sheet-content"] {
        assert!(view.part(part).is_none(), "{part} rendered while asleep");
    }
    view.hover(trigger);
    let opener = view.read(|view, _, _| view.opener.clone());
    view.context().update(|w, cx| opener.focus(w, cx));
    assert!(view.read(|view, w, _| view.opener.is_focused(w)));
    assert!(api.model().asleep.get());
    assert!(!api.is_open());
    view.click(trigger, Default::default());
    view.settle();
    assert!(api.is_open());
    assert!(!api.model().asleep.get());
    assert!(view.part("sheet-content").is_some());
}

#[gpui::test]
fn drawer_controlled_open_and_controller_proposal_results(cx: &mut TestAppContext) {
    for open in [false, true] {
        let mut view = mount_drawer(
            cx,
            DrawerOptions {
                open: Some(open),
                ..Default::default()
            },
        );
        let api = view.read(|view, _, _| view.drawer.api().clone());
        assert_eq!(api.is_open(), open);
        assert_eq!(api.popup().state().mounted, open);
        assert_eq!(view.part("sheet-content").is_some(), open);
        assert!(!api.model().asleep.get());
        view.context().update(|w, cx| {
            assert!(!api.set_open(open, Default::default(), w, cx));
            assert!(api.toggle(Default::default(), w, cx));
            assert_eq!(api.is_open(), open);
        });
    }
    let veto = Rc::new(Cell::new(false));
    let check_veto = Rc::clone(&veto);
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            on_open_change: Some(Rc::new(move |_, details| {
                if check_veto.get() {
                    details.cancel();
                }
            })),
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    view.context().update(|w, cx| {
        assert!(api.set_open(true, Default::default(), w, cx));
        assert!(!api.set_open(true, Default::default(), w, cx));
        veto.set(true);
        assert!(!api.close(Default::default(), None, w, cx));
        assert!(api.is_open());
        veto.set(false);
        assert!(api.close(Default::default(), None, w, cx));
        assert!(!api.close(Default::default(), None, w, cx));
    });
}

#[gpui::test]
fn drawer_escape_owns_custom_content_and_returns_to_the_live_opener(cx: &mut TestAppContext) {
    for keyboard in [false, true] {
        let mut view = mount_drawer(cx, Default::default());
        let trigger = view.part("drawer-open").unwrap();
        if keyboard {
            let handle = view.read(|view, _, _| view.opener.clone());
            view.context().update(|w, cx| handle.focus(w, cx));
            view.keys("enter");
        } else {
            view.click(trigger, Default::default());
        }
        view.settle();
        assert!(view.part("sheet-content").is_some());
        assert!(view.read(|view, w, _| view.panel.is_focused(w)));
        let event = view.context().update(|w, cx| {
            w.dispatch_event(
                PlatformInput::KeyDown(KeyDownEvent {
                    keystroke: Keystroke {
                        key: "escape".into(),
                        ..Default::default()
                    },
                    is_held: false,
                    prefer_character_input: false,
                }),
                cx,
            )
        });
        assert!(event.default_prevented);
        view.context()
            .executor()
            .advance_clock(Duration::from_secs(1));
        view.settle();
        assert!(view.part("sheet-content").is_none());
        assert!(view.read(|view, w, _| view.opener.is_focused(w)));
    }
    let mut view = mount_drawer(cx, Default::default());
    let trigger = view.part("drawer-open").unwrap();
    view.click(trigger, Default::default());
    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.show_trigger = false;
        cx.notify();
    });
    view.settle();
    view.keys("escape");
    view.settle();
    assert!(view.read(|view, w, _| view.after.is_focused(w)));
}

#[gpui::test]
fn drawer_and_successor_dialog_keep_focus_return_after_the_drawer_leaves(cx: &mut TestAppContext) {
    for initial in [false, true] {
        let mut view = mount_drawer(cx, Default::default());
        let (before, successor) =
            view.read(|view, _, _| (view.before.clone(), view.successor.api().clone()));
        let root = view.root().clone();
        let api = view.context().update(|w, cx| {
            before.focus(w, cx);
            root.update(cx, |view, cx| {
                if initial {
                    view.drawer = Drawer::new(
                        DrawerOptions {
                            default_open: true,
                            ..Default::default()
                        },
                        w,
                        cx,
                    );
                    cx.notify();
                } else {
                    assert!(view.drawer.api().set_open(true, Default::default(), w, cx));
                }
                view.drawer.api().clone()
            })
        });
        view.settle();
        assert!(view.read(|view, w, _| view.panel.is_focused(w)));
        view.context().update(|w, cx| {
            assert!(successor.set_open(true, Default::default(), w, cx));
        });
        view.settle();
        view.context().update(|w, cx| {
            assert!(api.close(Default::default(), None, w, cx));
        });
        view.settle();
        assert!(view.read(|view, w, _| view.successor_panel.is_focused(w)));
        view.keys("escape");
        view.settle();
        assert!(view.read(|view, w, _| view.before.is_focused(w)));
    }
}

#[gpui::test]
fn drawer_imperative_close_keeps_focus_already_on_the_page(cx: &mut TestAppContext) {
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            modal: DialogModal::None,
            ..Default::default()
        },
    );
    let (api, after) = view.read(|view, _, _| (view.drawer.api().clone(), view.after.clone()));
    let trigger = view.part("drawer-open").unwrap();
    view.click(trigger, Default::default());
    view.settle();
    assert!(api.is_open());
    view.context().update(|w, cx| {
        after.focus(w, cx);
        assert!(api.close(Default::default(), None, w, cx));
    });
    view.settle();
    assert!(view.read(|view, w, _| view.after.is_focused(w)));
}

#[gpui::test]
fn drawer_trigger_payload_handover_and_open_veto_use_the_mounted_roles(cx: &mut TestAppContext) {
    let opens = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let refuse_payload = Rc::new(Cell::new(false));
    let refuse_open = Rc::new(Cell::new(false));
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            modal: DialogModal::None,
            on_payload_change: Some(Rc::new({
                let payloads = Rc::clone(&payloads);
                let refuse = Rc::clone(&refuse_payload);
                move |payload, details| {
                    payloads
                        .borrow_mut()
                        .push((payload.copied(), details.reason));
                    if refuse.get() {
                        details.cancel();
                    }
                }
            })),
            on_open_change: Some(Rc::new({
                let opens = Rc::clone(&opens);
                let refuse = Rc::clone(&refuse_open);
                move |open, details| {
                    opens.borrow_mut().push(open);
                    if open && refuse.get() {
                        details.cancel();
                    }
                }
            })),
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let first = view.part("drawer-open").unwrap();
    let second = view.part("drawer-alternate").unwrap();
    view.click(first, Default::default());
    view.click(second, Default::default());
    assert_eq!(api.get_payload(), Some("Grace"));
    assert_eq!(*opens.borrow(), [true]);
    assert_eq!(
        *payloads.borrow(),
        [
            (Some("Ada"), DrawerPayloadChangeReason::TriggerPress),
            (Some("Grace"), DrawerPayloadChangeReason::TriggerPress),
        ]
    );
    assert_eq!(api.popup().state().trigger.as_deref(), Some("alternate"));
    refuse_payload.set(true);
    view.click(first, Default::default());
    assert_eq!(api.get_payload(), Some("Grace"));
    assert_eq!(api.popup().state().trigger.as_deref(), Some("open"));
    view.context().update(|w, cx| {
        assert!(api.close(Default::default(), None, w, cx));
    });
    refuse_payload.set(false);
    refuse_open.set(true);
    view.click(first, Default::default());
    assert!(!api.is_open());
    assert_eq!(api.get_payload(), Some("Grace"));
    assert!(payloads.borrow().ends_with(&[
        (Some("Ada"), DrawerPayloadChangeReason::TriggerPress),
        (Some("Grace"), DrawerPayloadChangeReason::TriggerPress),
    ]));
}

#[gpui::test]
async fn drawer_repeated_open_calls_share_a_close_outcome_and_keep_the_opener(
    cx: &mut TestAppContext,
) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            on_payload_change: Some(Rc::new({
                let heard = Rc::clone(&heard);
                move |payload, details| {
                    heard.borrow_mut().push((payload.copied(), details.reason));
                    if payload == Some(&"deny") {
                        details.cancel();
                    }
                }
            })),
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let trigger = view.part("drawer-open").unwrap();
    view.click(trigger, Default::default());
    let (first, second) = view.context().update(|w, cx| {
        let first = api.open(PopupOpenOptions::default(), w, cx);
        let with = |payload| PopupOpenOptions {
            payload: Some(payload),
            ..Default::default()
        };
        drop(api.open(with("Ada"), w, cx));
        let second = api.open(with("Grace"), w, cx);
        drop(api.open(with("deny"), w, cx));
        assert_eq!(api.get_payload(), Some("Grace"));
        assert_eq!(api.popup().state().trigger.as_deref(), Some("open"));
        assert_eq!(
            *heard.borrow(),
            [
                (Some("Ada"), DrawerPayloadChangeReason::TriggerPress),
                (Some("Grace"), DrawerPayloadChangeReason::Imperative),
                (Some("deny"), DrawerPayloadChangeReason::Imperative),
            ]
        );
        assert!(api.close(Default::default(), Some("done".into()), w, cx));
        (first, second)
    });
    assert_eq!(first.await.return_value.as_deref(), Some("done"));
    assert_eq!(second.await.return_value.as_deref(), Some("done"));

    for toggle in [true, false] {
        view.context().update(|w, cx| {
            drop(api.open(
                PopupOpenOptions {
                    payload: Some("Ada"),
                    ..Default::default()
                },
                w,
                cx,
            ));
            assert!(api.close(Default::default(), None, w, cx));
            let options = PopupChangeOptions {
                reason: Some(DrawerOpenChangeReason::TriggerPress),
                ..Default::default()
            };
            assert!(if toggle {
                api.toggle(options, w, cx)
            } else {
                api.set_open(true, options, w, cx)
            });
            assert_eq!(api.get_payload(), None);
            assert_eq!(
                heard.borrow().last().copied(),
                Some((None, DrawerPayloadChangeReason::Imperative))
            );
            assert!(api.close(Default::default(), None, w, cx));
        });
    }
}

#[gpui::test]
fn drawer_untitled_content_uses_trigger_name_and_shortcut_uses_native_platform(
    cx: &mut TestAppContext,
) {
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            modal: DialogModal::None,
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    assert!(view.part("drawer-open").is_some());
    let platform = view.read(|_, _, cx| {
        if crate::platform::is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        }
    });
    assert_eq!(
        view.read(|view, _, _| view.shortcut.borrow().clone()),
        format_shortcut("ctrl+shift+y", platform)
    );
    let opener = view.read(|view, _, _| view.opener.clone());
    view.context().update(|w, cx| opener.focus(w, cx));
    view.keys("ctrl-shift-y");
    view.settle();
    assert!(api.is_open());
    assert_eq!(api.popup().state().modal, Modal::None);
    assert_eq!(api.popup().state().named, Some(true));
    assert_eq!(api.popup().state().titled, Some(false));
    assert!(!api.popup().state().described);
    let tree = view.accessibility_tree().unwrap().to_string();
    assert!(
        tree.contains("Dialog") && tree.contains("Filters"),
        "{tree}"
    );
    let root = view.root().clone();
    root.update(view.context(), |view, cx| {
        view.show_title = true;
        view.show_description = true;
        cx.notify();
    });
    view.settle();
    let tree = view.accessibility_tree().unwrap().to_string();
    for name in ["Dialog", "Sort and filter", "Narrow this list"] {
        assert!(tree.contains(name), "{tree}");
    }
    root.update(view.context(), |view, cx| {
        view.show_title = false;
        view.show_description = false;
        cx.notify();
    });
    view.settle();
    assert!(!api.popup().state().described);
    assert_eq!(api.popup().state().titled, Some(false));
    assert_eq!(api.popup().state().named, Some(true));
}

#[gpui::test]
fn drawer_layers_use_the_live_trigger_when_an_earlier_focus_target_disappears(
    cx: &mut TestAppContext,
) {
    for remove in [true, false] {
        let mut view = mount_drawer(cx, Default::default());
        let (before, api, successor) = view.read(|view, _, _| {
            (
                view.before.clone(),
                view.drawer.api().clone(),
                view.successor.api().clone(),
            )
        });
        view.context().update(|w, cx| {
            before.focus(w, cx);
            assert!(api.set_open(true, Default::default(), w, cx));
        });
        view.settle();
        let root = view.root().clone();
        root.update(view.context(), |view, cx| {
            view.show_before = !remove;
            view.before_takes_focus = false;
            cx.notify();
        });
        view.settle();
        view.context().update(|w, cx| {
            assert!(successor.set_open(true, Default::default(), w, cx));
        });
        view.settle();
        view.context().update(|w, cx| {
            assert!(api.close(Default::default(), None, w, cx));
        });
        view.settle();
        view.keys("escape");
        view.settle();
        assert!(view.read(|view, w, _| view.opener.is_focused(w)));
    }
}

#[gpui::test]
fn drawer_ignores_a_keydown_without_a_key(cx: &mut TestAppContext) {
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            default_open: true,
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let result = view.context().update(|w, cx| {
        w.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::default(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        )
    });
    assert!(api.is_open());
    assert!(!result.default_prevented);
    assert!(view.read(|view, w, _| view.panel.is_focused(w)));
}

#[gpui::test]
fn drawer_unchanged_render_preserves_the_current_session_and_unmount_releases_it(
    cx: &mut TestAppContext,
) {
    let completes = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            on_open_change_complete: Some(Rc::new({
                let completes = Rc::clone(&completes);
                move |open| completes.borrow_mut().push(open)
            })),
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let trigger = view.part("drawer-open").unwrap();
    view.click(trigger, Default::default());
    view.settle();
    view.context()
        .executor()
        .advance_clock(Duration::from_secs(1));
    view.settle();
    assert!(api.is_open());
    let snap = api.get_snap_point();
    let geometry = view.part("sheet-content").unwrap();
    let before_count = completes.borrow().len();
    let root = view.root().clone();
    root.update(view.context(), |_, cx| cx.notify());
    view.settle();
    assert_eq!(view.part("sheet-content"), Some(geometry));
    assert_eq!(api.get_snap_point(), snap);
    assert_eq!(api.get_payload(), Some("Ada"));
    assert_eq!(completes.borrow().len(), before_count);
    assert!(view.read(|view, w, _| view.panel.is_focused(w)));
    let model = Rc::downgrade(&api.model());
    drop(api);
    drop(root);
    view.unmount();
    // GPUI reclaims entities dropped outside an update on the next application turn.
    cx.update(|_| {});
    cx.run_until_parked();
    assert!(model.upgrade().is_none());
}

#[gpui::test]
fn drawer_live_side_and_controlled_snap_converge_with_initial_options(cx: &mut TestAppContext) {
    let opened = DrawerOptions {
        default_open: true,
        snap_points: vec![SnapPoint::Number(0.125), SnapPoint::Number(0.25)],
        ..Default::default()
    };
    let changed = DrawerOptions {
        side: DrawerSide::Left,
        snap_point: Some(Some(SnapPoint::Number(0.25))),
        driver: DrawerDriver::Pointer,
        ..opened.clone()
    };
    let mut view = mount_drawer(cx, opened);
    let initial_position = view.part("sheet-content").unwrap();
    let page = view.root().clone();
    view.context().update(|w, cx| {
        page.update(cx, |view, cx| {
            view.drawer.configure(changed.clone(), w, cx);
            cx.notify();
        });
    });
    view.settle();
    let changed_position = view.part("sheet-content").unwrap();
    assert_ne!(changed_position, initial_position);
    assert_eq!(
        view.read(|view, _, _| view.drawer.api().get_snap_point()),
        Some(SnapPoint::Number(0.25))
    );
    let mut fresh = mount_drawer(cx, changed);
    assert_eq!(fresh.part("sheet-content"), Some(changed_position));
}

#[gpui::test]
fn drawer_controller_snap_proposal_reports_real_changes_and_forwards_input(
    cx: &mut TestAppContext,
) {
    let observed = Rc::new(Cell::new(None));
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            snap_points: vec![SnapPoint::Number(0.5), SnapPoint::Number(1.)],
            on_snap_point_change: Some(Rc::new({
                let observed = Rc::clone(&observed);
                move |point, details| {
                    observed.set(Some((point, details.reason, details.event.is_some())))
                }
            })),
            ..Default::default()
        },
    );
    let api = view.read(|view, _, _| view.drawer.api().clone());
    view.context().update(|w, cx| {
        let point = SnapPoint::Number(1.);
        let event = crate::kernel::InputEvent::Key(KeyDownEvent {
            keystroke: Keystroke::default(),
            is_held: false,
            prefer_character_input: false,
        });
        assert!(api.set_snap_point(
            point,
            Some(crate::kernel::ChangeOptions {
                reason: Some(DrawerSnapPointChangeReason::Imperative),
                event: Some(event),
            }),
            w,
            cx,
        ));
        assert!(!api.set_snap_point(point, None, w, cx));
        assert_eq!(
            observed.get(),
            Some((point, DrawerSnapPointChangeReason::Imperative, true))
        );
    });
}

#[gpui::test]
fn drawer_controlled_snap_reports_an_accepted_proposal_before_owner_feedback(
    cx: &mut TestAppContext,
) {
    let low = SnapPoint::Number(0.25);
    let high = SnapPoint::Number(1.);
    let veto = Rc::new(Cell::new(false));
    let reports = Rc::new(RefCell::new(Vec::new()));
    let options = DrawerOptions {
        default_open: true,
        snap_points: vec![low, high],
        snap_point: Some(Some(low)),
        on_snap_point_change: Some(Rc::new({
            let veto = Rc::clone(&veto);
            let reports = Rc::clone(&reports);
            move |point, change| {
                reports.borrow_mut().push(point);
                if veto.get() {
                    change.cancel();
                }
            }
        })),
        ..Default::default()
    };
    let mut view = mount_drawer(cx, options.clone());
    let api = view.read(|view, _, _| view.drawer.api().clone());
    let page = view.root().clone();
    view.context().update(|w, cx| {
        assert!(!api.set_snap_point(low, None, w, cx));
        veto.set(true);
        assert!(!api.set_snap_point(high, None, w, cx));
        veto.set(false);
        assert!(api.set_snap_point(high, None, w, cx));
        assert_eq!(api.get_snap_point(), Some(low));
        let mut next = options;
        next.snap_point = Some(Some(high));
        page.update(cx, |view, cx| view.drawer.configure(next, w, cx));
        assert_eq!(api.get_snap_point(), Some(high));
        assert!(!api.set_snap_point(high, None, w, cx));
    });
    assert_eq!(*reports.borrow(), [high, high]);
}

#[gpui::test]
fn drawer_payload_is_visible_before_open_and_rollback_survives_a_payload_veto(
    cx: &mut TestAppContext,
) {
    let controller = Rc::new(create_drawer_controller::<&'static str, String>());
    let popup = Rc::downgrade(&controller);
    let opened_with = Rc::new(RefCell::new(Vec::new()));
    let refuse_open = Rc::new(Cell::new(false));
    let mut view = mount_drawer(
        cx,
        DrawerOptions {
            controller: Some(controller.as_ref().clone()),
            on_payload_change: Some(Rc::new({
                let refuse_open = Rc::clone(&refuse_open);
                move |payload, details| {
                    if refuse_open.get() && payload == Some(&"Ada") {
                        details.cancel();
                    }
                }
            })),
            on_open_change: Some(Rc::new({
                let opened_with = Rc::clone(&opened_with);
                let refuse_open = Rc::clone(&refuse_open);
                move |open, details| {
                    if open {
                        let payload = popup.upgrade().and_then(|popup| popup.get_payload());
                        opened_with.borrow_mut().push(payload);
                        if refuse_open.get() {
                            details.cancel();
                        }
                    }
                }
            })),
            ..Default::default()
        },
    );
    let trigger = view.part("drawer-open").unwrap();
    let other = view.part("drawer-alternate").unwrap();
    view.click(trigger, Default::default());
    assert_eq!(*opened_with.borrow(), [Some("Ada")]);
    view.context().update(|w, cx| {
        assert!(controller.close(Default::default(), None, w, cx));
    });
    refuse_open.set(true);
    view.click(other, Default::default());
    assert_eq!(*opened_with.borrow(), [Some("Ada"), Some("Grace")]);
    assert!(!controller.is_open());
    assert_eq!(controller.get_payload(), Some("Ada"));
}

#[gpui::test]
fn drawer_pointer_activation_returns_to_its_trigger_even_when_mouse_down_keeps_focus_elsewhere(
    cx: &mut TestAppContext,
) {
    for earlier_open in [false, true] {
        let mut view = mount_drawer(cx, Default::default());
        let root = view.root().clone();
        let before = view.read(|view, _, _| view.before.clone());
        view.context().update(|w, cx| {
            before.focus(w, cx);
            root.update(cx, |view, cx| {
                view.prevent_pointer_focus = true;
                if earlier_open {
                    view.drawer = Drawer::new(
                        DrawerOptions {
                            default_open: true,
                            ..Default::default()
                        },
                        w,
                        cx,
                    );
                }
                cx.notify();
            });
        });
        view.settle();
        if earlier_open {
            view.keys("escape");
            assert!(view.read(|view, w, _| view.before.is_focused(w)));
        }
        let trigger = view.part("drawer-open").unwrap();
        view.click(trigger, Default::default());
        view.settle();
        assert!(view.read(|view, _, _| view.drawer.api().is_open()));
        view.keys("escape");
        assert!(view.read(|view, w, _| view.opener.is_focused(w)));
    }
}
