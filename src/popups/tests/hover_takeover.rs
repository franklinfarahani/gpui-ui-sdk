use super::*;
use gpui::{Entity, FocusHandle, prelude::*, px};
use std::time::Duration;

const OPEN_DELAY: Duration = Duration::from_millis(12);
const CLOSE_DELAY: Duration = Duration::from_secs(2);

struct HoverPopup {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
    name: &'static str,
    child: Option<Entity<Self>>,
}

impl Render for HoverPopup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name;
        let trigger = popup_trigger(
            &self.popup,
            name.into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps::default(),
            window,
            cx,
            move |_| {
                div()
                    .debug_selector(move || format!("{name}-trigger"))
                    .w(px(80.))
                    .h(px(32.))
                    .child(name)
            },
        );
        let child = self.child.clone();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps::default(),
            window,
            cx,
            move |_| {
                div()
                    .debug_selector(move || format!("{name}-content"))
                    .w(px(128.))
                    .h(px(68.))
                    .p_3()
                    .child(name)
                    .children(child.clone())
            },
        );
        div().child(trigger).children(content)
    }
}

struct HoverRow {
    outer: Entity<HoverPopup>,
    peer: Entity<HoverPopup>,
}

impl Render for HoverRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_6()
            .flex()
            .gap(px(104.))
            .child(self.outer.clone())
            .child(self.peer.clone())
    }
}

#[gpui::test]
fn peer_hover_takes_over_an_open_popover_and_its_nested_hover(cx: &mut TestAppContext) {
    let outer = create_popup(POPOVER_PRESET, None, None);
    let nested = create_popup(POPOVER_PRESET, None, None);
    let peer = create_popup(POPOVER_PRESET, None, None);
    let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let mut make = |name, popup: &PopupController, child| {
            let changes = changes.clone();
            popup.configure(
                PopupOptions {
                    open_on_hover: true,
                    delay: Some(OPEN_DELAY),
                    close_delay: Some(CLOSE_DELAY),
                    on_open_change: Some(Rc::new(move |open, details| {
                        changes.borrow_mut().push((name, open, details.reason));
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            cx.new(|cx| HoverPopup {
                popup: popup.clone(),
                trigger: cx.focus_handle().tab_stop(true),
                content: cx.focus_handle(),
                name,
                child,
            })
        };
        let child = make("nested", &nested, None);
        HoverRow {
            outer: make("outer", &outer, Some(child)),
            peer: make("peer", &peer, None),
        }
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);
    assert!(!outer.is_open() && !nested.is_open() && !peer.is_open());
    let hover = |name, cx: &mut gpui::VisualTestContext| {
        let target = cx.debug_bounds(name).unwrap().center();
        cx.simulate_mouse_move(target, None, Default::default());
        // Advance only two frame intervals, far less than the configured close delay.
        crate::testing::settle(cx);
    };

    hover("outer-trigger", cx);
    assert!(outer.is_open() && !nested.is_open() && !peer.is_open());
    assert!(cx.debug_bounds("outer-content").is_some());

    hover("nested-trigger", cx);
    assert!(outer.is_open() && nested.is_open() && !peer.is_open());
    assert!(cx.debug_bounds("nested-content").is_some());

    hover("peer-trigger", cx);
    assert!(!outer.is_open() && !nested.is_open() && peer.is_open());
    assert!(cx.debug_bounds("peer-content").is_some());
    assert!(cx.debug_bounds("outer-content").is_none());
    assert!(cx.debug_bounds("nested-content").is_none());
    for (name, expected) in [
        ("outer", &[true, false][..]),
        ("nested", &[true, false][..]),
        ("peer", &[true][..]),
    ] {
        assert_eq!(
            changes
                .borrow()
                .iter()
                .filter_map(|&(owner, open, reason)| { (owner == name).then_some((open, reason)) })
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|&open| (open, ChangeReason::TriggerHover))
                .collect::<Vec<_>>(),
            "{name}",
        );
    }
}
