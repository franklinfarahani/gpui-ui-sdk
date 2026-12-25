use super::{actions, description, state};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    password_input::{PasswordInput, PasswordInputControl},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let account = state(window, cx, Default::default());
    let password = state(window, cx, Default::default());
    password.root.set_parent(account.root.api());
    let trigger = account.trigger("Account", None, window, cx);
    let content = account.surface(Default::default(), window, cx, |_, window, cx| {
        let change = password.trigger("Change Password", None, window, cx);
        let question = password.surface(Default::default(), window, cx, |_, _, _| {
            password
                .shell("Change password", "Use at least 12 characters.")
                .child(
                    Field::new()
                        .child(FieldLabel::new().child("New password"))
                        .child(PasswordInput::new().child(PasswordInputControl::new())),
                )
                .child(
                    actions()
                        .child(password.close("Cancel", false, None))
                        .child(password.close("Update", true, None)),
                )
        });
        account
            .shell("Account", "Manage how you sign in.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .p_2()
                    .border_1()
                    .border_color(styles::colors().line)
                    .rounded_md()
                    .child(div().child("Password"))
                    .child(description("Last changed 3 months ago"))
                    .child(change),
            )
            .children(password.backdrop())
            .children(question)
            .child(actions().child(account.close("Done", true, None)))
    });
    div()
        .child(trigger)
        .children(account.backdrop())
        .children(content)
}
