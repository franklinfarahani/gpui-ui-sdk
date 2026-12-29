use super::*;
use gpui::{
    Bounds, Context, Entity, Modifiers, Point, Render, Role, TestAppContext, VisualTestContext,
    canvas, div, point, prelude::*, px,
};
use std::cell::Cell;

struct Page {
    card: HoverCard<u32>,
    options: HoverCardOptions<u32>,
    trigger: FocusHandle,
    content: FocusHandle,
    inside: FocusHandle,
    before: FocusHandle,
    id: &'static str,
    width: Pixels,
    child: Option<Entity<Page>>,
    panel: Rc<Cell<Bounds<Pixels>>>,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    payload: Rc<Cell<Option<u32>>>,
    visits: Rc<Cell<usize>>,
}

impl Page {
    fn new(
        id: &'static str,
        options: HoverCardOptions<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            card: HoverCard::new(options.clone(), window, cx),
            options,
            trigger: cx.focus_handle().tab_index(1).tab_stop(true),
            content: cx.focus_handle(),
            inside: cx.focus_handle().tab_stop(true),
            before: cx.focus_handle().tab_index(0).tab_stop(true),
            id,
            width: px(80.),
            child: None,
            panel: Rc::default(),
            trigger_bounds: Rc::default(),
            payload: Rc::default(),
            visits: Rc::default(),
        }
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.card.configure(self.options.clone(), window, cx);
        let measured = self.trigger_bounds.clone();
        let visits = self.visits.clone();
        let trigger = HoverCardTrigger::bind(
            Some(&self.card),
            self.id.into(),
            self.trigger.clone(),
            None,
            HoverCardTriggerProps {
                payload: Some(1),
                controller: None,
            },
            window,
            cx,
            |_| {
                div()
                    .id(self.id)
                    .role(Role::Link)
                    .relative()
                    .w(self.width)
                    .h(px(40.))
                    .aria_label("Profile")
                    .on_click(move |_, _, _| visits.set(visits.get() + 1))
                    .children(self.child.clone())
                    .child(
                        canvas(move |bounds, _, _| measured.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .inset_0(),
                    )
            },
        );
        let measure = self.panel.clone();
        let inside = self.inside.clone();
        let observed = self.payload.clone();
        let content = HoverCardContent::bind(
            &self.card,
            self.content.clone(),
            HoverCardContentProps::default(),
            window,
            cx,
            move |state| {
                observed.set(state.payload);
                let measure = measure.clone();
                div()
                    .relative()
                    .size(px(100.))
                    .child(
                        div()
                            .id("profile-link")
                            .role(Role::Link)
                            .track_focus(&inside)
                            .child("Visit profile"),
                    )
                    .child(
                        canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                            .absolute()
                            .inset_0(),
                    )
            },
        );
        div()
            .w(self.width)
            .h(px(40.))
            .child(
                div()
                    .id("before-card")
                    .track_focus(&self.before)
                    .on_key_down(|event, w, cx| {
                        if event.keystroke.key == "tab" {
                            w.focus_next(cx);
                            cx.stop_propagation();
                        }
                    }),
            )
            .child(trigger)
            .children(content)
    }
}

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.run_until_parked();
}

#[gpui::test]
fn disabling_hover_card_preview_keeps_the_authored_link_operable(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        Page::new(
            "profile",
            HoverCardOptions {
                delay: Some(Duration::ZERO),
                disabled: true,
                ..Default::default()
            },
            window,
            cx,
        )
    });
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger_bounds.get().center());
    pointer(cx, trigger);
    cx.simulate_click(trigger, Modifiers::default());
    redraw(cx);
    assert!(!is_open(&view, cx));
    view.read_with(cx, |page, _| assert_eq!(page.visits.get(), 1));
}

fn pointer(cx: &mut VisualTestContext, point: Point<Pixels>) {
    cx.simulate_mouse_move(point, None, Modifiers::default());
    redraw(cx);
}

fn is_open(page: &Entity<Page>, cx: &mut VisualTestContext) -> bool {
    page.read_with(cx, |page, _| page.card.api().is_open())
}

