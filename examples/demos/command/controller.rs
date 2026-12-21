use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::command::*;
pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let control = create_command_controller();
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
    let command = cx.new(|cx| {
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
                        .px_2()
                        .py_1()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .cursor_pointer()
                        .child(name)
                        .on_click(move |_, _, cx| match name {
                            "Theme" => {
                                c.push("theme", cx);
                            }
                            "Search" => {
                                c.set_query("da", cx);
                            }
                            "Dark" => {
                                c.set_value(Some("Dark".into()), cx);
                            }
                            "Run" => {
                                if let Some(key) = c.get_value(cx) {
                                    c.run(&key, cx);
                                }
                            }
                            _ => {
                                c.pop(cx);
                            }
                        })
                })),
        )
}
