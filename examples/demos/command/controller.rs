use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let control = window
        .use_state(cx, |_, _| create_command_controller())
        .read(cx)
        .clone();
    let command = window.use_state(cx, |window, cx| {
        let items = vec![
            CommandDataItem {
                value: "theme".into(),
                label: "Change theme…".into(),
                items: Some(vec!["Light".into(), "Dark".into(), "System".into()]),
                ..Default::default()
            }
            .into(),
            CommandDataItem {
                value: "teams".into(),
                label: "Switch team…".into(),
                items: Some(vec![
                    "Design".into(),
                    "Engineering".into(),
                    "Marketing".into(),
                ]),
                ..Default::default()
            }
            .into(),
        ];
        Command::new(
            "Search commands…",
            CommandOptions {
                items,
                controller: Some(control.clone()),
                on_action: Some(std::rc::Rc::new(|key, _| {
                    crate::shared::log(format!("Ran {key}"));
                    Box::pin(async { Ok(()) })
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .input(CommandInput::new(move |_, editor| {
            div()
                .p_3()
                .border_b_1()
                .border_color(colors.line)
                .child(editor)
        }))
        .empty(CommandEmpty::new(|_| {
            div().p_4().child("No results found.")
        }))
        .item(move |props, state| {
            div()
                .px_2()
                .h(px(32.))
                .flex()
                .items_center()
                .rounded_sm()
                .when(state.highlighted, |row| row.bg(colors.surface_2))
                .when(state.disabled, |row| row.opacity(0.5))
                .child(props.label.clone())
        })
    });
    let palette = div()
        .w(px(360.))
        .max_w_full()
        .bg(colors.paper)
        .border_1()
        .border_color(colors.line)
        .rounded_lg()
        .child(command);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(palette)
        .child(
            div()
                .flex()
                .gap_2()
                .children(["Theme", "Search", "Dark", "Run", "Back"].map(|name| {
                    let c = control.clone();
                    div()
                        .id(name)
                        .debug_selector(move || name.into())
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .cursor_pointer()
                        .child(name)
                        .on_click(move |_, _, cx| match name {
                            "Theme" => {
                                c.push("theme", Default::default(), cx);
                            }
                            "Search" => {
                                c.set_query("da", Default::default(), cx);
                            }
                            "Dark" => {
                                c.set_value(Some("Dark".into()), Default::default(), cx);
                            }
                            "Run" => {
                                if let Some(key) = c.get_value(cx) {
                                    c.run(Some(&key), cx);
                                }
                            }
                            _ => {
                                c.pop(Default::default(), cx);
                            }
                        })
                })),
        )
}

#[cfg(test)]
#[gpui::test]
fn command_controller_and_sibling_buttons_survive_full_window_refresh(
    cx: &mut gpui::TestAppContext,
) {
    let view = crate::tests::mount("command/controller", cx);
    crate::tests::click("Theme", view);
    assert!(
        crate::tests::nodes("ListBoxOption", view)
            .iter()
            .any(|row| row["label"] == "Dark")
    );
    view.update(|window, cx| {
        window.refresh();
        window.simulate_next_frame(cx);
    });
    view.run_until_parked();
    crate::tests::click("Search", view);
    let visible = crate::tests::nodes("ListBoxOption", view);
    assert!(visible.iter().any(|row| row["label"] == "Dark"));
    assert!(visible.iter().all(|row| row["label"] != "Light"));
}
