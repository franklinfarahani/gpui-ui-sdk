use super::*;
use crate::platform::{BindLayerOptions, bind_layer};
use gpui::{Bounds, FocusHandle, MouseButton, Pixels, Role, canvas, point, prelude::*, px};
use std::cell::Cell;

struct Page {
    popup: PopupController,
    authored_role: Option<Role>,
    trigger_disabled: bool,
    nested_field: Option<FocusHandle>,
    props: PopupContentProps,
    close_value: Option<String>,
    before: FocusHandle,
    trigger: FocusHandle,
    content: FocusHandle,
    inside: FocusHandle,
    after: FocusHandle,
    panel: Rc<Cell<Bounds<Pixels>>>,
    beneath: Rc<Cell<usize>>,
    page_scrolls: usize,
}

impl Page {
    fn new(popup: PopupController, cx: &mut Context<Self>) -> Self {
        let authored_role = (!popup.0.borrow().preset.press).then_some(Role::Link);
        Self {
            popup,
            authored_role,
            trigger_disabled: false,
            nested_field: None,
            props: Default::default(),
            close_value: None,
            before: cx.focus_handle().tab_index(0).tab_stop(true),
            trigger: cx.focus_handle().tab_index(1).tab_stop(true),
            content: cx.focus_handle(),
            inside: cx.focus_handle().tab_stop(true),
            after: cx.focus_handle().tab_index(2).tab_stop(true),
            panel: Rc::default(),
            beneath: Rc::default(),
            page_scrolls: 0,
        }
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let beneath = self.beneath.clone();
        let page_target = self.after.clone();
        let trigger = popup_trigger(
            &self.popup,
            "trigger".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Projects".into()),
                disabled: self.trigger_disabled,
                ..Default::default()
            },
            window,
            cx,
            |_| {
                let trigger =
                    div()
                        .id("project-trigger")
                        .debug_selector(|| "preview-project-trigger".into())
                        .w(px(80.))
                        .h(px(32.))
                        .child("Projects")
                        .children(self.nested_field.as_ref().map(|child| {
                            div().id("field").role(Role::TextInput).track_focus(child)
                        }));
                if let Some(role) = self.authored_role {
                    trigger.role(role)
                } else {
                    trigger
                }
            },
        );
        let panel = self.panel.clone();
        let inside = self.inside.clone();
        let close = self
            .close_value
            .clone()
            .map(|value| (self.popup.clone(), value));
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            self.props.clone(),
            window,
            cx,
            move |_| {
                let panel = panel.clone();
                div()
                    .relative()
                    .size(px(100.))
                    .child(div().id("inside").track_focus(&inside).child("Inside"))
                    .children(close.as_ref().map(|(controller, value)| {
                        popup_close(
                            controller,
                            "close",
                            Some(value.clone()),
                            div()
                                .debug_selector(|| "popup-close".into())
                                .h(px(32.))
                                .child("Close"),
                        )
                    }))
                    .child(
                        canvas(move |bounds, _, _| panel.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .inset_0(),
                    )
            },
        );
        div()
            .size_full()
            .child(bind_layer(
                div().size(px(1.)),
                BindLayerOptions::new(move |_, _, _, _| {
                    beneath.set(beneath.get() + 1);
                }),
            ))
            .child(
                div()
                    .id("before")
                    .track_focus(&self.before)
                    .on_key_down(|event, w, cx| {
                        if event.keystroke.key == "tab" {
                            w.focus_next(cx);
                            cx.stop_propagation();
                        }
                    }),
            )
            .child(trigger)
            .children(self.props.anchor.as_ref().and_then(|anchor| {
                let Anchor::Element(part) = anchor else {
                    return None;
                };
                Some(crate::parts::wrap(
                    crate::kernel::Scope::default(),
                    div().w(px(125.)).h(px(36.)),
                    Some("alternate".into()),
                    vec![part.clone()],
                ))
            }))
            .child(
                div()
                    .id("after")
                    .absolute()
                    .left(px(300.))
                    .top(px(200.))
                    .size(px(40.))
                    .track_focus(&self.after)
                    .on_scroll(cx.listener(|page, _, _, _| page.page_scrolls += 1))
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| page_target.focus(w, cx)),
            )
            .children(content)
    }
}

