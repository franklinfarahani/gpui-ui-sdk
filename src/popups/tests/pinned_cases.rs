//! Native equivalents of the pinned shared popup assertions.

use super::*;
use futures_util::FutureExt;
use gpui::{
    Bounds, FocusHandle, Pixels, TouchEvent, TouchId, TouchPhase, canvas, point, prelude::*, px,
    size,
};
use std::cell::Cell;

type Panel = (Option<u8>, Presentation, Modal);

#[derive(Default)]
struct Observed {
    delay_content: Cell<bool>,
    keep_mounted: Cell<bool>,
    track_presses: Cell<bool>,
    occluding_action: Cell<bool>,
    presses: RefCell<Vec<&'static str>>,
    expanded: [Cell<bool>; 2],
    panel: Cell<Option<Panel>>,
    modality: Cell<Option<&'static str>>,
    bounds: Cell<Bounds<Pixels>>,
    painted: Cell<Option<Bounds<Pixels>>>,
}

struct Host {
    controller: PopupController<u8, u8>,
    triggers: [FocusHandle; 2],
    content: FocusHandle,
    observed: Rc<Observed>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let triggers = ["a", "b"]
            .into_iter()
            .enumerate()
            .map(|(index, id)| {
                let observed = self.observed.clone();
                popup_trigger(
                    &self.controller,
                    id.into(),
                    self.triggers[index].clone(),
                    None,
                    PopupTriggerProps {
                        payload: Some(index as u8 + 1),
                        label: Some(id.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                    move |state| {
                        observed.expanded[index].set(state.open);
                        div()
                            .debug_selector(move || id.into())
                            .size(px(36.))
                            .child(id)
                    },
                )
            })
            .collect::<Vec<_>>();
        self.observed.panel.set(None);
        self.observed.painted.set(None);
        let observed = self.observed.clone();
        let content = if self.observed.delay_content.get() {
            None
        } else {
            popup_content(
                &self.controller,
                self.content.clone(),
                PopupContentProps {
                    keep_mounted: observed.keep_mounted.get(),
                    ..Default::default()
                },
                window,
                cx,
                move |state| {
                    observed.modality.set(state.modality);
                    observed
                        .panel
                        .set(Some((state.payload, state.presentation, state.modal)));
                    let observed = observed.clone();
                    let painted = observed.clone();
                    div()
                        .w(px(96.))
                        .h(px(72.))
                        .when(observed.track_presses.get(), |panel| {
                            let inside = observed.clone();
                            panel.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .when(observed.occluding_action.get(), |action| {
                                        action.occlude()
                                    })
                                    .id("surface-action")
                                    .on_click(move |_, _, _| {
                                        inside.presses.borrow_mut().push("panel");
                                    }),
                            )
                        })
                        .child(
                            canvas(
                                move |bounds, _, _| observed.bounds.set(bounds),
                                move |bounds, (), window, _| {
                                    painted
                                        .painted
                                        .set(Some(bounds.intersect(&window.content_mask().bounds)));
                                },
                            )
                            .size_full(),
                        )
                },
            )
        };
        div()
            .size_full()
            .when(self.observed.track_presses.get(), |root| {
                let down = self.observed.clone();
                let click = self.observed.clone();
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .id("underlay-action")
                        .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
                            assert!(!window.default_prevented());
                            down.presses.borrow_mut().push("down");
                        })
                        .on_click(move |_, _, _| click.presses.borrow_mut().push("click")),
                )
            })
            .child(div().flex().children(triggers))
            .children(content)
    }
}

fn mount<'a>(
    cx: &'a mut TestAppContext,
    controller: &PopupController<u8, u8>,
) -> (&'a mut gpui::VisualTestContext, Rc<Observed>) {
    let observed = Rc::new(Observed::default());
    let (_, view) = cx.add_window_view(|_, cx| Host {
        controller: controller.clone(),
        triggers: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        content: cx.focus_handle(),
        observed: observed.clone(),
    });
    view.update(|window, _| window.activate_window());
    settle(view);
    (view, observed)
}

