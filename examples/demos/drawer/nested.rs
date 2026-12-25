use super::{field, grip, panel, state};
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::password_input::{PasswordInput, PasswordInputControl};

const ACCOUNT: &str = "Manage how you sign in.";
const PASSWORD: &str = "Use at least 12 characters.";

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let account = state(window, cx, Default::default());
    let password = state(window, cx, Default::default());
    password.root.set_parent(account.root.api());
    let trigger = account.trigger("Account", window, cx);
    let content = account.surface("Account", ACCOUNT, window, cx, |state, window, cx| {
        let change = password.trigger("Change Password", window, cx);
        let question = password.surface("Change password", PASSWORD, window, cx, |_, _, _| {
            panel()
                .child(div().flex().justify_center().child(grip()))
                .child(password.heading("Change password", PASSWORD))
                .child(field(
                    "New password",
                    PasswordInput::new().child(PasswordInputControl::new()),
                ))
                .child(password.close("Update", true, None))
        });
        panel()
            .when(state.nested_open, |panel| {
                let width = window.viewport_size().width;
                panel.w(width * 0.97).ml(width * 0.015)
            })
            .child(div().flex().justify_center().child(grip()))
            .child(account.heading("Account", ACCOUNT))
            .children(
                [
                    ("Email", "hollis@example.com"),
                    ("Password", "Changed 3 months ago"),
                    ("Two-factor", "On"),
                ]
                .map(|(label, value)| {
                    div()
                        .flex()
                        .justify_between()
                        .child(label)
                        .child(super::detail(value))
                }),
            )
            .child(change)
            .children(password.backdrop())
            .children(question)
            .child(account.close("Done", true, None))
    });
    div()
        .child(trigger)
        .children(account.backdrop())
        .children(content)
}
