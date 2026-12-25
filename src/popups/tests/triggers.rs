use super::*;
use crate::platform::{BindLayerOptions, bind_layer};
use gpui::{Bounds, FocusHandle, MouseButton, Pixels, Role, canvas, point, prelude::*, px};
use std::cell::Cell;

struct Page {
    popup: PopupController,
    before: FocusHandle,
    trigger: FocusHandle,
    content: FocusHandle,
    inside: FocusHandle,
    after: FocusHandle,
    panel: Rc<Cell<Bounds<Pixels>>>,
    beneath: Rc<Cell<usize>>,
}

impl Page {
    fn new(popup: PopupController, cx: &mut Context<Self>) -> Self {
        Self {
            popup,
            before: cx.focus_handle().tab_index(0).tab_stop(true),
            trigger: cx.focus_handle().tab_index(1).tab_stop(true),
            content: cx.focus_handle(),
            inside: cx.focus_handle().tab_stop(true),
            after: cx.focus_handle().tab_index(2).tab_stop(true),
            panel: Rc::default(),
            beneath: Rc::default(),
        }
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let beneath = self.beneath.clone();
        let trigger = popup_trigger(
            &self.popup,
            "trigger".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Projects".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| {
                div()
                    .id("project-link")
                    .role(Role::Link)
                    .w(px(80.))
                    .h(px(32.))
                    .child("Projects")
            },
        );
        let panel = self.panel.clone();
        let inside = self.inside.clone();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            move |_| {
                let panel = panel.clone();
                div()
                    .relative()
                    .size(px(100.))
                    .child(div().id("inside").track_focus(&inside).child("Inside"))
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
                BindLayerOptions::new(move |_, _, _| {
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
            .child(div().id("after").track_focus(&self.after))
            .children(content)
    }
}

fn redraw(cx: &mut gpui::VisualTestContext) {
    cx.run_until_parked();
    cx.update(|w, cx| w.draw(cx).clear(cx));
    cx.run_until_parked();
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