fn settle(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

#[gpui::test]
async fn mounted_popup_content_receives_controller_payload_and_result_preserves_default_close(
    cx: &mut TestAppContext,
) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    let closed = cx.update(|window, cx| {
        popup.open(
            PopupOpenOptions {
                payload: Some(3),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    settle(cx);
    assert_eq!(popup.get_payload(), Some(3));
    assert_eq!(
        observed.panel.get(),
        Some((Some(3), Presentation::Popover, Modal::None))
    );
    cx.update(|window, cx| assert!(popup.close(Default::default(), Some(7), window, cx)));
    let result = closed.await;
    assert_eq!(result.reason, ChangeReason::Imperative);
    assert_eq!(result.source, ChangeSource::Programmatic);
    assert_eq!(result.return_value, Some(7));
    assert_eq!(popup.get_payload(), Some(3));
}

#[gpui::test]
fn vetoed_default_popup_open_resolves_without_a_close_request(cx: &mut TestAppContext) {
    let popup = create_popup::<(), String>(POPOVER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let result = cx.update(|window, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(|open, proposal| {
                    assert!(open);
                    proposal.cancel();
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        popup.open(Default::default(), window, cx)
    });
    assert!(!popup.is_open());
    let result = result
        .now_or_never()
        .expect("a veto must resolve immediately");
    assert_eq!(result.reason, ChangeReason::Imperative);
    assert_eq!(result.source, ChangeSource::Programmatic);
    assert_eq!(result.return_value, None);
}

#[gpui::test]
fn popup_set_open_and_toggle_deliver_reasons_and_complete_without_mounted_parts(
    cx: &mut TestAppContext,
) {
    let popup = create_popup::<(), String>(POPOVER_PRESET, None, None);
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let completed = Rc::new(RefCell::new(Vec::new()));
    cx.update(|window, cx| {
        let observed = reasons.clone();
        let complete = completed.clone();
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    observed.borrow_mut().push((open, details.reason))
                })),
                on_open_change_complete: Some(Rc::new(move |open| {
                    complete.borrow_mut().push(open)
                })),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(!popup.state().mounted);
        assert!(popup.set_open(true, Default::default(), window, cx));
        assert!(popup.state().mounted);
        assert_eq!(completed.borrow().as_slice(), [true]);
        assert!(popup.toggle(
            PopupChangeOptions {
                reason: Some(ChangeReason::TriggerPress),
                event: None,
            },
            window,
            cx
        ));
        assert_eq!(completed.borrow().as_slice(), [true, false]);
        assert!(!popup.state().mounted);
        assert!(popup.0.borrow().content_focus.is_none());
    });
    assert_eq!(
        reasons.borrow().as_slice(),
        [
            (true, ChangeReason::Imperative),
            (false, ChangeReason::TriggerPress),
        ]
    );
}

fn accessible_expansion(cx: &mut gpui::VisualTestContext) -> [bool; 2] {
    let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    ["a", "b"].map(|label| {
        nodes
            .values()
            .find(|node| node["aria"]["label"] == label && node["aria"]["role"] == "Button")
            .unwrap()["aria"]["expanded"]
            .as_bool()
            .unwrap()
    })
}

#[gpui::test]
fn only_the_active_mounted_trigger_is_expanded_and_supplies_the_payload(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    assert_eq!(observed.expanded.each_ref().map(Cell::get), [false, false]);
    cx.simulate_accessibility_activation();
    settle(cx);
    assert_eq!(accessible_expansion(cx), [false, false]);
    let trigger = cx.debug_bounds("b").unwrap().center();
    cx.simulate_click(trigger, Default::default());
    settle(cx);
    assert_eq!(observed.expanded.each_ref().map(Cell::get), [false, true]);
    assert_eq!(accessible_expansion(cx), [false, true]);
    assert_eq!(popup.state().trigger.as_deref(), Some("b"));
    assert_eq!(popup.get_payload(), Some(2));
    assert_eq!(observed.panel.get().unwrap().0, Some(2));
    cx.update(|window, cx| assert!(popup.set_open(false, Default::default(), window, cx)));
    settle(cx);
    let trigger = cx.debug_bounds("a").unwrap().center();
    cx.simulate_click(trigger, Default::default());
    settle(cx);
    assert_eq!(observed.expanded.each_ref().map(Cell::get), [true, false]);
    assert_eq!(accessible_expansion(cx), [true, false]);
    assert_eq!(popup.state().trigger.as_deref(), Some("a"));
    assert_eq!(popup.get_payload(), Some(1));
}

#[gpui::test]
fn rebinding_nonmodal_popover_content_after_blur_does_not_take_focus(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
    settle(cx);
    cx.update(|w, _| {
        assert!(
            popup
                .0
                .borrow()
                .content_focus
                .as_ref()
                .unwrap()
                .is_focused(w)
        )
    });
    observed.delay_content.set(true);
    settle(cx);
    assert!(observed.panel.get().is_none());
    cx.update(|w, cx| w.blur(cx));
    observed.delay_content.set(false);
    settle(cx);
    assert!(popup.is_open());
    assert!(observed.panel.get().is_some());
    cx.update(|w, cx| assert!(w.focused(cx).is_none()));
}

#[gpui::test]
fn default_popover_acquires_a_viewport_after_reopening_as_a_sheet(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, Some(true));
    let (cx, observed) = mount(cx, &popup);
    assert_eq!(observed.panel.get().unwrap().1, Presentation::Popover);
    assert!(cx.debug_bounds("popup-viewport").is_none());
    cx.update(|window, cx| {
        assert!(popup.close(Default::default(), None, window, cx));
        popup.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(popup.set_open(true, Default::default(), window, cx));
    });
    settle(cx);
    assert_eq!(observed.panel.get().unwrap().1, Presentation::Sheet);
    #[cfg(debug_assertions)]
    assert!(cx.debug_bounds("popup-viewport").is_some());
}

#[gpui::test]
fn auto_presentation_resolves_again_when_a_mounted_popup_reopens(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    cx.simulate_resize(size(px(560.), px(500.)));
    cx.update(|window, cx| {
        popup.configure(
            PopupOptions {
                presentation: Some(Presentation::Auto),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(!window.last_input_was_touch());
        assert!(popup.set_open(true, Default::default(), window, cx));
    });
    settle(cx);
    assert_eq!(observed.panel.get().unwrap().1, Presentation::Popover);
    assert_ne!(observed.bounds.get().bottom(), px(500.));
    assert!(cx.debug_bounds("popup-viewport").is_none());
    cx.update(|window, cx| assert!(popup.set_open(false, Default::default(), window, cx)));
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: point(px(400.), px(300.)),
            ..Default::default()
        });
    }
    cx.update(|window, cx| {
        assert!(window.last_input_was_touch());
        assert!(popup.set_open(true, Default::default(), window, cx));
    });
    settle(cx);
    assert_eq!(observed.panel.get().unwrap().1, Presentation::Sheet);
    assert_eq!(observed.bounds.get().bottom(), px(500.));
    #[cfg(debug_assertions)]
    assert_eq!(
        cx.debug_bounds("popup-viewport"),
        Some(Bounds::new(point(px(0.), px(0.)), size(px(560.), px(500.))))
    );
    cx.simulate_resize(size(px(520.), px(400.)));
    settle(cx);
    #[cfg(debug_assertions)]
    assert_eq!(
        cx.debug_bounds("popup-viewport").unwrap().size,
        size(px(520.), px(400.))
    );
    assert_eq!(observed.bounds.get().bottom(), px(400.));
    cx.update(|window, cx| {
        assert!(popup.close(Default::default(), None, window, cx));
        popup.configure(
            PopupOptions {
                presentation: Some(Presentation::Popover),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(popup.set_open(true, Default::default(), window, cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("popup-viewport").is_none());
    assert_eq!(observed.panel.get().unwrap().1, Presentation::Popover);
}

#[gpui::test]
fn fixed_sheet_presents_from_its_initial_open_with_explicit_no_modality(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, Some(true));
    let (cx, observed) = mount(cx, &popup);
    cx.simulate_resize(size(px(560.), px(500.)));
    cx.update(|window, cx| {
        popup.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                modal: Some(Modal::None),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    settle(cx);
    assert_eq!(
        observed.panel.get(),
        Some((None, Presentation::Sheet, Modal::None))
    );
    assert_eq!(observed.bounds.get().bottom(), px(500.));
    #[cfg(debug_assertions)]
    assert_eq!(
        cx.debug_bounds("popup-viewport").unwrap().size,
        size(px(560.), px(500.))
    );
    cx.simulate_click(point(px(350.), px(360.)), Default::default());
    assert!(
        !popup.is_open(),
        "the viewport must not extend the panel's hit area"
    );
}

#[gpui::test]
fn escape_dismisses_an_initially_open_popup_by_default(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, Some(true));
    let (cx, observed) = mount(cx, &popup);
    assert!(observed.panel.get().is_some());
    cx.update(|window, cx| {
        assert!(popup.set_open(
            false,
            PopupChangeOptions {
                reason: Some(ChangeReason::EscapeKey),
                event: None,
            },
            window,
            cx
        ));
    });
    settle(cx);
    assert!(!popup.is_open());
    assert!(observed.panel.get().is_none());
}

#[gpui::test]
fn a_live_popup_waits_for_late_content_before_completing_its_open(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    let changes = Rc::new(RefCell::new(Vec::new()));
    observed.delay_content.set(true);
    cx.update(|window, cx| {
        let changes = changes.clone();
        popup.configure(
            PopupOptions {
                on_open_change_complete: Some(Rc::new(move |open| changes.borrow_mut().push(open))),
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(popup.set_open(true, Default::default(), window, cx));
    });
    crate::testing::settle(cx);
    assert!(popup.is_open());
    assert!(observed.panel.get().is_none());
    assert!(changes.borrow().is_empty());
    observed.delay_content.set(false);
    cx.update(|window, _| window.refresh());
    crate::testing::settle(cx);
    assert!(observed.panel.get().is_some());
    assert_eq!(*changes.borrow(), [true]);
    cx.update(|window, cx| assert!(popup.set_open(false, Default::default(), window, cx)));
    crate::testing::settle(cx);
    assert_eq!(*changes.borrow(), [true, false]);
}

#[gpui::test]
fn sheet_exit_keeps_the_last_snap_position_inside_the_viewport(cx: &mut TestAppContext) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, observed) = mount(cx, &popup);
    cx.simulate_resize(size(px(560.), px(500.)));
    observed.keep_mounted.set(true);
    observed.track_presses.set(true);
    let duration = std::time::Duration::from_millis(200);
    cx.update(|window, cx| {
        popup.configure(
            PopupOptions {
                presentation: Some(Presentation::Sheet),
                sheet_snap_points: vec![crate::motion::SnapPoint::Px(40.)],
                exit_duration: duration,
                ..Default::default()
            },
            window,
            cx,
        );
        assert!(popup.set_open(true, Default::default(), window, cx));
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    settle(cx);
    let visible = observed.painted.get().unwrap();
    assert_eq!(visible.origin.y, px(460.));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!popup.is_open() && popup.state().mounted);
    assert_eq!(observed.painted.get(), Some(visible));
    #[cfg(debug_assertions)]
    assert!(cx.debug_bounds("popup-viewport").is_some());
    cx.simulate_click(point(px(20.), px(480.)), Default::default());
    settle(cx);
    assert_eq!(observed.presses.take(), ["down", "click"]);
    cx.executor().advance_clock(duration);
    settle(cx);
    assert!(!popup.state().mounted);
    assert!(observed.panel.get().is_some());
    assert!(observed.painted.get().is_none());
}

#[gpui::test]
fn escape_exit_passes_the_press_through_the_retained_popup(cx: &mut TestAppContext) {
    for modal in [Modal::None, Modal::Full] {
        let duration = std::time::Duration::from_millis(200);
        let popup = create_popup(POPOVER_PRESET, None, None);
        let (cx, observed) = mount(cx, &popup);
        observed.track_presses.set(true);
        cx.update(|w, cx| {
            popup.configure(
                PopupOptions {
                    modal: Some(modal),
                    exit_duration: duration,
                    ..Default::default()
                },
                w,
                cx,
            );
            assert!(popup.set_open(true, Default::default(), w, cx));
        });
        settle(cx);
        let position = observed.bounds.get().center();
        cx.simulate_click(position, Default::default());
        settle(cx);
        assert_eq!(observed.presses.take(), ["panel"]);
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!popup.is_open() && popup.state().mounted);
        assert!(observed.painted.get().unwrap().contains(&position));
        cx.simulate_click(position, Default::default());
        settle(cx);
        assert_eq!(observed.presses.take(), ["down", "click"], "{modal:?}");
        assert!(popup.state().mounted);

        cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
        settle(cx);
        cx.executor().advance_clock(duration);
        settle(cx);
        cx.simulate_click(position, Default::default());
        settle(cx);
        assert_eq!(observed.presses.take(), ["panel"]);
        assert!(popup.is_open() && popup.state().mounted);
    }
}

#[gpui::test]
fn hidden_and_fresh_content_share_enter_timing_and_release_instant_exits(cx: &mut TestAppContext) {
    for keep in [false, true] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let (cx, observed) = mount(cx, &popup);
        let completed = Rc::new(RefCell::new(Vec::new()));
        let duration = std::time::Duration::from_millis(100);
        observed.keep_mounted.set(keep);
        popup.set_enter_duration(duration);
        cx.update(|w, cx| {
            let events = completed.clone();
            popup.configure(
                PopupOptions {
                    on_open_change_complete: Some(Rc::new(move |open| {
                        events.borrow_mut().push(open)
                    })),
                    ..Default::default()
                },
                w,
                cx,
            );
            w.refresh();
        });
        settle(cx);
        assert_eq!(observed.panel.get().is_some(), keep);
        let trigger = cx.debug_bounds("a").unwrap().center();
        for n in 0..2 {
            cx.simulate_click(trigger, Default::default());
            settle(cx);
            assert!(popup.is_open() && popup.state().mounted);
            assert!(observed.panel.get().is_some());
            assert!(observed.painted.get().is_some());
            cx.executor().advance_clock(duration / 2);
            settle(cx);
            assert_eq!(completed.borrow().len(), n * 2);
            cx.executor().advance_clock(duration / 2);
            settle(cx);
            assert_eq!(completed.borrow().len(), n * 2 + 1);
            cx.simulate_click(trigger, Default::default());
            settle(cx);
            assert!(!popup.is_open() && !popup.state().mounted);
            assert!(popup.0.borrow().exit.is_none());
            assert!(observed.painted.get().is_none());
            assert_eq!(observed.panel.get().is_some(), keep);
        }
        assert_eq!(*completed.borrow(), [true, false, true, false]);
    }
}

#[gpui::test]
fn shared_backdrop_tracks_content_presence_and_dismisses_as_outside(cx: &mut TestAppContext) {
    struct BackdropPage {
        popup: PopupController,
        focus: FocusHandle,
        clicks: Rc<Cell<usize>>,
        props: PopupContentProps,
        bound: Rc<Cell<Option<bool>>>,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    }

    impl Render for BackdropPage {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.bound.set(None);
            self.bounds.set(None);
            let bound = self.bound.clone();
            let bounds = self.bounds.clone();
            let backdrop = popup_backdrop(&self.popup, &self.props, move |state| {
                bound.set(Some(state.open));
                div()
                    .size_full()
                    .child(
                        canvas(|_, _, _| (), move |rect, (), _, _| bounds.set(Some(rect)))
                            .size_full(),
                    )
                    .into_any_element()
            });
            let panel = popup_content(
                &self.popup,
                self.focus.clone(),
                self.props.clone(),
                w,
                cx,
                |_| div().size(px(70.)).debug_selector(|| "small-panel".into()),
            );
            let clicks = self.clicks.clone();
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .id("page-button")
                        .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                )
                .child(div().size(px(110.)).child(backdrop).children(panel))
        }
    }

    for modal in [Modal::Full, Modal::Pointer] {
        let popup = create_popup(POPOVER_PRESET, None, None);
        let bound = Rc::new(Cell::new(None));
        let clicks = Rc::new(Cell::new(0));
        let bounds = Rc::new(Cell::new(None));
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let duration = std::time::Duration::from_millis(120);
        let (view, cx) = cx.add_window_view(|w, cx| {
            let changes = reasons.clone();
            popup.configure(
                PopupOptions {
                    modal: Some(modal),
                    exit_duration: duration,
                    on_open_change: Some(Rc::new(move |_, details| {
                        changes.borrow_mut().push(details.reason)
                    })),
                    ..Default::default()
                },
                w,
                cx,
            );
            BackdropPage {
                popup: popup.clone(),
                focus: cx.focus_handle(),
                clicks: clicks.clone(),
                props: Default::default(),
                bound: bound.clone(),
                bounds: bounds.clone(),
            }
        });
        cx.simulate_accessibility_activation();
        settle(cx);
        assert_eq!(bound.get(), None);
        assert!(bounds.get().is_none());
        view.update(cx, |page, cx| {
            page.props.keep_mounted = true;
            cx.notify();
        });
        settle(cx);
        assert_eq!(bound.get(), Some(false));
        assert!(bounds.get().is_none());
        cx.update(|w, cx| {
            drop(popup.open(
                PopupOpenOptions {
                    anchor: Some(
                        crate::platform::VirtualAnchor::Point(point(px(230.), px(180.))).into(),
                    ),
                    ..Default::default()
                },
                w,
                cx,
            ));
        });
        settle(cx);
        let viewport = cx.update(|w, _| Bounds::new(point(px(0.), px(0.)), w.viewport_size()));
        assert_eq!(
            hidden_surface_count(cx),
            1,
            "only the open backdrop is decorative"
        );
        assert_eq!(bound.get(), Some(true));
        assert_eq!(bounds.get(), Some(viewport));
        let panel = cx.debug_bounds("small-panel").unwrap().center();
        cx.simulate_click(panel, Default::default());
        assert!(popup.is_open());
        cx.simulate_click(point(px(20.), px(20.)), Default::default());
        settle(cx);
        assert_eq!(
            *reasons.borrow(),
            [ChangeReason::Imperative, ChangeReason::OutsidePress]
        );
        assert!(!popup.is_open() && popup.state().mounted);
        assert_eq!(
            hidden_surface_count(cx),
            2,
            "both surfaces are hidden on exit"
        );
        assert_eq!(bound.get(), Some(false));
        assert_eq!(bounds.get(), Some(viewport));
        assert_eq!(clicks.get(), 0, "the modal must shield the page");
        let outside = point(px(20.), px(20.));
        cx.simulate_click(outside, Default::default());
        assert_eq!(clicks.get(), 0, "repeated backdrop press reached the page");
        cx.simulate_click(panel, Default::default());
        assert_eq!(clicks.get(), 1, "the area under the old panel is usable");
        cx.executor().advance_clock(duration);
        settle(cx);
        assert!(!popup.state().mounted);
        assert_eq!(bound.get(), Some(false));
        assert!(bounds.get().is_none());
        cx.simulate_click(outside, Default::default());
        assert_eq!(clicks.get(), 2);
        cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
        settle(cx);
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(!popup.is_open() && popup.state().mounted);
        cx.simulate_click(outside, Default::default());
        assert_eq!(clicks.get(), 3, "Escape should allow a page click");
        cx.executor().advance_clock(duration);
        settle(cx);
        view.update(cx, |page, cx| {
            page.props.keep_mounted = false;
            cx.notify();
        });
        settle(cx);
        assert_eq!(bound.get(), None);
    }
}

#[gpui::test]
fn popup_content_tracks_input_only_for_opted_in_presets(cx: &mut TestAppContext) {
    for modality in [false, true] {
        let popup = create_popup(
            PopupPreset {
                modality,
                ..POPOVER_PRESET
            },
            None,
            None,
        );
        let (cx, seen) = mount(cx, &popup);
        let a = cx.debug_bounds("a").unwrap().center();
        let b = cx.debug_bounds("b").unwrap().center();
        cx.simulate_click(a, Default::default());
        settle(cx);
        assert!(seen.panel.get().is_some());
        assert_eq!(seen.modality.get(), modality.then_some("pointer"));
        cx.simulate_click(b, Default::default());
        settle(cx);
        assert_eq!(popup.state().trigger.as_deref(), Some("b"));
        assert!(popup.is_open());
        cx.update(|window, cx| {
            popup
                .0
                .borrow()
                .trigger_focus
                .clone()
                .unwrap()
                .focus(window, cx)
        });
        cx.simulate_keystrokes("ctrl-f2");
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("pointer"));
        cx.simulate_keystrokes("f2");
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("keyboard"));

        let center = seen.bounds.get().center();
        for x in [0., 2.] {
            cx.simulate_mouse_move(center + point(px(x), px(0.)), None, Default::default());
            settle(cx);
            assert_eq!(seen.modality.get(), modality.then_some("keyboard"));
        }
        cx.simulate_mouse_move(center + point(px(5.), px(0.)), None, Default::default());
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("pointer"));
        cx.update(|window, cx| {
            popup
                .0
                .borrow()
                .content_focus
                .clone()
                .unwrap()
                .focus(window, cx)
        });
        cx.simulate_keystrokes("f2");
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("keyboard"));
        cx.simulate_click(center, Default::default());
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("pointer"));

        seen.keep_mounted.set(true);
        cx.update(|w, cx| assert!(popup.set_open(false, Default::default(), w, cx)));
        settle(cx);
        assert_eq!(seen.modality.get(), None);
        cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
        settle(cx);
        assert_eq!(seen.modality.get(), modality.then_some("keyboard"));
    }
}

