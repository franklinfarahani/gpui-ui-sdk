use super::*;
use crate::shortcuts::{SHORTCUTS, Shortcuts, bind_shortcuts};
use gpui::{Context, Entity, IntoElement, Render, TestAppContext, div, px};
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
            |_| div().w(px(100.)).h(px(100.)).child("Copy link"),
        );
        bind_shortcuts(
            div().children(trigger).children(content),
            self.shortcuts.clone(),
            |_, _| Default::default(),
        )
    }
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
    assert!(!view.read_with(cx, |view, _| view.root.api().state().mounted));
    veto.set(false);
    cx.simulate_keystrokes("ctrl-i");
    crate::testing::settle(cx);
    assert_eq!(*changes.borrow(), [true]);
    cx.simulate_keystrokes("escape");
    view.read_with(cx, |view, _| {
        assert!(!view.root.api().is_open());
        assert!(view.root.api().state().mounted);
    });
    assert_eq!(*changes.borrow(), [true]);
    cx.executor().advance_clock(Duration::from_millis(160));
    crate::testing::settle(cx);
    assert!(!view.read_with(cx, |view, _| view.root.api().state().mounted));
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
                Default::default(),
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
            div().child(first).child(trigger).children(content)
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
    assert_eq!(controller.geometry().unwrap().anchor.width, px(0.));
    assert_eq!(controller.state().trigger.as_deref(), Some("view"));
    let focus = example.read_with(cx, |example, _| example.trigger.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    crate::testing::settle(cx);
    assert_eq!(controller.get_payload(), Some(2));
    assert_eq!(controller.state().trigger, Some("edit".into()));
    assert_eq!(controller.geometry().unwrap().anchor.width, px(80.));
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
        side: Side,
        anchor: gpui::Point<gpui::Pixels>,
    }
    impl Render for Example {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let card = self.card.clone();
            let seen = self.seen.clone();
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
                        .w(px(100.))
                        .h(px(60.))
                        .child(PopoverArrow::bind(&card, |arrow| {
                            seen.replace(arrow.geometry);
                            div().into_any_element()
                        }))
                },
            );
            div().children(content)
        }
    }
    for (side, x, y, placed, arrow_offset) in [
        (Side::Top, 120., 2., PhysicalSide::Bottom, 50.),
        (Side::Bottom, 2., 90., PhysicalSide::Bottom, 12.),
        (Side::Right, 120., 90., PhysicalSide::Right, 30.),
    ] {
        let seen = Rc::new(RefCell::new(None));
        let (_, cx) = cx.add_window_view(|w, cx| Example {
            card: Rc::new(Popover::new(
                PopoverOptions {
                    default_open: true,
                    ..Default::default()
                },
                w,
                cx,
            )),
            focus: cx.focus_handle(),
            seen: seen.clone(),
            side,
            anchor: gpui::point(px(x), px(y)),
        });
        crate::testing::settle(cx);
        let geometry = seen.borrow().expect("positioned arrow");
        assert_eq!(geometry.side, placed);
        assert_eq!(geometry.arrow_offset, px(arrow_offset));
    }
}
