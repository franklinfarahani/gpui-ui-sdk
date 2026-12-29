use super::*;
use crate::{
    kernel::{ChangeSource, with_source},
    page::create_overlays,
    popups::{PopupChangeOptions, PopupOpenOptions, PopupResultReason},
    testing::mount,
};
use futures_channel::oneshot;
use gpui::{Context, Modifiers, Render, TestAppContext, div, point, prelude::*, px};

struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[gpui::test]
async fn idle_confirmation_opens_synchronously_and_serializes_independent_answers(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let confirm = create_confirm::<&str>(None);
    let root = cx.update(|window, cx| {
        AlertDialog::new(
            AlertDialogOptions {
                controller: Some(confirm.controller.clone()),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let (quit, signal) = oneshot::channel();
    let (late, abort) = oneshot::channel();
    let (first, second, third) = cx.update(|window, cx| {
        let first = confirm.ask(Some("Acme"), Some(abort), window, cx);
        assert!(root.api().is_open());
        let second = confirm.ask(Some("Globex"), Some(signal), window, cx);
        let third = confirm.ask(Some("Initech"), None, window, cx);
        assert_eq!(root.api().get_payload(), Some("Acme"));
        (first, second, third)
    });
    quit.send(()).unwrap();
    cx.run_until_parked();
    assert!(!second.await);
    assert_eq!(root.api().get_payload(), Some("Acme"));
    cx.update(|window, cx| {
        root.api()
            .close(Default::default(), Some("confirm".into()), window, cx)
    });
    cx.run_until_parked();
    assert!(first.await);
    let _ = late.send(());
    cx.run_until_parked();
    assert!(root.api().is_open());
    assert_eq!(root.api().get_payload(), Some("Initech"));
    cx.update(|window, cx| {
        root.api()
            .close(Default::default(), Some("cancel".into()), window, cx)
    });
    cx.run_until_parked();
    assert!(!third.await);
}

#[gpui::test]
async fn host_confirmation_can_be_abandoned_withdrawn_or_opened_exactly_once(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let host = create_overlays();
    let confirm = create_confirm::<&str>(Some(host.clone()));
    let entry = || {
        host.entries()[0]
            .data
            .downcast_ref::<ConfirmEntry<&str>>()
            .unwrap()
            .clone()
    };
    for already in [true, false] {
        let (abort, signal) = oneshot::channel();
        let mut abort = Some(abort);
        if already {
            abort.take().unwrap().send(()).unwrap();
        }
        let answer = cx.update(|w, cx| confirm.ask(Some("A"), Some(signal), w, cx));
        assert_eq!(host.entries().is_empty(), already);
        if let Some(abort) = abort {
            abort.send(()).unwrap();
        }
        cx.run_until_parked();
        assert!(!answer.await);
        assert!(host.entries().is_empty());
    }
    let (abort, signal) = oneshot::channel();
    let abandoned = cx.update(|w, cx| confirm.ask(Some("B"), Some(signal), w, cx));
    let first = entry();
    first.done();
    first.done();
    cx.run_until_parked();
    assert!(!abandoned.await);
    let answer = cx.update(|w, cx| confirm.ask(Some("C"), None, w, cx));
    let _ = abort.send(());
    cx.run_until_parked();
    let current = entry();
    assert_eq!(current.payload, Some("C"));
    let root = cx.update(|w, cx| {
        let root = AlertDialog::new(
            AlertDialogOptions {
                controller: Some(current.controller.clone()),
                ..Default::default()
            },
            w,
            cx,
        );
        first.open(w, cx);
        assert!(!root.api().is_open());
        current.open(w, cx);
        assert_eq!(root.api().get_payload(), Some("C"));
        root.api()
            .close(Default::default(), Some("confirm".into()), w, cx);
        current.open(w, cx);
        assert!(!root.api().is_open());
        root
    });
    current.done();
    cx.run_until_parked();
    assert!(answer.await);
    assert!(host.entries().is_empty());
    drop(root);
}

#[gpui::test]
async fn abort_closes_the_current_owned_or_hosted_question(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    for hosted in [false, true] {
        let host = create_overlays();
        let confirm = create_confirm::<()>(Some(host.clone()));
        let make_root = |w: &mut Window, cx: &mut App| {
            AlertDialog::new(
                AlertDialogOptions {
                    controller: Some(confirm.controller.clone()),
                    ..Default::default()
                },
                w,
                cx,
            )
        };
        let mut root = (!hosted).then(|| cx.update(make_root));
        let (abort, signal) = oneshot::channel();
        let answer = cx.update(|w, cx| confirm.ask(None, Some(signal), w, cx));
        let entry = hosted.then(|| {
            host.entries()[0]
                .data
                .downcast_ref::<ConfirmEntry<()>>()
                .unwrap()
                .clone()
        });
        if let Some(entry) = &entry {
            root = Some(cx.update(make_root));
            cx.update(|w, cx| entry.open(w, cx));
        }
        let root = root.unwrap();
        assert!(root.api().is_open());
        abort.send(()).unwrap();
        cx.run_until_parked();
        assert!(!answer.await);
        assert!(!root.api().is_open());
        if let Some(entry) = entry {
            entry.done();
        }
        assert!(host.entries().is_empty());
    }
}

#[gpui::test]
async fn controller_reattachment_retains_the_new_owner_and_resolves_on_last_unmount(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller = create_dialog_controller::<(), u32>();
    let attach = |w: &mut Window, cx: &mut App| {
        Dialog::new(
            DialogOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            w,
            cx,
        )
    };
    let old = cx.update(attach);
    let new = cx.update(attach);
    drop(old);
    let result = cx.update(|w, cx| controller.open(Default::default(), w, cx));
    assert!(new.api().is_open());
    drop(new);
    assert_eq!(result.await.reason, PopupResultReason::Unmount);
}

#[gpui::test]
async fn controlled_dialog_proposals_preserve_return_values_and_restore_vetoed_payloads(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let log = Rc::new(RefCell::new(Vec::new()));
    let refuse = Rc::new(Cell::new(true));
    let options = |open| {
        let log = log.clone();
        let refuse = refuse.clone();
        DialogOptions::<&str, u8> {
            open: Some(open),
            on_open_change: Some(Rc::new(move |open, change| {
                log.borrow_mut()
                    .push((open, change.reason, change.return_value));
                if refuse.replace(false) {
                    change.cancel();
                }
            })),
            on_payload_change: Some(Rc::new(|payload, change| {
                if payload == Some(&"locked") {
                    change.cancel();
                }
            })),
            ..Default::default()
        }
    };
    #[cfg(debug_assertions)]
    crate::kernel::dev::events::take("dialog");
    let dialog = cx.update(|window, cx| Dialog::new(options(false), window, cx));
    let result = cx.update(|window, cx| {
        let api = dialog.api();
        let open = |payload| PopupOpenOptions {
            payload: Some(payload),
            ..Default::default()
        };
        drop(api.open(open("first"), window, cx));
        assert!(!api.is_open());
        assert_eq!(api.get_payload(), None);
        let result = api.open(open("second"), window, cx);
        assert!(!api.is_open());
        dialog.configure(options(true), window, cx);
        drop(api.open(open("locked"), window, cx));
        assert_eq!(api.get_payload(), Some("second"));
        let close = PopupChangeOptions {
            reason: Some(DialogOpenChangeReason::ClosePress),
            event: None,
        };
        refuse.set(true);
        assert!(!api.close(close.clone(), Some(2), window, cx));
        assert!(api.close(close, Some(7), window, cx));
        assert!(api.is_open());
        dialog.configure(options(false), window, cx);
        result
    });
    assert_eq!(result.await.return_value, Some(7));
    #[cfg(debug_assertions)]
    if crate::kernel::dev::enabled() {
        let events = crate::kernel::dev::events::take("dialog");
        let proposals: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == "change" && e["key"] == "open")
            .map(|e| {
                assert_eq!(e["controlled"], true);
                (
                    e["value"].as_bool().unwrap(),
                    e["canceled"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            proposals,
            [(true, true), (true, false), (false, true), (false, false)]
        );
    }
    assert_eq!(log.borrow().len(), 4);
    assert_eq!(
        log.borrow()[2],
        (false, DialogOpenChangeReason::ClosePress, Some(2))
    );
}

#[gpui::test]
fn placed_viewport_keeps_only_its_own_content_and_backdrop(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|window, cx| {
        for presentation in [Presentation::Auto, Presentation::Sheet] {
            let root = Dialog::<()>::new(
                DialogOptions {
                    presentation,
                    ..Default::default()
                },
                window,
                cx,
            );
            let other = Dialog::<()>::new(Default::default(), window, cx);
            let viewport = |placed, keep_mounted| DialogViewportProps {
                placed,
                keep_mounted,
            };
            let content = |root: &Dialog, window: &mut Window, cx: &mut App| {
                DialogContent::bind(
                    root,
                    cx.focus_handle(),
                    Default::default(),
                    window,
                    cx,
                    |_, _, _| div(),
                )
            };
            assert!(DialogViewport::bind(&root, viewport(true, false), |_| div()).is_none());
            assert!(
                DialogViewport::bind(&root, viewport(false, false), |_| div()).is_some()
                    == (presentation == Presentation::Sheet)
            );
            assert!(
                DialogViewport::bind(&root, viewport(true, true), |state| {
                    assert!(!state.open);
                    assert!(content(&other, window, cx).is_none());
                    div().child(div().child(content(&root, window, cx).unwrap()))
                })
                .is_some()
            );
            assert!(DialogBackdrop::bind(&root, |_| div()).is_some());
            root.api().set_open(true, Default::default(), window, cx);
            let resolved = if presentation == Presentation::Sheet {
                presentation
            } else {
                Presentation::Dialog
            };
            assert_eq!(root.api.state().presentation, resolved);
            assert!(
                DialogViewport::bind(&root, viewport(true, false), |state| {
                    assert!(state.open);
                    assert_eq!(state.presentation, resolved);
                    div()
                })
                .is_some()
            );
        }
    });
}

#[gpui::test]
fn refused_dismissals_and_nested_parent_close_follow_the_open_session(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|w, cx| {
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let log = attempts.clone();
        let root = Dialog::<()>::new(
            DialogOptions {
                default_open: true,
                dismissible: false,
                on_dismiss_attempt: Some(Rc::new(move |d| log.borrow_mut().push(d.reason))),
                ..Default::default()
            },
            w,
            cx,
        );
        for reason in [
            ChangeReason::Back,
            ChangeReason::Swipe,
            ChangeReason::OutsidePress,
            ChangeReason::EscapeKey,
            ChangeReason::FocusOut,
            ChangeReason::WindowBlur,
        ] {
            assert!(!root.api.close(
                PopupChangeOptions {
                    reason: Some(reason),
                    event: None
                },
                None,
                w,
                cx
            ));
        }
        assert_eq!(attempts.borrow().len(), 4);
        let log = attempts.clone();
        let child = AlertDialog::<()>::new(
            AlertDialogOptions {
                default_open: true,
                dismissible: false,
                on_dismiss_attempt: Some(Rc::new(move |d| log.borrow_mut().push(d.reason))),
                ..Default::default()
            },
            w,
            cx,
        );
        for reason in [ChangeReason::FocusOut, ChangeReason::WindowBlur] {
            assert!(!child.api.close(
                PopupChangeOptions {
                    reason: Some(reason),
                    event: None
                },
                None,
                w,
                cx,
            ));
        }
        assert!(root.api().is_open() && child.api().is_open());
        assert_eq!(attempts.borrow().len(), 4);
        let grandchild = Dialog::<()>::new(
            DialogOptions {
                default_open: true,
                ..Default::default()
            },
            w,
            cx,
        );
        child.set_parent(root.api());
        grandchild.set_parent(child.api());
        assert_eq!(root.nesting.stack(), 2);
        assert!(root.api().close(Default::default(), None, w, cx));
        assert!(!child.api().is_open() && !grandchild.api().is_open());
        assert_eq!(root.nesting.stack(), 0);
    });
}

#[gpui::test]
async fn close_action_locks_dismissal_announces_retries_and_preserves_source(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let log = Rc::new(RefCell::new(Vec::new()));
    let changes = log.clone();
    let root = cx.update(|w, cx| {
        AlertDialog::<()>::new(
            AlertDialogOptions {
                debug: true,
                default_open: true,
                on_open_change: Some(Rc::new(move |open, d| {
                    if !open {
                        changes
                            .borrow_mut()
                            .push((d.reason, d.source, d.return_value.clone()));
                    }
                })),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    let press = |cx: &mut gpui::VisualTestContext| {
        let (tx, rx) = oneshot::channel::<Result<(), &str>>();
        let rx = RefCell::new(Some(rx));
        let props = DialogCloseProps {
            value: Some("done".to_owned()),
            ..Default::default()
        }
        .action(move |_, d, w, cx| {
            assert_eq!(d.source, ChangeSource::Agent);
            let rx = rx.take().unwrap();
            w.spawn(cx, async move |_| rx.await.unwrap())
        });
        cx.update(|w, cx| {
            with_source(ChangeSource::Agent, || {
                AlertDialogClose::press(&root, &"save".into(), &props, w, cx)
            })
        });
        tx
    };
    let failed = press(cx);
    cx.update(|w, cx| {
        AlertDialogClose::press(&root, &"cancel".into(), &Default::default(), w, cx);
        for reason in [
            ChangeReason::EscapeKey,
            ChangeReason::TriggerPress,
            ChangeReason::OutsidePress,
            ChangeReason::ClosePress,
        ] {
            assert!(!root.api.close(
                PopupChangeOptions {
                    reason: Some(reason),
                    event: None
                },
                None,
                w,
                cx
            ));
        }
    });
    assert_eq!(root.local.pending.borrow().as_deref(), Some("save"));
    assert!(!root.local.announce.get());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(root.local.announce.get());
    failed.send(Err("retry")).unwrap();
    cx.run_until_parked();
    assert!(root.api().is_open() && !root.local.announce.get());
    assert_eq!(root.local.errors.borrow()["save"].as_ref(), "retry");
    let late = press(cx);
    assert!(root.local.errors.borrow().is_empty());
    let answer = cx.update(|w, cx| {
        assert!(root.api().close(Default::default(), None, w, cx));
        root.api().open(Default::default(), w, cx)
    });
    late.send(Ok(())).unwrap();
    cx.run_until_parked();
    assert!(root.api().is_open() && root.local.pending.borrow().is_none());
    press(cx).send(Ok(())).unwrap();
    cx.run_until_parked();
    assert!(!root.api().is_open());
    assert_eq!(answer.await.return_value.as_deref(), Some("done"));
    assert_eq!(
        log.borrow()[1],
        (
            AlertDialogOpenChangeReason::Action,
            ChangeSource::Agent,
            Some("done".into())
        )
    );
}

#[gpui::test]
async fn typed_open_aborts_only_its_own_session(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let root = cx.update(|w, cx| Dialog::<(), u32>::new(Default::default(), w, cx));
    for mode in 0..3 {
        let (tx, signal) = oneshot::channel();
        let mut tx = Some(tx);
        if mode == 0 {
            tx.take().unwrap().send(()).unwrap();
        }
        let response = cx.update(|w, cx| {
            root.api().open(
                PopupOpenOptions {
                    signal: Some(signal),
                    ..Default::default()
                },
                w,
                cx,
            )
        });
        assert_eq!(root.api().is_open(), mode != 0);
        if mode == 2 {
            cx.update(|w, cx| {
                root.api().close(Default::default(), Some(82), w, cx);
                root.api().set_open(true, Default::default(), w, cx)
            });
        }
        if let Some(tx) = tx {
            let _ = tx.send(());
        }
        cx.run_until_parked();
        let result = response.await;
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(DialogOpenChangeReason::Imperative)
        );
        assert_eq!(result.return_value, (mode == 2).then_some(82));
        assert_eq!(root.api().is_open(), mode == 2);
    }
}

struct Surface<const A: bool> {
    root: DialogRoot<&'static str, String, A>,
    trigger: FocusHandle,
    panel: FocusHandle,
    initial: DialogInitialFocus,
    close: FocusHandle,
    page: Rc<Cell<usize>>,
    payload: Cell<Option<&'static str>>,
}
impl<const A: bool> Render for Surface<A> {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page.clone();
        let root = &self.root;
        let trigger = DialogTrigger::bind(
            root,
            "open".into(),
            self.trigger.clone(),
            DialogTriggerProps {
                label: Some("Choose".into()),
                payload: Some("customer"),
                ..Default::default()
            },
            w,
            cx,
            |_| {
                div()
                    .occlude()
                    .debug_selector(|| "open".into())
                    .size(px(40.))
            },
        );
        let panel = DialogContent::bind(
            root,
            self.panel.clone(),
            DialogContentProps {
                initial_focus: self.initial.clone(),
                ..Default::default()
            },
            w,
            cx,
            |state, _, _| {
                self.payload.set(state.payload);
                div()
                    .debug_selector(|| "sheet-content".into())
                    .size(px(160.))
                    .child(DialogTitle::bind(root, "Question".into(), div()))
                    .child(DialogDescription::bind(root, "Details".into(), div()))
                    .child(DialogClose::bind(
                        root,
                        "ok".into(),
                        self.close.clone(),
                        DialogCloseProps {
                            value: Some("confirm".into()),
                            label: Some("OK".into()),
                            role: Some(Role::Link),
                            ..Default::default()
                        },
                        |_| div().debug_selector(|| "ok".into()).size(px(32.)),
                    ))
            },
        );
        div()
            .size_full()
            .child(
                div()
                    .id("page")
                    .absolute()
                    .inset_0()
                    .on_click(move |_, _, _| page.set(page.get() + 1)),
            )
            .child(trigger)
            .children(DialogBackdrop::bind(root, |_| {
                div().debug_selector(|| "veil".into())
            }))
            .children(panel)
    }
}
fn surface<const A: bool>(root: DialogRoot<&'static str, String, A>, cx: &App) -> Surface<A> {
    Surface {
        root,
        trigger: cx.focus_handle(),
        panel: cx.focus_handle(),
        initial: Default::default(),
        close: cx.focus_handle(),
        page: Default::default(),
        payload: Default::default(),
    }
}

#[gpui::test]
async fn alert_trigger_wakes_the_named_modal_with_payload_and_returns_its_close_value(
    cx: &mut TestAppContext,
) {
    let values = Rc::new(RefCell::new(Vec::new()));
    let log = values.clone();
    let mut view = mount(cx, |w, cx| {
        surface(
            AlertDialog::new(
                AlertDialogOptions {
                    on_payload_change: Some(Rc::new(move |p, _| log.borrow_mut().push(p.copied()))),
                    ..Default::default()
                },
                w,
                cx,
            ),
            cx,
        )
    });
    let api = view.read(|v, _, _| v.root.api().clone());
    let trigger = view.part("open").unwrap();
    view.hover(trigger);
    view.keys("tab");
    assert!(view.part("ok").is_none() && !api.is_open());
    view.click(trigger, Modifiers::default());
    view.settle();
    assert_eq!(view.read(|v, _, _| v.payload.get()), Some("customer"));
    assert_eq!(values.borrow().as_slice(), &[Some("customer")]);
    assert_eq!(api.link.current().unwrap().state().modal, Modal::Full);
    let tree = view.accessibility_tree().unwrap().to_string();
    for term in ["AlertDialog", "Question", "Details", "Link"] {
        assert!(tree.contains(term), "{tree}");
    }
    view.click(point(px(80.), px(90.)), Default::default());
    assert!(api.is_open());
    let response = view
        .context()
        .update(|w, cx| api.open(Default::default(), w, cx));
    let close = view.part("ok").unwrap();
    view.click(close, Default::default());
    view.settle();
    assert!(!api.is_open(), "open after press at {close:?}, tree {tree}");
    assert!(view.part("ok").is_none());
    let result = response.await;
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(DialogOpenChangeReason::ClosePress)
    );
    assert_eq!(result.return_value.as_deref(), Some("confirm"));
}

#[gpui::test]
fn modal_retained_exit_blocks_only_backdrop_repeats_after_outside_release(cx: &mut TestAppContext) {
    for escape in [false, true] {
        let mut view = mount(cx, |w, cx| {
            surface(
                Dialog::new(
                    DialogOptions {
                        exit_duration: Duration::from_secs(4),
                        presentation: Presentation::Auto,
                        ..Default::default()
                    },
                    w,
                    cx,
                ),
                cx,
            )
        });
        let api = view.read(|v, _, _| v.root.api().clone());
        view.context().simulate_accessibility_activation();
        let trigger = view.part("open").unwrap();
        view.hover(trigger);
        assert!(!api.is_open());
        view.click(trigger, Default::default());
        view.settle();
        assert_eq!(
            api.link.current().unwrap().state().presentation,
            Presentation::Dialog
        );
        assert_eq!(
            popups::hidden_surface_count(view.context()),
            1,
            "only the backdrop is hidden"
        );
        let inside = view.part("sheet-content").unwrap();
        assert_eq!(
            inside,
            view.context().update(|w, _| gpui::Bounds::new(
                gpui::Point::default(),
                w.viewport_size()
            )
            .center())
        );
        let outside = point(px(80.), px(80.));
        view.drag(inside, outside, Default::default());
        view.drag(outside, inside, Default::default());
        assert!(api.is_open());
        view.click(inside, Default::default());
        assert!(api.is_open());
        if escape {
            view.keys("escape");
        } else {
            view.click(outside, Default::default());
        }
        view.settle();
        assert!(!api.is_open() && api.link.current().unwrap().state().mounted);
        assert_eq!(
            popups::hidden_surface_count(view.context()),
            2,
            "panel and backdrop are hidden on exit"
        );
        assert_eq!(view.part("veil"), Some(inside));
        assert_eq!(view.part("sheet-content"), Some(inside));
        let clicks = view.read(|v, _, _| v.page.clone());
        assert_eq!(clicks.get(), 0);
        view.click(outside, Default::default());
        assert_eq!(clicks.get(), usize::from(escape));
        view.click(inside, Default::default());
        assert_eq!(clicks.get(), usize::from(escape) + 1);
        view.context()
            .executor()
            .advance_clock(Duration::from_secs(4));
        view.settle();
        assert!(view.part("veil").is_none() && view.part("sheet-content").is_none());
        assert_eq!(popups::hidden_surface_count(view.context()), 0);
    }
}

#[gpui::test]
#[cfg(debug_assertions)]
fn confirmation_warns_only_for_a_live_entry_without_a_host(cx: &mut TestAppContext) {
    if !crate::kernel::dev::enabled() {
        return;
    }
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    crate::kernel::dev::events::take("confirm");
    let mut expected = None;
    let mut releases = Vec::new();
    let mut entries = Vec::new();
    for (attach, remove) in [(true, false), (false, true), (false, false)] {
        let host = create_overlays();
        let confirm = create_confirm::<()>(Some(host.clone()));
        drop(cx.update(|w, cx| confirm.ask(None, None, w, cx)));
        let snapshot = host.entries();
        let entry = snapshot[0].data.downcast_ref::<ConfirmEntry<()>>().unwrap();
        if attach {
            releases.push(host.attach_host());
        }
        if remove {
            entry.done();
        } else if !attach {
            expected = Some(snapshot[0].id.clone());
        }
        entries.push(entry.clone());
    }
    cx.run_until_parked();
    assert!(crate::kernel::dev::events::take("confirm").is_empty());
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let warnings = crate::kernel::dev::events::take("confirm");
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["type"], "warn");
    assert_eq!(warnings[0]["id"].as_str(), expected.as_deref());
    for entry in entries {
        entry.done();
    }
    for release in releases {
        release();
    }
    cx.run_until_parked();
}

#[gpui::test]
async fn confirmation_host_can_retire_the_entry_during_registration(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let host = create_overlays();
    let confirm = create_confirm::<&str>(Some(host.clone()));
    let notifications = Rc::new(Cell::new(0));
    let stop = host.subscribe({
        let host = host.clone();
        let notifications = notifications.clone();
        move || {
            notifications.set(notifications.get() + 1);
            if let Some(entry) = host.entries().first() {
                entry
                    .data
                    .downcast_ref::<ConfirmEntry<&str>>()
                    .unwrap()
                    .done();
                assert!(host.entries().is_empty());
            }
        }
    });
    let answer = cx.update(|w, cx| confirm.ask(Some("abandoned"), None, w, cx));
    cx.run_until_parked();
    assert!(!answer.await);
    assert!(host.entries().is_empty());
    assert_eq!(notifications.get(), 2);
    stop();
}

#[gpui::test]
async fn hosted_questions_wait_until_the_host_retires_the_previous_entry(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let host = create_overlays();
    let confirm = create_confirm::<&str>(Some(host.clone()));
    let (first, second) = cx.update(|w, cx| {
        (
            confirm.ask(Some("one"), None, w, cx),
            confirm.ask(Some("two"), None, w, cx),
        )
    });
    for payload in ["one", "two"] {
        cx.run_until_parked();
        let entries = host.entries();
        assert_eq!(entries.len(), 1);
        let entry = entries[0]
            .data
            .downcast_ref::<ConfirmEntry<&str>>()
            .unwrap();
        assert_eq!(entry.payload, Some(payload));
        entry.done();
    }
    cx.run_until_parked();
    assert!(!first.await && !second.await && host.entries().is_empty());
}

#[gpui::test]
fn outside_attempts_follow_live_modality_and_escape_belongs_to_the_focused_panel(
    cx: &mut TestAppContext,
) {
    let attempts = Rc::new(Cell::new(0));
    for (modal, should_report) in [
        (Modal::None, false),
        (Modal::TrapFocus, false),
        (Modal::Full, true),
    ] {
        let mut view = mount(cx, |w, cx| {
            surface(
                Dialog::new(
                    DialogOptions {
                        default_open: true,
                        ..Default::default()
                    },
                    w,
                    cx,
                ),
                cx,
            )
        });
        let root = view.root().clone();
        let log = attempts.clone();
        attempts.set(0);
        view.context().update(|w, cx| {
            root.update(cx, |v, cx| {
                v.root.configure(
                    DialogOptions {
                        modal,
                        close_on_outside_press: Some(false),
                        on_dismiss_attempt: Some(Rc::new(move |d| {
                            assert_eq!(d.reason, DismissAttemptReason::OutsidePress);
                            log.set(log.get() + 1);
                        })),
                        ..Default::default()
                    },
                    w,
                    cx,
                );
                cx.notify();
            })
        });
        view.settle();
        let (api, page) = view.read(|v, _, _| (v.root.api().clone(), v.page.clone()));
        assert_eq!(api.link.current().unwrap().state().modal, modal);
        view.click(point(px(90.), px(90.)), Default::default());
        assert!(api.is_open());
        assert_eq!(attempts.get(), usize::from(should_report));
        assert_eq!(page.get(), usize::from(modal != Modal::Full));
        if modal == Modal::None {
            view.context()
                .update(|w, cx| root.read(cx).trigger.clone().focus(w, cx));
            view.keys("escape");
            assert!(api.is_open());
        }
        view.context()
            .update(|w, cx| root.read(cx).close.clone().focus(w, cx));
        view.keys("escape");
        assert!(!api.is_open());
    }
}

#[gpui::test]
fn only_explicit_close_can_leave_a_locked_dialog_and_the_owner_can_veto_it(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|w, cx| {
        let veto = Rc::new(Cell::new(true));
        let cancel = veto.clone();
        let root = Dialog::<()>::new(
            DialogOptions {
                default_open: true,
                dismissible: false,
                on_open_change: Some(Rc::new(move |open, d| {
                    if !open && d.reason == DialogOpenChangeReason::ClosePress {
                        assert_eq!(d.return_value.as_deref(), Some("save"));
                        if cancel.get() {
                            d.cancel();
                        }
                    }
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        let props = DialogCloseProps {
            value: Some("save".into()),
            ..Default::default()
        };
        DialogClose::press(&root, &"save".into(), &props, w, cx);
        assert!(root.api().is_open());
        veto.set(false);
        DialogClose::press(&root, &"save".into(), &props, w, cx);
        assert!(!root.api().is_open());
        root.api().set_open(true, Default::default(), w, cx);
        assert!(root.api().close(
            PopupChangeOptions {
                reason: Some(DialogOpenChangeReason::TriggerPress),
                event: None
            },
            None,
            w,
            cx
        ));
        let nonmodal = Dialog::<()>::new(
            DialogOptions {
                default_open: true,
                modal: Modal::None,
                ..Default::default()
            },
            w,
            cx,
        );
        assert!(!nonmodal.api().close(
            PopupChangeOptions {
                reason: Some(DialogOpenChangeReason::OutsidePress),
                event: None
            },
            None,
            w,
            cx
        ));
    });
}

#[gpui::test]
fn alert_preset_leaves_modality_to_the_root_and_rejects_sheet_presentation(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    cx.update(|w, cx| {
        let api = create_alert_dialog_controller::<(), String>();
        let preset = popups::create_popup::<(), String>(ALERT_DIALOG_PRESET, None, None);
        preset.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                ..Default::default()
            },
            w,
            cx,
        );
        assert_eq!(preset.state().modal, Modal::None);
        assert_eq!(preset.state().presentation, Presentation::Popover);
        let root = AlertDialog::new(
            AlertDialogOptions {
                controller: Some(api),
                default_open: true,
                ..Default::default()
            },
            w,
            cx,
        );
        assert_eq!(root.api.state().modal, Modal::Full);
        assert_eq!(root.api.state().presentation, Presentation::Dialog);
    });
}

#[gpui::test]
fn only_the_owning_placed_viewport_lifts_the_content(cx: &mut TestAppContext) {
    struct Placed {
        root: Dialog,
        panel: FocusHandle,
        placed: bool,
    }
    impl Render for Placed {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut content = || {
                DialogContent::bind(
                    &self.root,
                    self.panel.clone(),
                    Default::default(),
                    w,
                    cx,
                    |state, _, _| {
                        assert_eq!(state.viewport, self.placed);
                        div().debug_selector(|| "placed-panel".into()).size(px(80.))
                    },
                )
            };
            let element = if self.placed {
                DialogViewport::bind(
                    &self.root,
                    DialogViewportProps {
                        placed: true,
                        keep_mounted: false,
                    },
                    |_| {
                        div()
                            .debug_selector(|| "placed-viewport".into())
                            .child(div().pt(px(60.)).children(content()))
                    },
                )
            } else {
                content()
            };
            div().size(px(20.)).children(element)
        }
    }
    let mut view = mount(cx, |w, cx| Placed {
        root: Dialog::new(
            DialogOptions {
                default_open: true,
                ..Default::default()
            },
            w,
            cx,
        ),
        panel: cx.focus_handle(),
        placed: true,
    });
    assert_eq!(view.part("placed-panel").unwrap().y, px(100.));
    let center = view.part("placed-viewport").unwrap();
    let root = view.root().clone();
    root.update(view.context(), |v, cx| {
        v.placed = false;
        cx.notify();
    });
    view.settle();
    assert!(view.part("placed-viewport").is_none());
    assert_eq!(view.part("placed-panel"), Some(center));
    view.keys("escape");
    assert!(view.part("placed-panel").is_none());
}

#[gpui::test]
fn a_late_action_cannot_close_a_replacement_using_the_same_controller(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let api = create_dialog_controller::<(), String>();
    let options = || DialogOptions {
        controller: Some(api.clone()),
        default_open: true,
        ..Default::default()
    };
    let (send, receive) = oneshot::channel();
    let receive = RefCell::new(Some(receive));
    let close = DialogCloseProps::default().action(move |_, _, w, cx| {
        let receive = receive.take().unwrap();
        w.spawn(cx, async move |_| receive.await)
    });
    let replacement = cx.update(|w, cx| {
        let first = Dialog::new(options(), w, cx);
        DialogClose::press(&first, &"save".into(), &close, w, cx);
        let next = Dialog::new(options(), w, cx);
        drop(first);
        next
    });
    send.send(()).unwrap();
    cx.run_until_parked();
    assert!(replacement.api().is_open());
}

#[gpui::test]
fn touch_opening_an_alert_focuses_the_surface_instead_of_a_close_action(cx: &mut TestAppContext) {
    let mut view = mount(cx, |w, cx| {
        surface(AlertDialog::new(Default::default(), w, cx), cx)
    });
    let position = view.part("open").unwrap();
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        view.context().simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(7),
            phase,
            position,
            ..Default::default()
        });
    }
    view.settle();
    let state = view.read(|v, w, _| {
        (
            v.root.api().is_open(),
            v.panel.is_focused(w),
            v.close.is_focused(w),
        )
    });
    assert_eq!(state, (true, true, false));
    let position = view.part("ok").unwrap();
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        view.context().simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(8),
            phase,
            position,
            ..Default::default()
        });
    }
    view.settle();
    assert!(!view.read(|v, _, _| v.root.api().is_open()));
}