fn redraw(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn popup_trigger_controls_only_mounted_content(cx: &mut TestAppContext) {
    use crate::platform::assert_link;
    let controller = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(controller.clone(), cx));
    cx.simulate_accessibility_activation();
    assert_link(cx, None);
    let exit = std::time::Duration::from_millis(200);
    cx.update(|window, cx| {
        controller.configure(
            PopupOptions {
                exit_duration: exit,
                ..Default::default()
            },
            window,
            cx,
        );
        drop(controller.open(PopupOpenOptions::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert_link(cx, Some("Dialog"));
    cx.simulate_keystrokes("escape");
    crate::testing::settle(cx);
    assert!(!controller.is_open());
    assert_link(cx, Some("Group"));
    cx.executor().advance_clock(exit);
    crate::testing::settle(cx);
    assert_link(cx, None);
    for keep in [true, false] {
        view.update(cx, |page, cx| {
            page.props.keep_mounted = keep;
            cx.notify();
        });
        assert_link(cx, keep.then_some("Group"));
    }
}

#[gpui::test]
fn return_focus_stops_resolving_after_the_first_usable_handle(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup, cx));
    redraw(cx);
    cx.update(|w, cx| {
        let trigger = view.read(cx).trigger.clone();
        let missing = cx.focus_handle();
        let candidates =
            [missing.clone(), trigger.clone()]
                .into_iter()
                .chain(std::iter::once_with(|| {
                    panic!("resolved another candidate after the trigger")
                }));
        assert_eq!(first_return_target(candidates, None, w), Some(trigger));
        assert_eq!(first_return_target([missing], None, w), None);
    });
}

#[gpui::test]
fn popup_close_skips_unavailable_and_departing_targets_before_returning_focus(
    cx: &mut TestAppContext,
) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    let (trigger, inside, after, missing) = cx.update(|_, cx| {
        let page = view.read(cx);
        (
            page.trigger.clone(),
            page.inside.clone(),
            page.after.clone(),
            cx.focus_handle(),
        )
    });
    for (requested, expected) in [
        (missing, &trigger),
        (inside.clone(), &trigger),
        (after.clone(), &after),
    ] {
        view.update(cx, |page, cx| {
            page.props.initial_focus = PopupFocusTarget::Content;
            page.props.final_focus = Some(PopupFocusTarget::Handle(requested));
            cx.notify();
        });
        cx.update(|w, cx| trigger.focus(w, cx));
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert!(popup.is_open());
        cx.update(|w, cx| assert!(view.read(cx).content.is_focused(w)));
        cx.simulate_keystrokes("escape");
        redraw(cx);
        assert!(!popup.is_open());
        cx.update(|w, _| assert!(expected.is_focused(w)));
    }
}

#[gpui::test]
fn a_popup_closed_before_deferred_focus_leaves_the_page_target_alone(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.props.initial_focus = PopupFocusTarget::Content;
        page
    });
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    cx.update(|w, cx| {
        let after = view.read(cx).after.clone();
        assert!(popup.set_open(true, Default::default(), w, cx));
        w.draw(cx).clear(cx);
        assert!(popup.set_open(false, Default::default(), w, cx));
        after.focus(w, cx);
    });
    redraw(cx);
    cx.update(|w, cx| assert!(view.read(cx).after.is_focused(w)));
}

#[gpui::test]
fn trap_focus_wraps_tab_but_allows_page_scroll_and_outside_press(cx: &mut TestAppContext) {
    for live in [false, true] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let configure = |modal, w: &mut Window, cx: &mut gpui::App| {
            popup.configure(
                PopupOptions {
                    modal: Some(modal),
                    ..Default::default()
                },
                w,
                cx,
            );
        };
        let mut view = crate::testing::mount(cx, |w, cx| {
            configure(if live { Modal::Full } else { Modal::TrapFocus }, w, cx);
            let mut page = Page::new(popup.clone(), cx);
            page.close_value = Some("closed".into());
            page
        });
        view.context()
            .update(|w, cx| drop(popup.open(Default::default(), w, cx)));
        view.settle();
        let outside = point(px(320.), px(220.));
        let wheel = gpui::ScrollEvent {
            position: outside,
            delta: gpui::ScrollDelta::Lines(point(0., -1.)),
            ..Default::default()
        };
        if live {
            view.context().simulate_event(wheel.clone());
            assert_eq!(view.read(|page, _, _| page.page_scrolls), 0);
            view.context()
                .update(|w, cx| configure(Modal::TrapFocus, w, cx));
            view.settle();
        }
        assert_eq!(popup.state().modal, Modal::TrapFocus);
        assert!(view.read(|page, w, _| page.inside.is_focused(w)));
        for (key, first) in [
            ("shift-tab", false),
            ("tab", true),
            ("tab", false),
            ("shift-tab", true),
        ] {
            view.keys(key);
            assert!(view.read(|page, w, cx| page.content.contains_focused(w, cx)));
            assert_eq!(view.read(|page, w, _| page.inside.is_focused(w)), first);
            assert!(popup.is_open());
        }
        assert!(view.read(|page, w, _| page.inside.is_focused(w)));
        view.context().simulate_event(wheel);
        assert_eq!(view.read(|page, _, _| page.page_scrolls), 1);
        view.click(outside, Default::default());
        view.settle();
        assert!(!popup.is_open());
        assert!(view.read(|page, w, _| page.after.is_focused(w)));
    }
}

#[gpui::test]
fn outside_mouse_press_waits_for_release_and_respects_page_focus(cx: &mut TestAppContext) {
    for (modal, on_control) in [
        (Modal::None, false),
        (Modal::None, true),
        (Modal::Full, true),
        (Modal::Pointer, true),
    ] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let (view, cx) = cx.add_window_view(|w, cx| {
            popup.configure(
                PopupOptions {
                    modal: Some(modal),
                    ..Default::default()
                },
                w,
                cx,
            );
            Page::new(popup.clone(), cx)
        });
        cx.update(|w, _| w.activate_window());
        redraw(cx);
        let (trigger, after) =
            view.read_with(cx, |page, _| (page.trigger.clone(), page.after.clone()));
        cx.update(|w, cx| trigger.focus(w, cx));
        cx.simulate_keystrokes("enter");
        redraw(cx);
        cx.update(|w, cx| assert!(view.read(cx).content.contains_focused(w, cx)));
        let outside = if on_control {
            point(px(320.), px(220.))
        } else {
            point(px(380.), px(380.))
        };
        cx.simulate_mouse_down(outside, MouseButton::Left, Default::default());
        assert!(!popup.is_open());
        let reached = modal == Modal::None && on_control;
        cx.update(|w, _| {
            assert!(
                !trigger.is_focused(w),
                "early focus return for {modal:?}, control={on_control}"
            );
            assert_eq!(after.is_focused(w), reached, "press target for {modal:?}");
        });
        redraw(cx);
        cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
        redraw(cx);
        cx.update(|w, _| {
            assert_eq!(trigger.is_focused(w), !reached, "release for {modal:?}");
            assert_eq!(after.is_focused(w), reached);
        });
    }
}

