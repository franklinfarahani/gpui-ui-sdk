use super::{Parts, actions, state};
use gpui::{App, Div, Window, div, prelude::*, px};
use gpui_ui_sdk::{dialog::DialogContentProps, popups::PopupFocusTarget};

const TERMS: [&str; 6] = [
    "These terms govern your use of the service. By creating an account, you agree to them and to the privacy policy that explains how we handle your data.",
    "You're responsible for the content you upload and for keeping your password safe. Tell us right away if you think someone else has used your account.",
    "We may change the service, and these terms, as the product grows. When a change affects you, we'll let you know by email at least 30 days before it takes effect.",
    "You can stop using the service at any time. We'll keep your data for 30 days after you close your account, so you can export it, and then delete it.",
    "The service is provided as is. To the extent the law allows, we aren't liable for indirect damages, lost profits or lost data.",
    "If you have questions about these terms, write to us. We read every message and reply within two working days.",
];

pub(super) fn terms(dialog: &Parts, body_scroll: bool) -> Div {
    dialog
        .shell("Terms of service", "Please read before you continue.")
        .child(
            div()
                .id("terms")
                .flex()
                .flex_col()
                .gap_3()
                .text_sm()
                .when(body_scroll, |body| body.max_h(px(135.)).overflow_y_scroll())
                .children(TERMS.map(|paragraph| div().child(paragraph))),
        )
        .child(
            actions()
                .child(dialog.close("Decline", false, None))
                .child(dialog.close("Accept", true, Some("accept"))),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let trigger = dialog.trigger("Scrollable Content", None, window, cx);
    let content = dialog.surface(
        DialogContentProps {
            initial_focus: PopupFocusTarget::Content,
            ..Default::default()
        },
        window,
        cx,
        |_, _, _| terms(&dialog, true),
    );
    div()
        .child(trigger)
        .children(dialog.backdrop())
        .children(content)
}
