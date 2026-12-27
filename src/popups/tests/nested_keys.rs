use super::*;
use gpui::{FocusHandle, IntoElement, prelude::*, px};
use std::cell::RefCell;

struct KeyPanel {
    popup: PopupController,
    panel: FocusHandle,
    first: FocusHandle,
    last: FocusHandle,
    child: Option<gpui::Entity<Self>>,
}

impl Render for KeyPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (first, last, child) = (self.first.clone(), self.last.clone(), self.child.clone());
        let content = popup_content(
            &self.popup,
            self.panel.clone(),
            PopupContentProps::default(),
            window,
            cx,
            move |_| {
                div()
                    .flex()
                    .flex_col()
                    .w(px(180.))
                    .child(div().id("first").track_focus(&first).child("First"))
                    .child(div().id("last").track_focus(&last).child("Last"))
                    .children(child.clone())
            },
        );
        div().children(content)
    }
}

#[gpui::test]
fn nested_shared_popups_own_their_tab_and_escape_keys(cx: &mut TestAppContext) {
    let outer = create_popup(DIALOG_PRESET, None, None);
    let inner = create_popup(DIALOG_PRESET, None, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let child = cx.new(|cx| KeyPanel {
            popup: inner.clone(),
            panel: cx.focus_handle(),
            first: cx.focus_handle().tab_stop(true),
            last: cx.focus_handle().tab_stop(true),
            child: None,
        });
        KeyPanel {
            popup: outer.clone(),
            panel: cx.focus_handle(),
            first: cx.focus_handle().tab_stop(true),
            last: cx.focus_handle().tab_stop(true),
            child: Some(child),
        }
    });
    let (outer_first, outer_last, inner_view) = view.read_with(cx, |view, _| {
        (
            view.first.clone(),
            view.last.clone(),
            view.child.clone().unwrap(),
        )
    });
    let (inner_first, inner_last) =
        inner_view.read_with(cx, |view, _| (view.first.clone(), view.last.clone()));

    let closes = Rc::new(RefCell::new(Vec::new()));
    cx.update(|window, cx| {
        for (name, popup) in [("outer", &outer), ("inner", &inner)] {
            let closes = closes.clone();
            popup.configure(
                PopupOptions {
                    on_open_change: Some(Rc::new(move |open, details| {
                        if !open {
                            closes.borrow_mut().push((name, details.reason));
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
        }
        assert!(outer.set_open(true, PopupChangeOptions::default(), window, cx));
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(outer_first.is_rendered(window));
        outer_first.focus(window, cx);
    });
    cx.simulate_keystrokes("tab");
    cx.update(|window, _| assert!(outer_last.is_focused(window)));

    cx.update(|window, cx| {
        assert!(inner.set_open(true, PopupChangeOptions::default(), window, cx));
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| inner_first.focus(window, cx));
    cx.simulate_keystrokes("tab");
    cx.update(|window, _| assert!(inner_last.is_focused(window)));
    cx.simulate_keystrokes("tab");
    cx.update(|window, _| assert!(inner_first.is_focused(window)));
    assert!(outer.is_open() && inner.is_open());

    cx.simulate_keystrokes("escape");
    assert_eq!(*closes.borrow(), [("inner", ChangeReason::EscapeKey)]);
    assert!(outer.is_open() && !inner.is_open());
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(outer_first.is_rendered(window));
        outer_first.focus(window, cx);
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(
        *closes.borrow(),
        [
            ("inner", ChangeReason::EscapeKey),
            ("outer", ChangeReason::EscapeKey)
        ]
    );
    assert!(!outer.is_open());
}
