use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::menu::{Menu, MenuEntry, MenuItem, MenuOptions, MenuParts};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let group = |label, values: &[(&str, &str)]| {
        MenuEntry::Group(
            Some(label),
            values
                .iter()
                .map(|(value, name)| MenuItem::action(value.to_string(), name.to_string()).into())
                .collect(),
        )
    };
    window.use_state(cx, |window, cx| {
        Menu::from_options(
            "Open Menu",
            MenuOptions {
                items: vec![
                    group(
                        "Project".into(),
                        &[
                            ("overview", "Overview"),
                            ("members", "Members"),
                            ("settings", "Settings"),
                        ],
                    ),
                    MenuEntry::Separator,
                    group(
                        "Help".into(),
                        &[("docs", "Documentation"), ("feedback", "Send feedback")],
                    ),
                ],
                on_action: Some(Rc::new(|value, _| {
                    log(format!("Chose {value}"));
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            trigger: Rc::new(move |state| {
                div()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .px_3()
                    .py_2()
                    .text_color(colors.ink)
                    .child(state.label)
            }),
            content: Rc::new(move |_| {
                div()
                    .p_1()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .shadow_lg()
                    .bg(colors.paper)
                    .text_color(colors.ink)
            }),
            item: Rc::new(move |state| {
                div()
                    .min_w(px(160.))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .map(|row| styles::search_option(row, state.highlighted))
                    .child(state.item.label)
            }),
            group_label: Rc::new(move |label| {
                let heading = div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(colors.muted)
                    .child(label.clone());
                (label, heading)
            }),
            separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
        })
    })
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn basic_menu_keeps_its_open_panel_on_stage_refresh(cx: &mut TestAppContext) {
        let view = crate::tests::mount("menu/basic", cx);
        crate::tests::press("tab down", view);
        let has_overview = |view: &mut gpui::VisualTestContext| {
            crate::tests::nodes("MenuItem", view)
                .iter()
                .any(|node| node["label"] == "Overview")
        };
        assert!(has_overview(view));
        view.update(|window, _| window.refresh());
        view.run_until_parked();
        assert!(has_overview(view));
        crate::tests::press("escape", view);
        assert!(!has_overview(view));
    }
}