#[gpui::test]
fn outside_return_skips_a_target_removed_before_release(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.props.final_focus = Some(PopupFocusTarget::Handle(page.after.clone()));
        page
    });
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger.clone());
    cx.update(|w, cx| trigger.focus(w, cx));
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(popup.is_open());
    let outside = point(px(380.), px(380.));
    cx.simulate_mouse_down(outside, MouseButton::Left, Default::default());
    assert!(!popup.is_open());
    view.update(cx, |page, cx| {
        page.after = cx.focus_handle();
        cx.notify();
    });
    redraw(cx);
    cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
    redraw(cx);
    cx.update(|w, _| assert!(trigger.is_focused(w)));
}

#[gpui::test]
fn controlled_outside_return_waits_for_both_owner_and_release(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger.clone());
    let outside = point(px(380.), px(380.));
    let set = |open, w: &mut Window, cx: &mut gpui::App| {
        popup.configure(
            PopupOptions {
                open: Some(open),
                ..Default::default()
            },
            w,
            cx,
        )
    };
    for owner_first in [true, false] {
        cx.update(|w, cx| {
            trigger.focus(w, cx);
            set(true, w, cx);
        });
        redraw(cx);
        cx.update(|w, cx| assert!(view.read(cx).content.contains_focused(w, cx)));
        cx.simulate_mouse_down(outside, MouseButton::Left, Default::default());
        assert!(popup.is_open());
        if owner_first {
            cx.update(|w, cx| set(false, w, cx));
        } else {
            cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
        }
        redraw(cx);
        cx.update(|w, _| assert!(!trigger.is_focused(w)));
        if owner_first {
            cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
        } else {
            cx.update(|w, cx| set(false, w, cx));
        }
        redraw(cx);
        assert!(!popup.is_open());
        cx.update(|w, _| assert!(trigger.is_focused(w)));
    }
}

#[gpui::test]
fn missed_mouse_release_recovers_focus_unless_the_popup_reopened(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger.clone());
    for reopen in [false, true] {
        cx.update(|w, cx| trigger.focus(w, cx));
        cx.simulate_keystrokes("enter");
        redraw(cx);
        assert!(popup.is_open());
        cx.simulate_mouse_down(
            point(px(380.), px(380.)),
            MouseButton::Left,
            Default::default(),
        );
        redraw(cx);
        assert!(!popup.is_open());
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(999));
        redraw(cx);
        cx.update(|w, _| assert!(!trigger.is_focused(w)));
        if reopen {
            cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
            redraw(cx);
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(1));
        redraw(cx);
        cx.update(|w, cx| {
            assert_eq!(trigger.is_focused(w), !reopen);
            assert_eq!(view.read(cx).content.contains_focused(w, cx), reopen);
        });
    }
}

#[gpui::test]
fn controller_only_popup_returns_to_the_opener_after_a_redraw_during_the_press(
    cx: &mut TestAppContext,
) {
    struct ControllerPage {
        popup: PopupController,
        opener: FocusHandle,
        panel: FocusHandle,
        keep_mounted: bool,
    }
    impl Render for ControllerPage {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let content = popup_content(
                &self.popup,
                self.panel.clone(),
                PopupContentProps {
                    keep_mounted: self.keep_mounted,
                    initial_focus: PopupFocusTarget::Content,
                    ..Default::default()
                },
                window,
                cx,
                |_| div().size(px(100.)),
            );
            div()
                .size_full()
                .child(div().id("opener").track_focus(&self.opener))
                .children(content)
        }
    }

    for keep_mounted in [false, true] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let (page, cx) = cx.add_window_view(|_, cx| ControllerPage {
            popup: popup.clone(),
            opener: cx.focus_handle().tab_stop(true),
            panel: cx.focus_handle(),
            keep_mounted,
        });
        cx.update(|w, _| w.activate_window());
        redraw(cx);
        let opener = page.read_with(cx, |page, _| page.opener.clone());
        cx.update(|w, cx| {
            opener.focus(w, cx);
            assert!(popup.set_open(true, Default::default(), w, cx));
        });
        redraw(cx);
        cx.update(|w, cx| assert!(page.read(cx).panel.is_focused(w)));
        let outside = point(px(380.), px(380.));
        cx.simulate_mouse_down(outside, MouseButton::Left, Default::default());
        redraw(cx);
        assert!(!popup.is_open() && !popup.state().mounted);
        cx.update(|w, _| assert!(!opener.is_focused(w)));
        cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
        redraw(cx);
        cx.update(|w, _| assert!(opener.is_focused(w), "keep_mounted={keep_mounted}"));
    }
}

#[gpui::test]
fn outside_touch_tap_returns_focus_when_the_tap_is_delivered(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger.clone());
    cx.update(|w, cx| trigger.focus(w, cx));
    cx.simulate_keystrokes("enter");
    redraw(cx);
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        assert!(popup.is_open());
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position: point(px(380.), px(380.)),
            ..Default::default()
        });
    }
    assert!(!popup.is_open());
    cx.update(|w, _| assert!(trigger.is_focused(w)));
}

#[gpui::test]
fn dialog_dismissal_requires_an_outside_release_and_shields_lower_layers(cx: &mut TestAppContext) {
    let popup = create_popup(DIALOG_PRESET, None, Some(true));
    let requests = Rc::new(RefCell::new(Vec::new()));
    let heard = requests.clone();
    let (view, cx) = cx.add_window_view(|w, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |_, details| {
                    heard
                        .borrow_mut()
                        .push((details.reason, details.event.clone()));
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        Page::new(popup.clone(), cx)
    });
    redraw(cx);
    let (inside, beneath) = view.read_with(cx, |p, _| (p.panel.get().center(), p.beneath.clone()));
    let outside = point(px(380.), px(380.));
    cx.simulate_mouse_down(outside, MouseButton::Left, Default::default());
    assert!(popup.is_open());
    cx.simulate_mouse_up(inside, MouseButton::Left, Default::default());
    assert!(popup.is_open());
    cx.simulate_mouse_down(inside, MouseButton::Left, Default::default());
    cx.simulate_mouse_up(outside, MouseButton::Left, Default::default());
    assert!(popup.is_open());
    cx.simulate_click(outside, Default::default());
    assert!(!popup.is_open());
    assert_eq!(beneath.get(), 0);
    assert!(
        matches!(requests.borrow().as_slice(), [(ChangeReason::OutsidePress, Some(InputEvent::MouseUp(event)))] if event.position == outside)
    );
    cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
    redraw(cx);
    cx.simulate_keystrokes("escape");
    assert!(!popup.is_open());
    assert!(
        matches!(requests.borrow().last(), Some((ChangeReason::EscapeKey, Some(InputEvent::Key(event)))) if event.keystroke.key == "escape")
    );
    assert_eq!(beneath.get(), 0);
}