#[gpui::test]
fn hover_card_opens_after_delay_and_stays_open_in_content(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (card, cx) =
        cx.add_window_view(|window, cx| Page::new("trigger", Default::default(), window, cx));
    redraw(cx);
    let trigger = card.read_with(cx, |card, _| card.trigger_bounds.get().center());
    pointer(cx, trigger);
    clock.advance_clock(Duration::from_millis(599));
    redraw(cx);
    assert!(!is_open(&card, cx));
    clock.advance_clock(Duration::from_millis(1));
    redraw(cx);
    assert!(is_open(&card, cx));
    let panel = card.read_with(cx, |card, _| card.panel.get().center());
    pointer(cx, panel);
    clock.advance_clock(Duration::from_secs(1));
    redraw(cx);
    assert!(is_open(&card, cx));
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(!is_open(&card, cx));
}

#[gpui::test]
fn keyboard_can_tab_into_hover_card_and_escape_back_to_trigger(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (card, cx) =
        cx.add_window_view(|window, cx| Page::new("trigger", Default::default(), window, cx));
    cx.simulate_accessibility_activation();
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    cx.update(|w, cx| card.read(cx).before.clone().focus(w, cx));
    cx.simulate_keystrokes("tab");
    clock.advance_clock(Duration::from_millis(600));
    redraw(cx);
    assert!(is_open(&card, cx));
    cx.update(|w, cx| assert!(card.read(cx).trigger.is_focused(w)));
    cx.simulate_keystrokes("tab");
    redraw(cx);
    cx.update(|w, cx| assert!(card.read(cx).content.contains_focused(w, cx)));
    cx.simulate_keystrokes("escape");
    redraw(cx);
    cx.update(|w, cx| {
        let card = card.read(cx);
        assert!(!card.card.api().is_open());
        assert!(card.trigger.is_focused(w));
    });
    clock.advance_clock(Duration::from_millis(600));
    redraw(cx);
    assert!(!is_open(&card, cx));
}

#[gpui::test]
fn nested_hover_card_restores_outer_after_inner_close_delay(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (outer, cx) = cx.add_window_view(|w, cx| {
        let options = HoverCardOptions {
            delay: Some(Duration::ZERO),
            ..Default::default()
        };
        let child = cx.new(|cx| Page::new("inner", options.clone(), w, cx));
        let mut outer = Page::new("outer", options, w, cx);
        outer.width = px(260.);
        outer.child = Some(child);
        outer
    });
    pointer(cx, point(px(400.), px(300.)));
    clock.advance_clock(Duration::from_millis(300));
    redraw(cx);
    let (outer_bounds, inner) = outer.read_with(cx, |view, _| {
        (view.trigger_bounds.get(), view.child.clone().unwrap())
    });
    let outer_point = point(outer_bounds.right() - px(8.), outer_bounds.center().y);
    let inner_point = inner.read_with(cx, |view, _| view.trigger_bounds.get().center());
    pointer(cx, outer_point);
    assert!(is_open(&outer, cx));
    pointer(cx, inner_point);
    assert!(is_open(&inner, cx));
    assert!(!is_open(&outer, cx));
    pointer(cx, outer_point);
    clock.advance_clock(Duration::from_millis(299));
    redraw(cx);
    assert!(!is_open(&outer, cx));
    clock.advance_clock(Duration::from_millis(1));
    redraw(cx);
    assert!(is_open(&outer, cx));
}

#[gpui::test]
fn unmounted_hover_card_drops_its_pending_open(cx: &mut TestAppContext) {
    struct Host(Option<Entity<Page>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.0.clone())
        }
    }

    let clock = cx.background_executor.clone();
    let (host, cx) = cx.add_window_view(|window, cx| {
        Host(Some(cx.new(|cx| {
            Page::new("pending", Default::default(), window, cx)
        })))
    });
    redraw(cx);
    let card = host.read_with(cx, |host, _| host.0.clone().unwrap());
    let trigger = card.read_with(cx, |card, _| card.trigger_bounds.get().center());
    pointer(cx, trigger);
    host.update(cx, |host, cx| {
        host.0 = None;
        cx.notify();
    });
    redraw(cx);
    clock.advance_clock(Duration::from_secs(1));
    redraw(cx);
    assert!(!is_open(&card, cx));
}