#[gpui::test]
fn popup_input_tracks_pointer_over_an_occluding_action(cx: &mut TestAppContext) {
    let popup = create_popup(
        PopupPreset {
            modality: true,
            ..POPOVER_PRESET
        },
        None,
        None,
    );
    let (cx, seen) = mount(cx, &popup);
    seen.track_presses.set(true);
    seen.occluding_action.set(true);
    cx.update(|w, cx| assert!(popup.set_open(true, Default::default(), w, cx)));
    settle(cx);
    let center = seen.bounds.get().center();
    assert_eq!(seen.modality.get(), Some("keyboard"));
    cx.simulate_mouse_move(center, None, Default::default());
    cx.simulate_mouse_move(center + point(px(5.), px(0.)), None, Default::default());
    settle(cx);
    assert_eq!(seen.modality.get(), Some("pointer"));
    let focus = popup.0.borrow().content_focus.clone().unwrap();
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_keystrokes("f2");
    settle(cx);
    assert_eq!(seen.modality.get(), Some("keyboard"));
    cx.simulate_click(center + point(px(5.), px(0.)), Default::default());
    settle(cx);
    assert_eq!(seen.modality.get(), Some("pointer"));
    assert_eq!(seen.presses.borrow().as_slice(), ["panel"]);
}