fn open_at(popup: &PopupController, cx: &mut gpui::VisualTestContext) -> Bounds<Pixels> {
    let rect = Bounds::new(point(px(280.), px(126.)), gpui::size(px(46.), px(28.)));
    cx.update(|window, cx| {
        let anchor = crate::platform::VirtualAnchor::Rect(Rc::new(move || rect));
        drop(popup.open(
            PopupOpenOptions {
                anchor: Some(anchor.into()),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    redraw(cx);
    rect
}

#[gpui::test]
fn controller_anchor_precedes_content_anchor_only_for_its_open(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.props.anchor = Some(Anchor::Element(crate::kernel::Parts::default().ensure(
            "anchor",
            &"alternate".into(),
            cx,
        )));
        page
    });
    let rect = open_at(&popup, cx);
    assert_eq!(popup.geometry().unwrap().anchor, rect.size);
    cx.update(|w, cx| assert!(popup.set_open(false, Default::default(), w, cx)));
    redraw(cx);
    let trigger = cx.debug_bounds("preview-project-trigger").unwrap();
    cx.simulate_click(trigger.center(), Default::default());
    redraw(cx);
    assert!(popup.is_open());
    assert_eq!(
        popup.geometry().unwrap().anchor,
        gpui::size(px(125.), px(36.))
    );
    view.update(cx, |page, cx| {
        page.props.anchor = None;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert_eq!(popup.geometry().unwrap().anchor, trigger.size);
}

#[gpui::test]
fn popup_placement_tracks_live_props_and_returns_to_preset_defaults(cx: &mut TestAppContext) {
    use crate::platform::{Align, PhysicalSide};

    for fresh in [false, true] {
        let popup = create_popup(
            PopupPreset {
                side: Some(Side::Right),
                ..POPOVER_PRESET
            },
            None,
            None,
        );
        let above = PopupContentProps {
            side: Some(Side::Top),
            side_offset: Some(px(8.)),
            ..Default::default()
        };
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut page = Page::new(popup.clone(), cx);
            if fresh {
                page.props = above.clone();
            }
            page
        });
        let rect = open_at(&popup, cx);
        let panel =
            |cx: &mut gpui::VisualTestContext| view.read_with(cx, |page, _| page.panel.get());
        let update = |cx: &mut gpui::VisualTestContext, props| {
            view.update(cx, |page, cx| {
                page.props = props;
                cx.notify();
            });
            crate::testing::settle(cx);
        };
        if !fresh {
            assert_eq!(popup.geometry().unwrap().side, PhysicalSide::Right);
            update(cx, above);
        }
        let geometry = popup.geometry().unwrap();
        assert_eq!(geometry.side, PhysicalSide::Top);
        assert_eq!(geometry.align, Align::Center);
        assert_eq!(panel(cx).center().x, rect.center().x);
        assert_eq!(panel(cx).bottom(), rect.top() - px(8.));

        update(
            cx,
            PopupContentProps {
                side: Some(Side::Bottom),
                align: Some(Align::End),
                align_offset: Some(px(3.)),
                ..Default::default()
            },
        );
        assert_eq!(panel(cx).right(), rect.right() - px(3.));
        assert_eq!(panel(cx).top(), rect.bottom() + px(4.));

        update(cx, Default::default());
        assert_eq!(popup.geometry().unwrap().side, PhysicalSide::Right);
        assert_eq!(panel(cx).left(), rect.right() + px(4.));
        assert_eq!(panel(cx).center().y, rect.center().y);
    }
}

#[gpui::test]
fn controller_position_does_not_shield_an_outside_press(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
    let rect = open_at(&popup, cx);
    assert_eq!(popup.geometry().unwrap().anchor, rect.size);
    assert!(!view.read_with(cx, |page, _| page.panel.get().contains(&rect.center())));
    cx.simulate_mouse_down(rect.center(), MouseButton::Left, Default::default());
    assert!(!popup.is_open());
    cx.simulate_mouse_up(rect.center(), MouseButton::Left, Default::default());
}

#[gpui::test]
fn first_trigger_anchors_and_toggles_an_initial_or_controller_open(cx: &mut TestAppContext) {
    for initial in [true, false] {
        let popup = create_popup(POPOVER_PRESET, None, Some(initial));
        let (view, cx) = cx.add_window_view(|_, cx| Page::new(popup.clone(), cx));
        cx.simulate_accessibility_activation();
        if !initial {
            cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
        }
        redraw(cx);
        assert_eq!(popup.state().trigger.as_deref(), Some("trigger"));
        let bounds = popup.0.borrow().anchor.as_ref().unwrap().rect().unwrap();
        assert_eq!(bounds.size.width, px(80.));
        assert!(view.read_with(cx, |page, _| page.panel.get().top() >= bounds.bottom()));
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        assert!(
            nodes
                .values()
                .any(|n| n["aria"]["role"] == "Button" && n["aria"]["expanded"] == true)
        );
        assert!(
            nodes
                .values()
                .any(|n| n["aria"]["role"] == "Dialog" && n["aria"]["label"] == "Projects")
        );
        cx.simulate_click(bounds.center(), Default::default());
        assert!(!popup.is_open());
    }
}

#[gpui::test]
fn keyboard_previews_keep_the_link_role_and_close_when_focus_leaves(cx: &mut TestAppContext) {
    for preset in [TOOLTIP_PRESET, HOVER_CARD_PRESET] {
        let popup = create_popup(preset, None, None);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let heard = changes.clone();
        let (view, cx) = cx.add_window_view(|w, cx| {
            popup.configure(
                PopupOptions {
                    delay: Some(std::time::Duration::ZERO),
                    on_open_change: Some(Rc::new(move |_, details| {
                        heard.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                },
                w,
                cx,
            );
            Page::new(popup.clone(), cx)
        });
        cx.simulate_accessibility_activation();
        cx.update(|w, _| w.activate_window());
        redraw(cx);
        cx.update(|w, cx| view.read(cx).before.clone().focus(w, cx));
        cx.simulate_keystrokes("tab");
        redraw(cx);
        assert!(popup.is_open());
        cx.update(|w, cx| assert!(view.read(cx).trigger.is_focused(w)));
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert!(
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|n| n["aria"]["role"] == "Link" && n["aria"]["label"] == "Projects")
        );
        if preset.behavior == PopupBehavior::HoverCard {
            cx.simulate_keystrokes("tab");
            redraw(cx);
            cx.update(|w, cx| assert!(view.read(cx).content.contains_focused(w, cx)));
            assert!(popup.is_open());
        }
        cx.update(|w, cx| view.read(cx).after.clone().focus(w, cx));
        redraw(cx);
        assert!(!popup.is_open());
        assert_eq!(
            *changes.borrow(),
            [ChangeReason::TriggerFocus, ChangeReason::FocusOut]
        );
    }
}

#[test]
fn accesskit_exposes_disabled_triggers_and_only_full_modality() {
    use gpui::accesskit::{HasPopup, Node};
    let mut hint = Node::new(Role::Label);
    slots::shortcut_accessibility(&mut hint);
    assert!(hint.is_hidden());
    let mut trigger = Node::new(Role::Button);
    slots::trigger_accessibility(&mut trigger, DIALOG_PRESET, true);
    assert!(trigger.is_disabled());
    assert_eq!(trigger.has_popup(), Some(HasPopup::Dialog));
    for modal in [Modal::Full, Modal::TrapFocus, Modal::Pointer, Modal::None] {
        let mut node = Node::new(Role::Dialog);
        slots::dialog_accessibility(&mut node, modal);
        assert_eq!(node.is_modal(), modal == Modal::Full);
        for open in [false, true] {
            assert_eq!(
                slots::trigger_expanded(DIALOG_PRESET, modal, open),
                (modal != Modal::Full).then_some(open)
            );
        }
    }
}

#[gpui::test]
fn popup_link_preserves_its_role_and_leaves_enter_to_the_author(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.authored_role = Some(Role::Link);
        page
    });
    cx.simulate_accessibility_activation();
    redraw(cx);
    let target = popup.0.borrow().triggers[0].upgrade().unwrap();
    assert!(
        target.accessible_press.borrow().is_none(),
        "leave the link's activation to its author"
    );
    cx.update(|window, cx| view.read(cx).trigger.clone().focus(window, cx));
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(!popup.is_open());
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    assert!(
        tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| { node["aria"]["role"] == "Link" && node["aria"]["label"] == "Projects" })
    );

    view.update(cx, |page, cx| {
        page.authored_role = None;
        cx.notify();
    });
    redraw(cx);
    assert!(target.accessible_press.borrow().is_some());
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(popup.is_open());
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
        node["aria"]["role"] == "Button"
            && node["aria"]["label"] == "Projects"
            && node["aria"]["expanded"] == true
    }));
}

