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
    presses: RefCell<Vec<&'static str>>,
    expanded: [Cell<bool>; 2],
    panel: Cell<Option<Panel>>,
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
                                    .occlude()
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
