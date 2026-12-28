use crate::shared::{log, styles};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    menu::{
        Menu, MenuItem, MenuItemIcon, MenuItemKind, MenuItemProps, MenuOptions, MenuParts,
        MenuSeparator, MenuViewport,
    },
    popups::Presentation,
};
use std::rc::Rc;

const SHARE: &str = "M8 10H5v10h14V10h-3M12 15V3M8 7l4-4 4 4";
const LINK: &str = "M10 8l2-2a4 4 0 0 1 6 6l-2 2M14 16l-2 2a4 4 0 0 1-6-6l2-2m1 5 6-6";
const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4";
const TRASH: &str = "M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7";

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    window.use_state(cx, |window, cx| {
        Menu::from_options(
            "Options",
            MenuOptions {
                presentation: Presentation::Sheet,
                items: vec![
                    MenuItem::action("share", "Share").into(),
                    MenuItem::action("copy-link", "Copy link").into(),
                    MenuItem::submenu(
                        "move",
                        "Move to",
                        vec![
                            MenuItem::action("inbox", "Inbox").into(),
                            MenuItem::action("archive", "Archive").into(),
                        ],
                    )
                    .into(),
                    MenuSeparator::entry(),
                    MenuItem::from_props(MenuItemProps {
                        value: "delete".into(),
                        label: "Delete".into(),
                        disabled: false,
                        close_on_select: true,
                        destructive: true,
                        shortcut: None,
                        on_select: None,
                    })
                    .into(),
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
        .viewport(MenuViewport::new(|_| div().overflow_hidden()))
        .parts(MenuParts {
            trigger: Rc::new(move |state| {
                div()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .px_3()
                    .py_2()
                    .child(state.label)
            }),
            content: Rc::new(move |state| {
                div()
                    .rounded_t_md()
                    .p_2()
                    .bg(colors.paper)
                    .shadow_lg()
                    .child(
                        div()
                            .mx_auto()
                            .my_2()
                            .h(px(4.))
                            .w(px(36.))
                            .rounded_full()
                            .bg(colors.line),
                    )
                    .when(state.nested, |d| d.px_3().py_2().child("Move to"))
            }),
            item: Rc::new(move |state| {
                let path = match state.item.value.as_ref() {
                    "share" => Some(SHARE),
                    "copy-link" => Some(LINK),
                    "move" => Some(DOWNLOAD),
                    "delete" => Some(TRASH),
                    _ => None,
                };
                let icon = path.and_then(|path| {
                    MenuItemIcon::bind(&state, Default::default(), |_| {
                        styles::Icon(path, 16.).into_any_element()
                    })
                });
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .min_h(px(40.))
                    .px_3()
                    .py_2()
                    .rounded_sm()
                    .children(icon)
                    .child(div().flex_1().child(state.item.label))
                    .when(matches!(state.item.kind, MenuItemKind::Submenu(_)), |d| {
                        d.child("›")
                    })
                    .map(|row| styles::search_option(row, state.highlighted))
                    .when(state.item.destructive, |d| d.text_color(colors.danger))
            }),
            separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
            ..Default::default()
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{mount, nodes, press};
    use gpui::{TestAppContext, TouchDragEvent, TouchPhase, point, px};
    use std::time::Duration;

    #[gpui::test]
    fn options_sheet_returns_to_the_root_selects_and_dismisses_by_swipe(cx: &mut TestAppContext) {
        let view = mount("menu/presentation", cx);
        press("tab down down down right", view);
        assert!(
            nodes("MenuItem", view)
                .iter()
                .any(|item| item["label"] == "Inbox")
        );
        press("escape", view);
        assert!(
            nodes("MenuItem", view)
                .iter()
                .any(|item| item["label"] == "Share")
        );
        press("right down enter", view);
        assert_eq!(LOGGED.take(), ["Chose archive"]);
        assert!(nodes("MenuItem", view).is_empty());

        press("down down down right", view);
        let start_position = view.debug_bounds("menu-item-2").unwrap().center();
        for (phase, delta) in [
            (TouchPhase::Started, 0.),
            (TouchPhase::Moved, 110.),
            (TouchPhase::Ended, 150.),
        ] {
            view.simulate_event(TouchDragEvent {
                phase,
                start_position,
                position: start_position + point(px(0.), px(delta)),
            });
            view.executor().advance_clock(Duration::from_millis(20));
        }
        view.run_until_parked();
        assert!(nodes("MenuItem", view).is_empty());
        assert!(LOGGED.take().is_empty());
    }
}