#[gpui::test]
fn popup_trigger_preserves_field_roles_tab_stops_and_activation_keys(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.authored_role = Some(Role::TextInput);
        page.trigger = page.trigger.tab_stop(false);
        page
    });
    cx.simulate_accessibility_activation();
    redraw(cx);
    for role in [
        Role::TextInput,
        Role::MultilineTextInput,
        Role::ComboBox,
        Role::EditableComboBox,
    ] {
        view.update(cx, |page, cx| {
            page.authored_role = Some(role);
            cx.notify();
        });
        redraw(cx);
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let field = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["label"] == "Projects")
            .unwrap();
        assert_eq!(field["aria"]["role"], format!("{role:?}"));
        cx.update(|w, cx| view.read(cx).before.clone().focus(w, cx));
        cx.simulate_keystrokes("tab");
        assert!(
            cx.update(|w, cx| view.read(cx).after.is_focused(w)),
            "{role:?}"
        );
        cx.update(|w, cx| view.read(cx).trigger.clone().focus(w, cx));
        redraw(cx);
        for key in ["enter", "space"] {
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            let down = gpui::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            let prevented = cx.update(|w, cx| {
                w.dispatch_event(gpui::PlatformInput::KeyDown(down), cx)
                    .default_prevented
            });
            assert!(!prevented, "{role:?} prevented {key}");
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
            redraw(cx);
            assert!(!popup.is_open(), "{role:?} consumed {key}");
            assert!(cx.update(|w, cx| view.read(cx).trigger.is_focused(w)));
        }
        assert!(
            popup.0.borrow().triggers[0]
                .upgrade()
                .unwrap()
                .accessible_press
                .borrow()
                .is_none()
        );
    }
    let field = popup.0.borrow().anchor.as_ref().unwrap().rect().unwrap();
    cx.simulate_click(field.center(), Default::default());
    redraw(cx);
    assert!(popup.is_open(), "a real click still opens the popup");
}

