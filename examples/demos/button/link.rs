use crate::shared::styles;
use gpui::{App, Role, Window, div, prelude::*};
use gpui_ui_sdk::button::Button;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let reveal = window.use_state(cx, |_, _| false);
    let shown = *reveal.read(cx);
    let colors = styles::colors();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new()
                        .aria_label("Get Started")
                        .on_click(move |_, _, cx| {
                            crate::shared::follow_fragment("installation");
                            reveal.write(cx, true);
                        })
                        .render(move |props, _, _, _| {
                            props
                                .apply(
                                    div()
                                        .underline()
                                        .text_color(colors.ink)
                                        .child("Get Started"),
                                )
                                .role(Role::Link)
                        }),
                )
                .child(Button::new().aria_label("Changelog").disabled(true).render(
                    move |props, _, _, _| {
                        props
                            .apply(
                                div()
                                    .underline()
                                    .text_color(colors.muted)
                                    .child("Changelog"),
                            )
                            .role(Role::Link)
                    },
                )),
        )
        .when(shown, |demo| {
            demo.child(
                div()
                    .id("installation")
                    .role(Role::Status)
                    .aria_label("Installation")
                    .child("Installation"),
            )
        })
}

#[cfg(test)]
#[gpui::test]
fn get_started_follows_installation_and_reveals_the_native_target(cx: &mut gpui::TestAppContext) {
    let view = crate::tests::mount("button/link", cx);
    crate::tests::press("tab enter", view);
    assert_eq!(crate::shared::LOGGED.take(), ["#installation"]);
    assert!(
        crate::tests::nodes("Status", view)
            .iter()
            .any(|node| node["label"] == "Installation")
    );
}
