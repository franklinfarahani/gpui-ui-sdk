use crate::shared::{log, styles};
use gpui::{App, Role, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{button::Button, input::Input};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let title = window.use_state(cx, |_, _| SharedString::default());
    let value = title.read(cx).clone();
    let enabled = !value.trim().is_empty();
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            Input::new()
                .aria_label("Title")
                .placeholder("Title")
                .value(value.clone())
                .p_2()
                .border_1()
                .border_color(styles::colors().line)
                .on_value_change(move |value, _, _, cx| title.write(cx, value.clone())),
        )
        .child(
            styles::button(
                Button::new()
                    .aria_label("Publish")
                    .disabled(!enabled)
                    .focusable_when_disabled(true),
                true,
            )
            .child("Publish")
            .on_click(move |_, _, _| log(format!("Published {}", value.trim()))),
        )
        .when(!enabled, |form| {
            form.child(
                div()
                    .id("publish-hint")
                    .role(Role::Status)
                    .child("Enter a title to publish."),
            )
        })
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{focused, mount, press},
    };
    use gpui::TestAppContext;

    #[gpui::test]
    fn disabled_publish_can_be_focused_and_title_enables_the_action(cx: &mut TestAppContext) {
        let view = mount("button/focusable-when-disabled", cx);
        press("tab tab enter", view);
        assert_eq!(focused(view)["label"], "Publish");
        assert!(LOGGED.take().is_empty());
        press("shift-tab", view);
        view.simulate_input("Release notes");
        press("tab enter", view);
        assert_eq!(LOGGED.take(), ["Published Release notes"]);
    }
}