#[gpui::test]
fn popup_button_leaves_enter_to_a_focused_descendant(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut page = Page::new(popup.clone(), cx);
        page.nested_field = Some(cx.focus_handle());
        page
    });
    redraw(cx);
    let field = view.read_with(cx, |page, _| page.nested_field.clone().unwrap());
    cx.update(|w, cx| field.focus(w, cx));
    redraw(cx);
    cx.simulate_keystrokes("enter");
    redraw(cx);
    assert!(cx.update(|w, _| field.is_focused(w)));
    assert!(!popup.is_open());
}

#[gpui::test]
fn mounted_popover_stays_open_when_focus_leaves_until_dismissal_is_enabled(
    cx: &mut TestAppContext,
) {
    let popup = create_popup(POPOVER_PRESET, None, Some(true));
    let attempts = Rc::new(Cell::new(0));
    let (view, cx) = cx.add_window_view(|window, cx| {
        let attempts = attempts.clone();
        popup.configure(
            PopupOptions {
                dismissible: Some(false),
                on_dismiss_attempt: Some(Rc::new(move |_| attempts.set(attempts.get() + 1))),
                ..Default::default()
            },
            window,
            cx,
        );
        Page::new(popup.clone(), cx)
    });
    cx.update(|window, _| window.activate_window());
    redraw(cx);
    for dismissible in [false, true] {
        cx.update(|window, cx| {
            if dismissible {
                popup.configure(PopupOptions::default(), window, cx);
            }
            let inside = view.read(cx).inside.clone();
            inside.focus(window, cx);
        });
        redraw(cx);
        cx.update(|window, cx| view.read(cx).after.clone().focus(window, cx));
        redraw(cx);
        assert_eq!(popup.is_open(), !dismissible);
        assert_eq!(attempts.get(), 0);
    }
}

#[gpui::test]
fn hover_card_disabled_during_pointer_or_focus_delay_stays_closed(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let delay = std::time::Duration::from_millis(200);
    for (keyboard, reenable) in [(false, false), (true, false), (false, true), (true, true)] {
        let popup = create_popup(HOVER_CARD_PRESET, None, None);
        let (view, visual) = cx.add_window_view(|window, cx| {
            popup.configure(
                PopupOptions {
                    delay: Some(delay),
                    ..Default::default()
                },
                window,
                cx,
            );
            Page::new(popup.clone(), cx)
        });
        visual.update(|window, _| window.activate_window());
        redraw(visual);
        if keyboard {
            visual.update(|window, cx| view.read(cx).before.clone().focus(window, cx));
            visual.simulate_keystrokes("tab");
            redraw(visual);
        } else {
            let trigger = visual
                .debug_bounds("preview-project-trigger")
                .unwrap()
                .center();
            visual.simulate_mouse_move(trigger, None, Default::default());
        }
        assert!(!popup.is_open());
        visual.update(|window, cx| {
            if keyboard {
                assert!(view.read(cx).trigger.is_focused(window));
            }
            popup.configure(
                PopupOptions {
                    disabled: true,
                    delay: Some(delay),
                    ..Default::default()
                },
                window,
                cx,
            );
            if reenable {
                popup.configure(
                    PopupOptions {
                        delay: Some(delay),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            }
        });
        clock.advance_clock(delay + std::time::Duration::from_millis(100));
        visual.run_until_parked();
        assert!(!popup.is_open());
    }
}

#[gpui::test]
fn shared_popup_reports_every_trigger_button_escape_outside_and_controller_change(
    cx: &mut TestAppContext,
) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let heard = reasons.clone();
    let mut view = crate::testing::mount(cx, |window, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    heard.borrow_mut().push((open, details.reason));
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        let mut page = Page::new(popup.clone(), cx);
        page.close_value = Some("saved".into());
        page
    });
    let click = |view: &mut crate::testing::Mounted<Page>, name| {
        let target = view.part(name).unwrap();
        view.click(target, Default::default());
        view.settle();
    };
    click(&mut view, "preview-project-trigger");
    click(&mut view, "preview-project-trigger");
    click(&mut view, "preview-project-trigger");
    click(&mut view, "popup-close");
    click(&mut view, "preview-project-trigger");
    view.keys("escape");
    click(&mut view, "preview-project-trigger");
    view.click(point(px(350.), px(260.)), Default::default());
    view.settle();
    view.context().update(|w, cx| {
        assert!(popup.set_open(true, Default::default(), w, cx));
        assert!(popup.close(Default::default(), None, w, cx));
    });
    assert_eq!(
        *reasons.borrow(),
        [
            (true, ChangeReason::TriggerPress),
            (false, ChangeReason::TriggerPress),
            (true, ChangeReason::TriggerPress),
            (false, ChangeReason::ClosePress),
            (true, ChangeReason::TriggerPress),
            (false, ChangeReason::EscapeKey),
            (true, ChangeReason::TriggerPress),
            (false, ChangeReason::OutsidePress),
            (true, ChangeReason::Imperative),
            (false, ChangeReason::Imperative),
        ]
    );
}

#[gpui::test]
fn popover_flows_between_the_active_trigger_and_its_page_successor(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let mut view = crate::testing::mount(cx, |_, cx| Page::new(popup.clone(), cx));
    let trigger = view.read(|page, _, _| page.trigger.clone());
    view.context()
        .update(|window, cx| trigger.focus(window, cx));
    view.keys("enter");
    view.settle();
    assert!(view.read(|page, w, _| page.inside.is_focused(w)));
    view.keys("shift-tab");
    view.settle();
    assert!(view.read(|page, w, _| page.trigger.is_focused(w)));
    assert!(popup.is_open());
    view.keys("tab");
    assert!(view.read(|page, w, _| page.inside.is_focused(w)));
    view.keys("tab");
    view.settle();
    assert!(view.read(|page, w, _| page.after.is_focused(w)));
    assert!(!popup.is_open());
}

