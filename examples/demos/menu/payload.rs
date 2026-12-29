use crate::shared::{log, styles};
use gpui::{App, Bounds, SharedString, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    kernel::ItemKey,
    menu::{
        Menu, MenuContent, MenuContentProps, MenuEntry, MenuGroup, MenuItem, MenuOpenOptions,
        MenuOptions, MenuParts, MenuTrigger, MenuTriggerProps, create_menu_controller,
    },
    platform::{Align, VirtualAnchor},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug)]
struct File {
    name: &'static str,
    size: &'static str,
}

impl ItemKey for File {
    fn item_key(&self) -> SharedString {
        self.name.into()
    }
}

const FILES: [File; 3] = [
    File {
        name: "Roadmap.pdf",
        size: "2.4 MB",
    },
    File {
        name: "Budget.xlsx",
        size: "860 KB",
    },
    File {
        name: "Team photo.jpg",
        size: "5.1 MB",
    },
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let state = window.use_state(cx, |window, cx| {
        let controller = create_menu_controller();
        let menu = cx.new(|cx| {
            let action_menu = controller.clone();
            let group_menu = controller.clone();
            Menu::from_options(
                "File actions",
                MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![
                        MenuGroup::entry(
                            Some("File actions".into()),
                            [
                                MenuItem::action("open", "Open").into(),
                                MenuItem::action("rename", "Rename").into(),
                                MenuItem::action("duplicate", "Duplicate").into(),
                            ],
                        ),
                        MenuEntry::Separator,
                        MenuItem::action("delete", "Delete").into(),
                    ],
                    on_action: Some(Rc::new(move |action, _| {
                        let payload = action_menu.get_payload();
                        if let Some(file) = payload.as_ref().and_then(|value| value.get::<File>()) {
                            log(format!("{action} {}", file.name));
                        }
                        None
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .external_triggers()
            .parts(MenuParts {
                item: Rc::new(move |state| {
                    div()
                        .min_w(px(160.))
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .map(|row| styles::search_option(row, state.highlighted))
                        .child(state.item.label)
                }),
                group_label: Rc::new(move |fallback| {
                    let payload = group_menu.get_payload();
                    let name = payload
                        .as_ref()
                        .and_then(|value| value.get::<File>())
                        .map_or(fallback, |file| file.name.into());
                    let heading = div()
                        .text_xs()
                        .text_color(colors.muted)
                        .px_2()
                        .py_1()
                        .child(name.clone());
                    (name, heading)
                }),
                separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
                ..MenuParts::default()
            })
            .content(MenuContent::new(
                MenuContentProps {
                    align: Some(Align::End),
                    ..Default::default()
                },
                move |_| {
                    div()
                        .p_1()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.paper)
                        .shadow_lg()
                },
            ))
        });
        (controller, menu)
    });
    let (controller, menu) = state.read(cx).clone();

    let button = |file: File, text: String| {
        let controller = controller.clone();
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measure = bounds.clone();
        styles::button(Button::new(), false)
            .relative()
            .aria_label(text.clone())
            .child(text)
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_click(move |_, window, cx| {
                let bounds = bounds.get();
                let closed = controller.open(
                    MenuOpenOptions {
                        payload: Some(Some(file.into())),
                        anchor: Some(VirtualAnchor::Rect(Rc::new(move || bounds)).into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                cx.spawn(async move |_| {
                    let result = closed.await;
                    log(format!(
                        "Closed with {}",
                        gpui_ui_sdk::kernel::ChangeReason::from(result.reason).as_str()
                    ));
                })
                .detach();
            })
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(button(FILES[0], format!("Open {} Actions", FILES[0].name)))
        .children(FILES.map(|file| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(file.name)
                .child(div().text_sm().text_color(colors.muted).child(file.size))
                .child(
                    MenuTrigger::new(
                        MenuTriggerProps {
                            payload: Some(file.into()),
                            ..Default::default()
                        },
                        move |state| {
                            div()
                                .debug_selector(move || file.name.into())
                                .px_2()
                                .py_1()
                                .rounded_sm()
                                .cursor_pointer()
                                .bg(if state.open {
                                    colors.surface_2
                                } else {
                                    colors.paper
                                })
                                .child("⋯")
                        },
                    )
                    .bind(
                        file.name,
                        format!("Actions for {}", file.name),
                        &controller,
                        window,
                        cx,
                    ),
                )
        }))
        .child(menu)
}

#[cfg(test)]
mod tests {
    use crate::tests::{click, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn payload_changes_the_accessible_group_name(cx: &mut TestAppContext) {
        let view = mount("menu/payload", cx);
        for file in ["Roadmap.pdf", "Budget.xlsx"] {
            click(file, view);
            let groups = nodes("Group", view);
            let names: Vec<_> = groups
                .iter()
                .filter_map(|group| group["label"].as_str())
                .filter(|name| super::FILES.iter().any(|file| file.name == *name))
                .collect();
            assert_eq!(names, [file]);
            press("escape", view);
            assert!(
                nodes("Group", view)
                    .iter()
                    .all(|group| group["label"] != file)
            );
        }
    }
}
