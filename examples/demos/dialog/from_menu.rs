use super::{actions, button, input, state};
use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    input::Input,
    menu::{Menu, MenuItem, MenuOptions, MenuParts},
    popups::PopupOpenOptions,
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let dialog = state(window, cx, Default::default());
    let api = dialog.root.api().clone();
    let menu = window.use_state(cx, |window, cx| {
        let app = window.to_async(cx);
        Menu::from_options(
            "File Actions",
            MenuOptions {
                items: vec![
                    MenuItem::action("rename", "Rename…").into(),
                    MenuItem::action("duplicate", "Duplicate").into(),
                ],
                on_action: Some(Rc::new(move |value, _| {
                    if value == "rename" {
                        let api = api.clone();
                        app.spawn(async move |cx| {
                            let _ = cx.update(|window, cx| {
                                drop(api.open(PopupOpenOptions::default(), window, cx));
                            });
                        })
                        .detach();
                    }
                    None
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            trigger: Rc::new(|state| button(state.label, false)),
            content: Rc::new(|_| {
                div()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(styles::colors().line)
                    .bg(styles::colors().paper)
            }),
            item: Rc::new(|state| {
                div()
                    .min_w(px(140.))
                    .p_2()
                    .when(state.highlighted, |el| el.bg(styles::colors().surface_2))
                    .child(state.item.label)
            }),
            ..Default::default()
        })
    });
    let content = dialog.surface(Default::default(), window, cx, |_, _, _| {
        dialog
            .shell("Rename file", "Names must be unique in a folder.")
            .child(input("Name", Input::new().default_value("report.pdf")))
            .child(
                actions()
                    .child(dialog.close("Cancel", false, None))
                    .child(dialog.close("Rename", true, Some("rename"))),
            )
    });
    div()
        .child(menu)
        .children(dialog.backdrop())
        .children(content)
}