#[gpui::test]
async fn shared_close_is_tabbable_and_returns_its_value_from_enter_and_space(
    cx: &mut TestAppContext,
) {
    for key in ["enter", "space"] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let mut view = crate::testing::mount(cx, |_, cx| {
            let mut page = Page::new(popup.clone(), cx);
            page.close_value = Some("saved".into());
            page
        });
        let result = view
            .context()
            .update(|w, cx| popup.open(Default::default(), w, cx));
        view.settle();
        assert!(view.read(|page, w, _| page.inside.is_focused(w)));
        view.keys("tab");
        assert!(popup.is_open(), "Tab skipped the close button");
        view.keys(key);
        view.settle();
        assert!(!popup.is_open());
        let result = result.await;
        assert_eq!(result.reason, ChangeReason::ClosePress);
        assert_eq!(result.source, ChangeSource::Keyboard);
        assert_eq!(result.return_value.as_deref(), Some("saved"));
    }
}

#[gpui::test]
fn retained_popup_close_leaves_the_tab_order_during_exit(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, Some(true));
    let (view, cx) = cx.add_window_view(|window, cx| {
        popup.configure(
            PopupOptions {
                exit_duration: std::time::Duration::from_millis(200),
                ..Default::default()
            },
            window,
            cx,
        );
        let mut page = Page::new(popup.clone(), cx);
        page.close_value = Some("saved".into());
        page
    });
    crate::testing::settle(cx);
    cx.simulate_keystrokes("escape");
    crate::testing::settle(cx);
    assert!(!popup.is_open() && popup.state().mounted);
    assert!(cx.debug_bounds("popup-close").is_some());
    cx.update(|window, cx| {
        let inside = view.read(cx).inside.clone();
        inside.focus(window, cx);
        window.focus_next(cx);
        let page = view.read(cx);
        assert!(
            [&page.before, &page.trigger, &page.after]
                .iter()
                .any(|handle| handle.is_focused(window)),
            "Tab reached the exiting close button"
        );
    });
}

#[gpui::test]
fn disabling_automatic_opening_keeps_press_triggers_available(cx: &mut TestAppContext) {
    for preset in [POPOVER_PRESET, DIALOG_PRESET] {
        let popup = create_popup(preset, None, None);
        let (view, cx) = cx.add_window_view(|window, cx| {
            popup.configure(
                PopupOptions {
                    disabled: true,
                    open_on_hover: true,
                    ..Default::default()
                },
                window,
                cx,
            );
            Page::new(popup.clone(), cx)
        });
        redraw(cx);
        let target = cx.debug_bounds("preview-project-trigger").unwrap().center();
        cx.simulate_mouse_move(target, None, Default::default());
        crate::testing::settle(cx);
        assert!(!popup.is_open());
        cx.simulate_click(target, Default::default());
        crate::testing::settle(cx);
        assert!(popup.is_open(), "an enabled trigger still accepts a press");
        cx.simulate_keystrokes("escape");
        crate::testing::settle(cx);
        assert!(cx.update(|w, cx| view.read(cx).trigger.is_focused(w)));
        cx.simulate_keystrokes("enter");
        crate::testing::settle(cx);
        assert!(popup.is_open());
        cx.simulate_keystrokes("escape");
        crate::testing::settle(cx);
        view.update_in(cx, |view, _, cx| {
            view.trigger_disabled = true;
            cx.notify();
        });
        redraw(cx);
        cx.simulate_click(target, Default::default());
        crate::testing::settle(cx);
        assert!(!popup.is_open());
    }
}

#[gpui::test]
fn trigger_opening_distinguishes_enter_and_mouse_press(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let sources = Rc::new(RefCell::new(Vec::new()));
    let heard = sources.clone();
    let (view, cx) = cx.add_window_view(|w, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    if open {
                        heard.borrow_mut().push((details.reason, details.source));
                    }
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        Page::new(popup.clone(), cx)
    });
    redraw(cx);
    cx.update(|w, cx| view.read(cx).trigger.clone().focus(w, cx));
    cx.simulate_keystrokes("enter");
    crate::testing::settle(cx);
    assert!(popup.is_open());
    assert_eq!(
        *sources.borrow(),
        [(ChangeReason::TriggerPress, ChangeSource::Keyboard)]
    );
    cx.simulate_keystrokes("escape");
    crate::testing::settle(cx);
    assert!(!popup.is_open());
    let trigger = cx.debug_bounds("preview-project-trigger").unwrap();
    cx.simulate_click(trigger.center(), Default::default());
    crate::testing::settle(cx);
    assert!(popup.is_open());
    assert_eq!(
        *sources.borrow(),
        [
            (ChangeReason::TriggerPress, ChangeSource::Keyboard),
            (ChangeReason::TriggerPress, ChangeSource::Mouse)
        ]
    );
}

#[gpui::test]
fn assistive_popup_click_opens_like_a_key_without_a_pointer_press(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let heard = changes.clone();
    let (view, cx) = cx.add_window_view(|w, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    heard.borrow_mut().push((
                        open,
                        details.reason,
                        details.source,
                        details.event.is_some(),
                    ));
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        Page::new(popup.clone(), cx)
    });
    cx.simulate_accessibility_activation();
    redraw(cx);
    let target = popup.0.borrow().triggers[0].upgrade().unwrap();
    let press = || {
        target
            .accessible_press
            .borrow()
            .clone()
            .expect("registered AccessKit Click")
    };
    cx.update(|w, cx| press()(w, cx));
    crate::testing::settle(cx);
    assert!(popup.is_open());
    assert!(cx.update(|w, cx| view.read(cx).inside.is_focused(w)));
    cx.update(|w, cx| press()(w, cx));
    crate::testing::settle(cx);
    assert!(!popup.is_open());
    let stale = press();
    view.update_in(cx, |view, _, cx| {
        view.trigger_disabled = true;
        cx.notify();
    });
    redraw(cx);
    assert!(target.accessible_press.borrow().is_none());
    cx.update(|w, cx| stale(w, cx));
    crate::testing::settle(cx);
    assert!(!popup.is_open());
    assert_eq!(
        *changes.borrow(),
        [
            (
                true,
                ChangeReason::TriggerPress,
                ChangeSource::Keyboard,
                false
            ),
            (
                false,
                ChangeReason::TriggerPress,
                ChangeSource::Keyboard,
                false
            )
        ]
    );
}