#[gpui::test]
fn replaced_hover_card_trigger_leaves_its_delayed_open_with_the_old_registration(
    cx: &mut TestAppContext,
) {
    let executor = cx.executor();
    let (view, cx) = cx.add_window_view(|window, cx| {
        Page::new(
            "old-profile",
            HoverCardOptions {
                delay: Some(Duration::from_millis(100)),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    redraw(cx);
    let trigger = view.read_with(cx, |page, _| page.trigger_bounds.get().center());
    pointer(cx, trigger);
    executor.advance_clock(Duration::from_millis(40));
    view.update(cx, |page, cx| {
        page.id = "new-profile";
        cx.notify();
    });
    redraw(cx);
    executor.advance_clock(Duration::from_millis(61));
    redraw(cx);
    assert!(!is_open(&view, cx));

    pointer(cx, point(px(250.), px(100.)));
    pointer(cx, trigger);
    executor.advance_clock(Duration::from_millis(99));
    redraw(cx);
    assert!(!is_open(&view, cx));
    executor.advance_clock(Duration::from_millis(1));
    redraw(cx);
    assert!(is_open(&view, cx));
    view.read_with(cx, |page, _| {
        assert_eq!(
            page.card.popup.state().trigger.as_deref(),
            Some("new-profile")
        );
    });
}

#[gpui::test]
fn disabling_hovered_card_defers_close_until_pointer_leaves(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (card, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            "trigger",
            HoverCardOptions {
                delay: Some(Duration::ZERO),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    redraw(cx);
    let trigger = card.read_with(cx, |card, _| card.trigger_bounds.get().center());
    pointer(cx, trigger);
    assert!(is_open(&card, cx));
    card.update(cx, |card, cx| {
        card.options.disabled = true;
        cx.notify();
    });
    redraw(cx);
    clock.advance_clock(Duration::from_millis(300));
    redraw(cx);
    assert!(is_open(&card, cx));
    pointer(cx, point(px(200.), px(250.)));
    clock.advance_clock(Duration::from_millis(299));
    redraw(cx);
    assert!(is_open(&card, cx));
    clock.advance_clock(Duration::from_millis(1));
    redraw(cx);
    assert!(!is_open(&card, cx));
}

#[gpui::test]
fn hover_card_open_veto_leaves_content_unmounted(cx: &mut TestAppContext) {
    let (card, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            "trigger",
            HoverCardOptions {
                on_open_change: Some(Rc::new(|_, details| {
                    assert_eq!(details.reason, HoverCardOpenChangeReason::Imperative);
                    details.cancel();
                })),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    let api = card.read_with(cx, |card, _| card.card.api().clone());
    cx.update(|w, cx| {
        drop(api.open(Default::default(), w, cx));
        assert!(!api.is_open());
    });
    redraw(cx);
    assert_eq!(
        card.read_with(cx, |card, _| card.panel.get()),
        Bounds::default()
    );
}

#[gpui::test]
fn hover_controller_replaces_and_retains_payload(cx: &mut TestAppContext) {
    let (card, cx) = cx.add_window_view(|w, cx| Page::new("trigger", Default::default(), w, cx));
    let api = card.read_with(cx, |card, _| card.card.api().clone());
    cx.update(|w, cx| {
        drop(api.open(
            crate::popups::PopupOpenOptions {
                payload: Some(1),
                ..Default::default()
            },
            w,
            cx,
        ));
        assert_eq!(api.get_payload(), Some(1));
        drop(api.open(
            crate::popups::PopupOpenOptions {
                payload: Some(2),
                ..Default::default()
            },
            w,
            cx,
        ));
    });
    redraw(cx);
    assert_eq!(card.read_with(cx, |card, _| card.payload.get()), Some(2));
    cx.simulate_keystrokes("escape");
    redraw(cx);
    assert!(!api.is_open());
    assert_eq!(api.get_payload(), Some(2));
}

#[gpui::test]
fn hover_card_link_has_open_state_without_popup_accessibility(cx: &mut TestAppContext) {
    let (card, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            "trigger",
            HoverCardOptions {
                default_open: true,
                ..Default::default()
            },
            w,
            cx,
        )
    });
    cx.simulate_accessibility_activation();
    redraw(cx);
    assert!(is_open(&card, cx));
    let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let link = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .find(|node| node["aria"]["label"] == "Profile")
        .unwrap();
    assert_eq!(link["aria"]["role"], "Link");
    assert!(link["aria"]["expanded"].is_null());
    assert!(link["aria"]["hasPopup"].is_null());
}

#[gpui::test]
fn closed_hover_card_content_obeys_keep_mounted(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|w, cx| Page::new("trigger", Default::default(), w, cx));
    cx.update(|w, cx| {
        let card = HoverCard::<()>::new(Default::default(), w, cx);
        let focus = cx.focus_handle();
        assert!(
            HoverCardContent::bind(&card, focus.clone(), Default::default(), w, cx, |_| div())
                .is_none()
        );
        assert!(
            HoverCardContent::bind(
                &card,
                focus,
                HoverCardContentProps {
                    keep_mounted: true,
                    ..Default::default()
                },
                w,
                cx,
                |state| {
                    assert!(!state.open);
                    div()
                },
            )
            .is_some()
        );
    });
}

#[gpui::test]
fn hover_card_reports_each_trigger_payload_without_reopening(cx: &mut TestAppContext) {
    use std::cell::RefCell;

    struct Links {
        card: HoverCard<&'static str>,
        left: FocusHandle,
        right: FocusHandle,
        measured: Rc<Cell<[Bounds<Pixels>; 2]>>,
    }
    impl Render for Links {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut row = div().flex().gap(px(12.));
            for (index, (name, focus)) in
                [("Ada", self.left.clone()), ("Grace", self.right.clone())]
                    .into_iter()
                    .enumerate()
            {
                let measured = self.measured.clone();
                let trigger = HoverCardTrigger::bind(
                    None,
                    name.into(),
                    focus,
                    None,
                    HoverCardTriggerProps {
                        payload: Some(name),
                        controller: Some(self.card.api().clone()),
                    },
                    w,
                    cx,
                    |_| {
                        div()
                            .relative()
                            .size(px(40.))
                            .id(name)
                            .role(Role::Link)
                            .child(name)
                            .child(
                                canvas(
                                    move |bounds, _, _| {
                                        let mut current = measured.get();
                                        current[index] = bounds;
                                        measured.set(current);
                                    },
                                    |_, (), _, _| {},
                                )
                                .absolute()
                                .inset_0(),
                            )
                    },
                );
                row = row.child(trigger);
            }
            row
        }
    }

    let changes = Rc::new(RefCell::new(Vec::new()));
    let seen = changes.clone();
    let opened = Rc::new(Cell::new(0));
    let count = opened.clone();
    let (links, cx) = cx.add_window_view(|w, cx| Links {
        card: HoverCard::new(
            HoverCardOptions {
                delay: Some(Duration::from_millis(500)),
                on_open_change: Some(Rc::new(move |open, _| {
                    if open {
                        count.set(count.get() + 1);
                    }
                })),
                on_payload_change: Some(Rc::new(move |payload, details| {
                    assert_eq!(details.reason, HoverCardPayloadChangeReason::TriggerHover);
                    seen.borrow_mut().push(payload.copied());
                })),
                ..Default::default()
            },
            w,
            cx,
        ),
        left: cx.focus_handle(),
        right: cx.focus_handle(),
        measured: Rc::default(),
    });
    redraw(cx);
    let bounds = links.read_with(cx, |links, _| links.measured.get());
    pointer(cx, bounds[0].center());
    assert_eq!(opened.get(), 0);
    cx.executor().advance_clock(Duration::from_millis(500));
    redraw(cx);
    assert_eq!(*changes.borrow(), [Some("Ada")]);
    pointer(cx, bounds[1].center());
    assert_eq!(*changes.borrow(), [Some("Ada"), Some("Grace")]);
    assert_eq!(opened.get(), 1);
}

#[gpui::test]
fn disabling_while_keyboard_focus_waits_cancels_hover_card_open(cx: &mut TestAppContext) {
    let clock = cx.background_executor.clone();
    let (card, cx) = cx.add_window_view(|w, cx| {
        Page::new(
            "trigger",
            HoverCardOptions {
                delay: Some(Duration::from_millis(200)),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    cx.update(|w, _| w.activate_window());
    redraw(cx);
    cx.update(|w, cx| card.read(cx).before.clone().focus(w, cx));
    cx.simulate_keystrokes("tab");
    redraw(cx);
    cx.update(|w, cx| assert!(card.read(cx).trigger.is_focused(w)));
    card.update(cx, |card, cx| {
        card.options.disabled = true;
        cx.notify();
    });
    redraw(cx);
    clock.advance_clock(Duration::from_millis(300));
    redraw(cx);
    assert!(!is_open(&card, cx));
}
