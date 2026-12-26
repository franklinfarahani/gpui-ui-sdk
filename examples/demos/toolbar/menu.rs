// Adapted from UI SDK's Menu in a Toolbar example (Apache-2.0).
use super::{Toolbar, command, layout};
use crate::shared::{log, styles};
use gpui::{App, AppContext as _, Bounds, Pixels, Window, canvas, point, prelude::*};
use gpui_ui_sdk::menu::{Menu, MenuItem, MenuOptions, MenuParts};
use std::{cell::Cell, rc::Rc};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let state = window.use_state(cx, |window, cx| {
        let menu = cx.new(|cx| {
            Menu::from_options(
                "Share",
                MenuOptions {
                    items: vec![
                        MenuItem::action("email", "Email").into(),
                        MenuItem::action("link", "Copy Link").into(),
                    ],
                    on_action: Some(Rc::new(|action, _| {
                        log(if action == "email" {
                            "Email"
                        } else {
                            "Copy Link"
                        });
                        None
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .context_only()
            .parts(MenuParts {
                content: Rc::new(move |_| {
                    gpui::div()
                        .p_2()
                        .rounded_md()
                        .bg(colors.paper)
                        .border_1()
                        .border_color(colors.line)
                }),
                ..Default::default()
            })
        });
        (menu, Rc::new(Cell::new(Bounds::<Pixels>::default())))
    });
    let (menu, bounds) = state.read(cx).clone();
    let click = menu.clone();
    let key = menu.clone();
    let measure = bounds.clone();
    let click_bounds = bounds.clone();
    layout(Toolbar::new())
        .aria_label("Document")
        .child(command("save", "Save").on_press(|_, _, _| log("Saved")))
        .child(
            command("share", "Share")
                .relative()
                .child(
                    canvas(move |rect, _, _| measure.set(rect), |_, (), _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .on_press(move |_, window, cx| {
                    let rect = click_bounds.get();
                    click.update(cx, |menu, cx| {
                        menu.open_at(point(rect.left(), rect.bottom()), window, cx)
                    });
                })
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "down" {
                        let rect = bounds.get();
                        key.update(cx, |menu, cx| {
                            menu.open_at(point(rect.left(), rect.bottom()), window, cx)
                        });
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }),
        )
        .child(command("print", "Print").on_press(|_, _, _| log("Printed")))
        .child(menu)
}
