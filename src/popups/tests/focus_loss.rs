use super::*;
use gpui::{FocusHandle, prelude::*, px};

struct FocusLossPage {
    popup: PopupController,
    content: FocusHandle,
    removing: FocusHandle,
    remaining: FocusHandle,
    outside: FocusHandle,
    show_child: bool,
}

impl Render for FocusLossPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let removing = self.show_child.then(|| self.removing.clone());
        let remaining = self.remaining.clone();
        div()
            .child(div().id("outside").track_focus(&self.outside))
            .children(popup_content_with_options(
                &self.popup,
                self.content.clone(),
                PopupContentProps::default(),
                true,
                window,
                cx,
                move |_| {
                    div()
                        .w(px(160.))
                        .h(px(100.))
                        .children(removing.as_ref().map(|focus| {
                            div().id("removable").track_focus(focus).child("Remove me")
                        }))
                        .child(
                            div()
                                .id("remaining")
                                .track_focus(&remaining)
                                .child("Keep me"),
                        )
                },
            ))
    }
}

#[gpui::test]
fn removing_a_focused_child_recovers_focus_in_trapped_and_nonmodal_popovers(
    cx: &mut TestAppContext,
) {
    for (modal, transfer) in [
        (Modal::None, false),
        (Modal::TrapFocus, false),
        (Modal::None, true),
    ] {
        let popup = create_popup(POPOVER_PRESET, None, Some(true));
        let reasons = Rc::new(std::cell::RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let reasons = reasons.clone();
            popup.configure(
                PopupOptions {
                    modal: Some(modal),
                    on_open_change: Some(Rc::new(move |_, details| {
                        reasons.borrow_mut().push(details.reason);
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            FocusLossPage {
                popup: popup.clone(),
                content: cx.focus_handle(),
                removing: cx.focus_handle().tab_stop(true),
                remaining: cx.focus_handle().tab_stop(true),
                outside: cx.focus_handle(),
                show_child: true,
            }
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        cx.update(|window, cx| view.read(cx).removing.clone().focus(window, cx));
        crate::testing::settle(cx);
        assert!(popup.state().mounted && popup.is_open());
        cx.update(|window, cx| {
            let page = view.read(cx);
            assert!(page.removing.is_rendered(window));
            assert!(page.removing.is_focused(window));
            assert!(page.content.contains_focused(window, cx));
        });

        cx.update(|window, cx| {
            view.update(cx, |page, cx| {
                page.show_child = false;
                if transfer {
                    page.outside.focus(window, cx);
                }
                cx.notify();
            })
        });
        crate::testing::settle(cx);
        if transfer {
            assert!(!popup.is_open());
            assert!(cx.update(|w, cx| view.read(cx).outside.is_focused(w)));
            assert_eq!(*reasons.borrow(), [ChangeReason::FocusOut]);
            continue;
        }
        assert!(popup.is_open() && popup.state().mounted, "{modal:?}");
        cx.update(|window, cx| {
            let page = view.read(cx);
            assert!(!page.removing.is_rendered(window));
            assert!(page.content.is_rendered(window));
            assert!(page.remaining.is_focused(window));
        });
        assert!(reasons.borrow().is_empty());
    }
}
