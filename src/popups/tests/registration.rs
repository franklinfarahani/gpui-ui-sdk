use super::*;
use futures_util::FutureExt;
use gpui::{prelude::*, px};

struct RegisteredPanel {
    controller: PopupController,
    panel: FocusHandle,
    child: FocusHandle,
    show: bool,
}

impl Render for RegisteredPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let child = self.child.clone();
        div().children(
            self.show
                .then(|| {
                    popup_content(
                        &self.controller,
                        self.panel.clone(),
                        PopupContentProps::default(),
                        window,
                        cx,
                        move |_| {
                            div().size(px(120.)).child(
                                div()
                                    .id("registered-popup-field")
                                    .debug_selector(|| "registered-popup-field".into())
                                    .track_focus(&child)
                                    .child("Field"),
                            )
                        },
                    )
                })
                .flatten(),
        )
    }
}

#[gpui::test]
fn focused_descendant_belongs_to_popup_only_while_content_is_registered(cx: &mut TestAppContext) {
    let controller = create_popup(POPOVER_PRESET, None, Some(true));
    let (host, cx) = cx.add_window_view(|_, cx| RegisteredPanel {
        controller: controller.clone(),
        panel: cx.focus_handle(),
        child: cx.focus_handle(),
        show: true,
    });
    cx.update(|window, _| window.activate_window());
    crate::testing::settle(cx);

    let (panel, child) = host.read_with(cx, |host, _| (host.panel.clone(), host.child.clone()));
    assert!(cx.debug_bounds("registered-popup-field").is_some());
    cx.update(|window, cx| child.focus(window, cx));
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        assert!(child.is_focused(window));
        assert!(!panel.is_focused(window));
        assert!(panel.contains_focused(window, cx));
    });
    assert!(controller.is_open());

    host.update(cx, |host, cx| {
        host.show = false;
        cx.notify();
    });
    crate::testing::settle(cx);
    assert!(cx.debug_bounds("registered-popup-field").is_none());
    cx.update(|window, cx| {
        assert!(!child.is_rendered(window));
        assert!(!panel.contains_focused(window, cx));
    });
    assert!(!controller.is_open());
    assert!(!controller.state().mounted);
}

#[gpui::test]
fn popup_stays_registered_until_both_leases_are_released(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let controller: PopupController = create_popup(POPOVER_PRESET, None, None);
    let adapter = controller.mount();
    let popup = controller.mount();
    let mut result = std::pin::pin!(cx.update(|window, cx| controller.open(
        PopupOpenOptions::default(),
        window,
        cx
    )));
    assert!(controller.is_open());
    assert!(controller.state().mounted);

    drop(popup);
    assert!(controller.is_open());
    assert!(controller.state().mounted);
    assert!(result.as_mut().now_or_never().is_none());

    drop(adapter);
    assert!(!controller.is_open());
    assert!(!controller.state().mounted);
    assert_eq!(
        result
            .as_mut()
            .now_or_never()
            .expect("last release resolves the open")
            .reason,
        ChangeReason::Unmount
    );
}
