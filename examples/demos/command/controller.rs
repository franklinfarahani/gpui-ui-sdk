use super::variant;
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{button::Button, command::*};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_command_controller())
        .read(cx)
        .clone();
    let command = window.use_state(cx, |window, cx| {
        let command = Command::new(
            "Search commands",
            CommandOptions {
                controller: Some(controller.clone()),
                on_action: Some(Rc::new(|key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .compose(variant::theme_pages(), cx)
        .input(variant::input(""));
        variant::plain_rows(command, cx)
    });

    div()
        .w(px(384.))
        .max_w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(action("Open Themes").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.push("theme", Default::default(), cx);
                    }
                }))
                .child(action("Back").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.pop(Default::default(), cx);
                    }
                }))
                .child(action("Highlight Dark").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.set_value(Some("dark".into()), Default::default(), cx);
                    }
                }))
                .child(action("Search “li”").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.set_query("li", Default::default(), cx);
                    }
                }))
                .child(action("Run Highlighted").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.run(None, cx);
                    }
                }))
                .child(action("Focus").on_click(move |_, window, cx| {
                    controller.focus(window, cx);
                })),
        )
        .child(variant::frame(command))
}

fn action(label: &'static str) -> Button {
    styles::button(Button::new().aria_label(label), false)
        .child(div().debug_selector(move || label.into()).child(label))
}

#[cfg(test)]
#[gpui::test]
fn command_controller_and_sibling_buttons_survive_full_window_refresh(
    cx: &mut gpui::TestAppContext,
) {
    use crate::tests::{click, complete_key, focused, mount, nodes, press};

    let view = mount("command/controller", cx);
    press("tab", view);
    assert_eq!(focused(view)["label"], "Open Themes");
    complete_key("enter", view);
    assert!(
        nodes("ListBoxOption", view)
            .iter()
            .any(|row| row["label"] == "Dark")
    );

    view.update(|window, cx| {
        window.refresh();
        window.simulate_next_frame(cx);
    });
    view.run_until_parked();

    click("Highlight Dark", view);
    click("Run Highlighted", view);
    assert_eq!(crate::shared::LOGGED.take(), ["Ran dark"]);

    click("Search “li”", view);
    let visible = nodes("ListBoxOption", view);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0]["label"], "Light");

    click("Focus", view);
    let editor = focused(view);
    assert_eq!(editor["label"], "Search commands");
    assert_eq!(editor["value"], "li");

    click("Back", view);
    let visible = nodes("ListBoxOption", view);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0]["label"], "Change theme…");
}
