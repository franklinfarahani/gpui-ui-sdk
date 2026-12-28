// Adapted from UI SDK's Create Popup example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, FocusHandle, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    input::Input,
    popups::{
        POPOVER_PRESET, PopupContentProps, PopupController, PopupTriggerProps, create_popup,
        popup_close, popup_content, popup_trigger,
    },
};

struct Invite {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Render for Invite {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let trigger = popup_trigger(
            &self.popup,
            "invite".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Invite".into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .debug_selector(|| "invite-trigger".into())
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_1)
                    .focus_visible(styles::search_focus)
                    .child("Invite")
            },
        );
        let popup = self.popup.clone();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps {
                label: Some("Invite".into()),
                side_offset: Some(px(6.)),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                let done = popup_close(
                    &popup,
                    "invite-done",
                    None,
                    div()
                        .id("invite-done")
                        .aria_label("Done")
                        .focus_visible(styles::search_focus)
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(colors.ink)
                        .text_color(colors.paper)
                        .child("Done"),
                );
                div()
                    .debug_selector(|| "invite-content".into())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .w(px(224.))
                    .p_3()
                    .rounded_md()
                    .shadow_md()
                    .bg(colors.surface_2)
                    .child("Anyone with the link can join.")
                    .child(
                        Input::new()
                            .aria_label("Link")
                            .default_value("https://example.com/s/7f3a")
                            .read_only(true)
                            .border_1()
                            .border_color(colors.line)
                            .rounded_md()
                            .px_2()
                            .py_1(),
                    )
                    .child(div().flex().justify_end().child(done))
            },
        );

        div()
            .flex()
            .justify_center()
            .child(trigger)
            .children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-invite", cx, |_, cx| Invite {
        popup: create_popup(POPOVER_PRESET, None, None),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, complete_key, focused, mount, nodes, press};
    use gpui::{TestAppContext, point, px};
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn invite_displays_a_read_only_link_and_returns_focus_to_its_trigger(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-own", cx);
        press("tab enter", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Link");
        assert_eq!(focused(view)["value"], "https://example.com/s/7f3a");
        press("backspace x", view);
        settle(view);
        assert_eq!(focused(view)["value"], "https://example.com/s/7f3a");
        press("tab", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Done");
        complete_key("enter", view);
        assert!(nodes("Dialog", view).is_empty());
        assert_eq!(focused(view)["label"], "Invite");
        click("invite-trigger", view);
        settle(view);
        assert_eq!(nodes("Dialog", view)[0]["label"], "Invite");
        press("escape", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Invite");
        click("invite-trigger", view);
        settle(view);
        assert!(view.debug_bounds("invite-content").is_some());
        view.simulate_click(point(px(5.), px(5.)), Default::default());
        settle(view);
        assert!(nodes("Dialog", view).is_empty());
    }
}