#[gpui::test]
fn hover_takeover_keeps_a_focused_panel_and_other_windows_open(cx: &mut TestAppContext) {
    fn hover(popup: &PopupController, cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| {
            assert!(popup.set_open(
                true,
                PopupChangeOptions {
                    reason: Some(ChangeReason::TriggerHover),
                    event: None,
                },
                window,
                cx
            ));
        });
        crate::testing::settle(cx);
    }

    let peer = create_popup(HOVER_CARD_PRESET, None, None);
    let (_, other) = cx.add_window_view(|_, _| Empty);
    hover(&peer, other);
    let first = create_popup(POPOVER_PRESET, None, None);
    let (view, window) = cx.add_window_view(|_, cx| Page::new(first.clone(), cx));
    window.update(|w, _| w.activate_window());
    hover(&first, window);
    assert!(first.is_open() && peer.is_open());

    window.update(|w, cx| {
        first.configure(
            PopupOptions {
                open_on_hover: true,
                close_delay: Some(std::time::Duration::from_millis(35)),
                ..Default::default()
            },
            w,
            cx,
        );
        view.read(cx).inside.clone().focus(w, cx);
    });
    redraw(window);
    let trigger = first.0.borrow().anchor.as_ref().unwrap().rect().unwrap();
    window.simulate_mouse_move(trigger.center(), None, Default::default());
    window.simulate_mouse_move(point(px(420.), px(360.)), None, Default::default());
    window
        .executor()
        .advance_clock(std::time::Duration::from_millis(60));
    redraw(window);
    assert!(first.is_open(), "pointer leave must respect content focus");
    let next = create_popup(HOVER_CARD_PRESET, None, None);
    hover(&next, window);
    assert!(first.is_open() && next.is_open() && peer.is_open());
    assert!(window.update(|w, cx| view.read(cx).inside.is_focused(w)));
    let last = create_popup(POPOVER_PRESET, None, None);
    hover(&last, window);
    assert!(first.is_open() && last.is_open() && peer.is_open());
    assert!(!next.is_open());
}

#[gpui::test]
fn hover_takeover_retries_a_refused_close_on_the_next_entry(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let first = create_popup(POPOVER_PRESET, None, None);
    let close_count = Rc::new(Cell::new(0));
    let attempts = close_count.clone();
    cx.update(|w, cx| {
        first.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open {
                        assert_eq!(details.reason, ChangeReason::TriggerHover);
                        if attempts.get() == 0 {
                            details.cancel();
                        }
                        attempts.set(attempts.get() + 1);
                    }
                })),
                ..Default::default()
            },
            w,
            cx,
        );
        let open = |popup: &PopupController, w: &mut Window, cx: &mut gpui::App| {
            assert!(popup.set_open(
                true,
                PopupChangeOptions {
                    reason: Some(ChangeReason::TriggerHover),
                    event: None,
                },
                w,
                cx
            ));
        };
        open(&first, w, cx);
        let second = create_popup(HOVER_CARD_PRESET, None, None);
        open(&second, w, cx);
        assert!(first.is_open() && second.is_open());
        assert_eq!(close_count.get(), 1);
        let last = create_popup(POPOVER_PRESET, None, None);
        open(&last, w, cx);
        assert!(!first.is_open() && !second.is_open() && last.is_open());
        assert_eq!(close_count.get(), 2);
    });
}

#[gpui::test]
fn popup_rules_extend_every_open_change_and_preserve_cancellation(cx: &mut TestAppContext) {
    struct Tag {
        name: &'static str,
        sequence: usize,
    }
    let popup = create_popup(POPOVER_PRESET, None, None);
    let received = Rc::new(RefCell::new(Vec::new()));
    let options = |name| {
        let received = received.clone();
        let sequence = Cell::new(0);
        PopupOptions::default().on_open_change_with_details(
            move || {
                sequence.set(sequence.get() + 1);
                Tag {
                    name,
                    sequence: sequence.get(),
                }
            },
            move |open, details| {
                received.borrow_mut().push((
                    details.extra.name,
                    details.extra.sequence,
                    open,
                    details.reason,
                    details.source,
                    details.return_value.cloned(),
                ));
                if details.extra.name == "locked" {
                    details.cancel();
                }
            },
        )
    };
    let (_, cx) = cx.add_window_view(|window, cx| {
        popup.configure(options("share"), window, cx);
        Page::new(popup.clone(), cx)
    });
    redraw(cx);
    let trigger = popup.0.borrow().anchor.as_ref().unwrap().rect().unwrap();
    cx.simulate_click(trigger.center(), Default::default());
    redraw(cx);
    assert!(popup.is_open());
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(!popup.is_open());
    assert_eq!(
        *received.borrow(),
        [
            (
                "share",
                1,
                true,
                ChangeReason::TriggerPress,
                ChangeSource::Mouse,
                None
            ),
            (
                "share",
                2,
                false,
                ChangeReason::EscapeKey,
                ChangeSource::Keyboard,
                None
            ),
        ]
    );
    cx.update(|window, cx| {
        assert!(popup.set_open(true, Default::default(), window, cx));
        popup.configure(options("locked"), window, cx);
        assert!(!popup.close(Default::default(), Some("draft".into()), window, cx));
    });
    assert!(popup.is_open());
    assert_eq!(
        received.borrow().last(),
        Some(&(
            "locked",
            1,
            false,
            ChangeReason::Imperative,
            ChangeSource::Programmatic,
            Some("draft".into())
        ))
    );
}
