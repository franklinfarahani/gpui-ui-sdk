// Adapted from UI SDK's Create Popup example (Apache-2.0).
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
        let colors = crate::shared::styles::colors();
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
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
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
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(colors.ink)
                        .text_color(colors.paper)
                        .child("Done"),
                );
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(240.))
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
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

        div().child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-invite", cx, |_, cx| Invite {
        popup: create_popup(POPOVER_PRESET, None, None),
        trigger: cx.focus_handle().tab_stop(true),
        content: cx.focus_handle(),
    })
}