#[gpui::test]
async fn aborted_confirmation_waits_for_actual_close_before_replacing_the_question(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let confirm = create_confirm::<&str>(None);
    let refuse = Cell::new(true);
    let root = cx.update(|window, cx| {
        AlertDialog::new(
            AlertDialogOptions {
                controller: Some(confirm.controller.clone()),
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open && refuse.replace(false) {
                        details.cancel();
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    let (abort, signal) = oneshot::channel();
    let (first, next) = cx.update(|w, cx| {
        (
            confirm.ask(Some("First"), Some(signal), w, cx),
            confirm.ask(Some("Next"), None, w, cx),
        )
    });
    abort.send(()).unwrap();
    cx.run_until_parked();
    assert!(!first.await);
    assert!(root.api().is_open());
    assert_eq!(root.api().get_payload(), Some("First"));
    cx.update(|w, cx| root.api().close(Default::default(), None, w, cx));
    cx.run_until_parked();
    assert_eq!(root.api().get_payload(), Some("Next"));
    cx.update(|w, cx| {
        root.api()
            .close(Default::default(), Some("confirm".into()), w, cx)
    });
    cx.run_until_parked();
    assert!(next.await);
}

#[gpui::test]
fn entrance_completes_with_the_latest_callback_only_while_attached(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    for unmount in [true, false] {
        let api = create_dialog_controller::<(), String>();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let options = |generation| {
            let seen = seen.clone();
            DialogOptions {
                controller: Some(api.clone()),
                enter_duration: Duration::from_millis(50),
                on_open_change_complete: Some(Rc::new(move |open| {
                    seen.borrow_mut().push((generation, open))
                })),
                ..Default::default()
            }
        };
        let root = cx.update(|w, cx| Dialog::new(options(1), w, cx));
        cx.update(|w, cx| {
            api.set_open(true, Default::default(), w, cx);
            root.configure(options(2), w, cx);
        });
        cx.run_until_parked();
        let retained = (!unmount).then_some(root);
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(
            api.link
                .current()
                .is_some_and(|popup| popup.state().mounted),
            retained.is_some()
        );
        if unmount {
            assert!(seen.borrow().is_empty());
        } else {
            assert_eq!(&*seen.borrow(), &[(2, true)]);
        }
    }
}

#[gpui::test]
fn unavailable_initial_focus_moves_to_the_dialog_panel(cx: &mut TestAppContext) {
    let mut view = mount(cx, |w, cx| {
        let mut page = surface(Dialog::new(Default::default(), w, cx), cx);
        page.initial = DialogInitialFocus::Handle(cx.focus_handle());
        page
    });
    let open = view.part("open").unwrap();
    view.click(open, Default::default());
    view.settle();
    assert!(view.read(|page, w, _| page.panel.is_focused(w)));
}

#[gpui::test]
async fn committed_native_back_requests_dismissal_and_cancelled_back_does_not(
    cx: &mut TestAppContext,
) {
    use gpui::{BackGestureEvent, BackGesturePhase::*};
    let mut view = mount(cx, |w, cx| {
        surface(Dialog::new(Default::default(), w, cx), cx)
    });
    let api = view.read(|v, _, _| v.root.api().clone());
    let result = view
        .context()
        .update(|w, cx| api.open(Default::default(), w, cx));
    view.settle();
    for phase in [Started, Progressed, Cancelled, Started, Committed] {
        assert!(api.is_open());
        view.context().simulate_event(BackGestureEvent {
            phase,
            ..Default::default()
        });
        view.settle();
    }
    assert!(!api.is_open());
    assert_eq!(
        result.await.reason,
        PopupResultReason::Closed(DialogOpenChangeReason::Back)
    );
}

#[gpui::test]
fn dialog_content_and_backdrop_finish_together_and_reopening_cancels_the_exit(
    cx: &mut TestAppContext,
) {
    for content_exit in [Duration::ZERO, Duration::from_millis(30)] {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let events = seen.clone();
        let mut view = mount(cx, move |window, cx| {
            surface(
                Dialog::new(
                    DialogOptions {
                        enter_duration: Duration::from_millis(20),
                        backdrop_enter_duration: Duration::from_millis(300),
                        exit_duration: content_exit,
                        backdrop_exit_duration: Duration::from_millis(300),
                        on_open_change_complete: Some(Rc::new(move |open| {
                            events.borrow_mut().push(open)
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
                cx,
            )
        });
        let api = view.read(|v, _, _| v.root.api().clone());
        let advance = |view: &mut crate::testing::Mounted<Surface<false>>, millis| {
            view.context()
                .executor()
                .advance_clock(Duration::from_millis(millis));
            view.settle();
        };
        let trigger = view.part("open").unwrap();
        view.click(trigger, Default::default());
        view.settle();
        advance(&mut view, 20);
        assert!(seen.borrow().is_empty());
        advance(&mut view, 300);
        assert_eq!(*seen.borrow(), [true]);

        view.keys("escape");
        view.settle();
        advance(&mut view, 40);
        assert!(!api.is_open() && api.link.current().unwrap().state().mounted);
        assert!(view.part("veil").is_some() && view.part("sheet-content").is_some());
        assert_eq!(*seen.borrow(), [true]);
        let trigger = view.part("open").unwrap();
        view.click(trigger, Default::default());
        view.settle();
        advance(&mut view, 300);
        assert!(api.is_open() && api.link.current().unwrap().state().mounted);
        assert_eq!(*seen.borrow(), [true, true]);

        view.keys("escape");
        view.settle();
        advance(&mut view, 100);
        assert!(view.part("veil").is_some() && view.part("sheet-content").is_some());
        assert_eq!(*seen.borrow(), [true, true]);
        advance(&mut view, 250);
        assert!(view.part("veil").is_none() && view.part("sheet-content").is_none());
        assert_eq!(*seen.borrow(), [true, true, false]);
    }
}

#[gpui::test]
async fn a_withdrawal_from_the_queue_cannot_close_a_replacement_alert_dialog_owner(
    cx: &mut TestAppContext,
) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    for replace_owner in [false, true] {
        let confirm = create_confirm::<&str>(Some(create_overlays()));
        let root = |window: &mut Window, cx: &mut App| {
            AlertDialog::new(
                AlertDialogOptions {
                    controller: Some(confirm.controller.clone()),
                    ..Default::default()
                },
                window,
                cx,
            )
        };
        let first_owner = cx.update(root);
        let (abort_first, first_signal) = oneshot::channel();
        let (abort_queued, queued_signal) = oneshot::channel();
        let (first, queued) = cx.update(|window, cx| {
            (
                confirm.ask(Some("first"), Some(first_signal), window, cx),
                confirm.ask(Some("never shown"), Some(queued_signal), window, cx),
            )
        });
        abort_queued.send(()).unwrap();
        cx.run_until_parked();
        assert!(!queued.await);
        assert_eq!(first_owner.api().get_payload(), Some("first"));

        let (replacement, answer) = cx.update(|window, cx| {
            // Ready the old abort, then settle and replace the popup before it dispatches.
            abort_first.send(()).unwrap();
            assert!(first_owner.api().close(
                Default::default(),
                Some("confirm".into()),
                window,
                cx
            ));
            let replacement = replace_owner.then(|| root(window, cx));
            let owner = replacement.as_ref().unwrap_or(&first_owner);
            let answer = owner.api().open(
                PopupOpenOptions {
                    payload: Some("replacement"),
                    ..Default::default()
                },
                window,
                cx,
            );
            (replacement, answer)
        });
        let replacement = replacement.unwrap_or(first_owner);
        cx.run_until_parked();
        assert!(first.await);
        assert!(replacement.api().is_open());
        assert_eq!(replacement.api().get_payload(), Some("replacement"));
        cx.update(|window, cx| {
            assert!(
                replacement
                    .api()
                    .close(Default::default(), Some("cancel".into()), window, cx)
            );
        });
        assert_eq!(answer.await.return_value.as_deref(), Some("cancel"));
    }
}

#[gpui::test]
async fn dialog_uses_the_live_icon_trigger_name_and_submits_a_native_form(cx: &mut TestAppContext) {
    use crate::{
        button::{Button, ButtonType},
        form::Form,
        input::{Input, InputController},
    };

    struct IconDialog {
        dialog: DialogRoot<&'static str, String, false>,
        triggers: [FocusHandle; 2],
        content: FocusHandle,
        input: InputController,
    }

    impl Render for IconDialog {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let dialog = &self.dialog;
            let trigger = |id: &'static str, label, focus, window: &mut Window, cx: &mut App| {
                DialogTrigger::bind(
                    dialog,
                    id.into(),
                    focus,
                    DialogTriggerProps {
                        label: Some(label),
                        payload: Some(id),
                        ..Default::default()
                    },
                    window,
                    cx,
                    |_| div().size(px(30.)).debug_selector(move || id.into()),
                )
            };
            let first = trigger(
                "edit",
                "Edit record".into(),
                self.triggers[0].clone(),
                window,
                cx,
            );
            let second = trigger(
                "copy",
                "Copy record".into(),
                self.triggers[1].clone(),
                window,
                cx,
            );
            let input = self.input.clone();
            let panel = DialogContent::bind(
                dialog,
                self.content.clone(),
                DialogContentProps::default(),
                window,
                cx,
                move |state, _, _| {
                    let api = dialog.api().clone();
                    let payload = state.payload;
                    div().w(px(240.)).child(
                        Form::new()
                            .on_submit(move |data, window, cx| {
                                let text = data
                                    .get("record")
                                    .and_then(|value| value.as_text())
                                    .unwrap();
                                api.close(
                                    PopupChangeOptions {
                                        reason: Some(DialogOpenChangeReason::ClosePress),
                                        event: None,
                                    },
                                    Some(format!("{}:{text}", payload.unwrap())),
                                    window,
                                    cx,
                                );
                            })
                            .child(
                                Input::new()
                                    .controller(&input)
                                    .name("record")
                                    .required(true),
                            )
                            .child(
                                div().w(px(100.)).debug_selector(|| "submit".into()).child(
                                    Button::new()
                                        .r#type(ButtonType::Submit)
                                        .w(px(100.))
                                        .h(px(28.))
                                        .child("Save"),
                                ),
                            ),
                    )
                },
            );
            div().size_full().child(first).child(second).children(panel)
        }
    }

    let mut view = mount(cx, |window, cx| IconDialog {
        dialog: Dialog::new(DialogOptions::default(), window, cx),
        triggers: [cx.focus_handle(), cx.focus_handle()],
        content: cx.focus_handle(),
        input: InputController::default(),
    });
    let api = view.read(|view, _, _| view.dialog.api().clone());
    let assert_dialog_name = |view: &mut crate::testing::Mounted<IconDialog>, expected: &str| {
        let tree = view.accessibility_tree().unwrap();
        assert!(
            tree["nodes"].as_object().unwrap().values().any(|node| {
                node["aria"]["role"] == "Dialog" && node["aria"]["label"] == expected
            }),
            "{tree}"
        );
    };
    let edit = view.part("edit").unwrap();
    view.click(edit, Default::default());
    assert_dialog_name(&mut view, "Edit record");
    view.keys("escape");
    assert!(!api.is_open());

    let copy = view.part("copy").unwrap();
    view.click(copy, Default::default());
    assert_dialog_name(&mut view, "Copy record");
    let response = view
        .context()
        .update(|w, cx| api.open(Default::default(), w, cx));
    let submit = view.part("submit").unwrap();
    view.click(submit, Default::default());
    assert!(api.is_open());
    view.context().simulate_input("Ada");
    view.click(submit, Default::default());
    assert!(!api.is_open());
    let result = response.await;
    assert_eq!(
        result.reason,
        PopupResultReason::Closed(DialogOpenChangeReason::ClosePress)
    );
    assert_eq!(result.return_value.as_deref(), Some("copy:Ada"));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn dialog_keeps_a_select_panel_in_its_focus_tree_after_scrolling(cx: &mut TestAppContext) {
    use crate::select::{Select, SelectContent, SelectItem, SelectTrigger, SelectValue};

    struct ScrollDialog {
        root: DialogRoot<(), String, false>,
        focus: FocusHandle,
        scroll: gpui::ScrollHandle,
        picked: Rc<RefCell<Option<String>>>,
    }

    impl Render for ScrollDialog {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let picked = self.picked.clone();
            let scroll = self.scroll.clone();
            DialogContent::bind(
                &self.root,
                self.focus.clone(),
                DialogContentProps {
                    label: Some("Edit fruit".into()),
                    initial_focus: DialogInitialFocus::Content,
                    ..Default::default()
                },
                window,
                cx,
                move |_, _, _| {
                    div().child(
                        div()
                            .id("fruit-scroll")
                            .w(px(200.))
                            .h(px(88.))
                            .track_scroll(&scroll)
                            .overflow_y_scroll()
                            .child(div().h(px(110.)))
                            .child(
                                Select::new()
                                    .on_value_change(move |value, _, _, _| {
                                        picked.replace(value.as_deref().map(str::to_owned));
                                    })
                                    .child(
                                        SelectTrigger::new()
                                            .aria_label("Fruit")
                                            .w(px(120.))
                                            .h(px(24.))
                                            .child(SelectValue::new()),
                                    )
                                    .child(
                                        SelectContent::new().child(
                                            SelectItem::new("pear").h(px(24.)).child("Pear"),
                                        ),
                                    ),
                            ),
                    )
                },
            )
            .unwrap()
        }
    }

    let mut view = mount(cx, |window, cx| ScrollDialog {
        root: Dialog::new(
            DialogOptions {
                default_open: true,
                ..Default::default()
            },
            window,
            cx,
        ),
        focus: cx.focus_handle(),
        scroll: gpui::ScrollHandle::new(),
        picked: Rc::default(),
    });
    let (scroll, picked) = view.read(|view, _, _| (view.scroll.clone(), view.picked.clone()));
    let before = view.part("select-trigger").unwrap();
    view.context().update(|window, _| {
        scroll.set_offset(point(px(0.), px(-46.)));
        window.refresh();
    });
    view.settle();
    let trigger = view.part("select-trigger").unwrap();
    assert!(trigger.y < before.y);
    view.click(trigger, Modifiers::default());

    let tree = view.accessibility_tree().unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    let dialog = nodes
        .values()
        .find(|node| node["aria"]["role"] == "Dialog" && node["aria"]["label"] == "Edit fruit")
        .unwrap();
    let mut descendants = vec![dialog];
    let mut found = false;
    while let Some(node) = descendants.pop() {
        found |= node["aria"]["role"] == "ListBoxOption" && node["aria"]["label"] == "Pear";
        descendants.extend(
            node["children"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|child| child.as_str().and_then(|id| nodes.get(id))),
        );
    }
    assert!(found, "{tree}");
    let pear = view.part("select-item-pear").unwrap();
    view.click(pear, Modifiers::default());
    assert_eq!(picked.borrow().as_deref(), Some("pear"));
    assert!(view.read(|view, _, _| view.root.api().is_open()));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn modal_dialog_tabs_through_its_radio_groups_without_visiting_the_checked_page_radio(
    cx: &mut TestAppContext,
) {
    use crate::{
        button::Button,
        radio::{Radio, RadioGroup},
    };

    struct RadioDialog {
        dialog: DialogRoot<(), String, false>,
        panel: FocusHandle,
        close: FocusHandle,
    }

    impl Render for RadioDialog {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let radio = |label| Radio::new(label).aria_label(label).child(label);
            let panel = DialogContent::bind(
                &self.dialog,
                self.panel.clone(),
                DialogContentProps {
                    label: Some("Rename".into()),
                    initial_focus: DialogInitialFocus::Content,
                    ..Default::default()
                },
                window,
                cx,
                |_, _, _| {
                    div()
                        .child(DialogClose::bind(
                            &self.dialog,
                            "close".into(),
                            self.close.clone(),
                            DialogCloseProps {
                                label: Some("Close".into()),
                                ..Default::default()
                            },
                            |_| div().child("Close"),
                        ))
                        .child(
                            RadioGroup::new()
                                .child(radio("Standard"))
                                .child(radio("Express")),
                        )
                        .child(
                            RadioGroup::new()
                                .child(radio("Small"))
                                .child(radio("Large")),
                        )
                        .child(Button::new().aria_label("Save").child("Save"))
                },
            );
            div()
                .child(
                    RadioGroup::new()
                        .default_value("Page speed")
                        .child(radio("Page speed")),
                )
                .children(panel)
        }
    }

    let mut view = mount(cx, |window, cx| RadioDialog {
        dialog: Dialog::new(
            DialogOptions {
                default_open: true,
                ..Default::default()
            },
            window,
            cx,
        ),
        panel: cx.focus_handle(),
        close: cx.focus_handle(),
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let close = view.read(|view, _, _| view.close.clone());
    view.context().update(|window, cx| close.focus(window, cx));
    for label in ["Standard", "Small", "Save", "Close"] {
        view.keys("tab");
        let tree = view.accessibility_tree().unwrap();
        let focus = tree["gpui_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focus]["aria"]["label"], label, "{tree}");
    }
}

#[gpui::test]
async fn changing_the_external_controller_keeps_the_dialog_and_waiter(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let first = create_dialog_controller::<u8, u16>();
    let second = create_dialog_controller();
    let options = |controller| DialogOptions {
        controller,
        ..Default::default()
    };
    let root = cx.update(|w, cx| Dialog::new(options(Some(first.clone())), w, cx));
    let result = cx.update(|w, cx| {
        first.open(
            PopupOpenOptions {
                payload: Some(8),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    cx.update(|w, cx| root.configure(options(Some(second.clone())), w, cx));
    assert!(!first.is_open());
    assert_eq!(second.get_payload(), Some(8));
    assert!(second.is_open());
    let replacement = cx.update(|w, cx| Dialog::new(options(Some(second.clone())), w, cx));
    cx.update(|w, cx| root.configure(options(Some(second.clone())), w, cx));
    assert!(!second.is_open());
    assert!(root.api().is_open());
    cx.update(|w, cx| root.configure(options(None), w, cx));
    assert!(cx.update(|w, cx| second.toggle(Default::default(), w, cx)));
    assert!(replacement.api().is_open());
    assert!(cx.update(|w, cx| root.api().close(Default::default(), Some(18), w, cx)));
    assert_eq!(result.await.return_value, Some(18));
    assert!(second.is_open());
    drop(replacement);
    assert!(!cx.update(|w, cx| second.toggle(Default::default(), w, cx)));
}