#[gpui::test]
fn only_a_press_keeps_a_shared_popup_open_when_another_trigger_takes_focus(
    cx: &mut TestAppContext,
) {
    let popup = create_popup(POPOVER_PRESET, None, None);
    let (cx, _) = mount(cx, &popup);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    cx.update(|window, cx| {
        popup.configure(
            PopupOptions {
                on_open_change: Some(Rc::new(move |open, details| {
                    log.borrow_mut().push((open, details.reason))
                })),
                ..Default::default()
            },
            window,
            cx,
        );
    });
    let start = cx.debug_bounds("a").unwrap().center();
    cx.simulate_click(start, Default::default());
    settle(cx);
    let first = popup.0.borrow().trigger_focus.clone().unwrap();
    let second = cx.debug_bounds("b").unwrap().center();
    cx.simulate_mouse_down(second, gpui::MouseButton::Left, Default::default());
    settle(cx);
    assert!(popup.is_open());
    cx.simulate_mouse_up(second, gpui::MouseButton::Left, Default::default());
    settle(cx);
    assert_eq!(popup.get_payload(), Some(2));
    assert_eq!(*changes.borrow(), [(true, ChangeReason::TriggerPress)]);
    let content = popup.0.borrow().content_focus.clone().unwrap();
    cx.update(|window, cx| content.focus(window, cx));
    settle(cx);
    cx.update(|window, cx| first.focus(window, cx));
    settle(cx);
    assert!(!popup.is_open());
    assert_eq!(
        changes.borrow().last(),
        Some(&(false, ChangeReason::FocusOut))
    );
}
