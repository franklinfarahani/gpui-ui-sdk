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
    cx.simulate_keystrokes("ctrl-i");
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
fn shortcut_slot_uses_explicit_keys_before_trigger_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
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
    struct Example(Rc<Popover>, FocusHandle, Rc<RefCell<Option<PopupGeometry>>>);
    impl Render for Example {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let card = self.0.clone();
            let seen = self.2.clone();
            let content = PopoverContent::bind(
                &self.0,
                self.1.clone(),
                PopoverContentProps {
                    side: Some(Side::Top),
                    anchor: Some(gpui::point(px(120.), px(2.)).into()),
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
    let geometry = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view(|w, cx| {
        Example(
            Rc::new(Popover::new(
                PopoverOptions {
                    default_open: true,
                    ..Default::default()
                },
                w,
                cx,
            )),
            cx.focus_handle(),
            geometry.clone(),
        )
    });
    crate::testing::settle(cx);
    let geometry = geometry.borrow().expect("positioned arrow");
    assert_eq!(geometry.side, PhysicalSide::Bottom);
    assert_eq!(geometry.arrow_offset, px(50.));
}
