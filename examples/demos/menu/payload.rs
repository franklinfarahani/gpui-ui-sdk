use crate::shared::{log, styles};
use gpui::{App, Bounds, SharedString, Window, canvas, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    kernel::ItemKey,
    menu::{
        Menu, MenuContent, MenuContentProps, MenuEntry, MenuItem, MenuOpenOptions, MenuOptions,
        MenuParts, create_menu_controller,
    },
    platform::{Align, Anchor, VirtualAnchor},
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
    let controller = create_menu_controller();
    let anchor = Rc::new(Cell::new(Bounds::default()));
    let active: Rc<Cell<Option<File>>> = Rc::default();
    let log_close = Rc::new(Cell::new(false));
    let menu = cx.new(|cx| {
        let action_file = active.clone();
        let payload = active.clone();
        let anchor = anchor.clone();
        let log_close = log_close.clone();
        Menu::from_options(
            "File actions",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![
                    MenuItem::action("open", "Open").into(),
                    MenuItem::action("rename", "Rename").into(),
                    MenuItem::action("duplicate", "Duplicate").into(),
                    MenuEntry::Separator,
                    MenuItem::action("delete", "Delete").into(),
                ],
                on_payload_change: Some(Rc::new(move |file, _| {
                    payload.set(file.and_then(|file| file.get::<File>()).copied());
                })),
                on_action: Some(Rc::new(move |action, _| {
                    if let Some(file) = action_file.get() {
                        log(format!("{action} {}", file.name));
                    }
                    None
                })),
                on_open_change: Some(Rc::new(move |open, details| {
                    if !open && log_close.replace(false) {
                        log(format!("Closed with {:?}", details.reason));
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .context_only()
        .parts(MenuParts {
            item: Rc::new(move |state| {
                div()
                    .min_w(px(160.))
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .when(state.highlighted, |item| item.bg(colors.surface_2))
                    .child(state.item.label)
            }),
            separator: Rc::new(move || div().h(px(1.)).my_1().bg(colors.line)),
            ..MenuParts::default()
        })
        .content(MenuContent::new(
            MenuContentProps {
                align: Some(Align::End),
                anchor: Some(Anchor::Virtual(VirtualAnchor::Rect(Rc::new(move || {
                    anchor.get()
                })))),
                ..Default::default()
            },
            move |state| {
                div()
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .shadow_lg()
                    .children(
                        state
                            .payload
                            .as_ref()
                            .and_then(|file| file.get::<File>())
                            .map(|file| {
                                div()
                                    .text_xs()
                                    .text_color(colors.muted)
                                    .px_2()
                                    .py_1()
                                    .child(file.name)
                            }),
                    )
            },
        ))
    });

    let button = |file: File, report_close, text: String| {
        let anchor = anchor.clone();
        let controller = controller.clone();
        let log_close = log_close.clone();
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let measure = bounds.clone();
        styles::button(Button::new(), false)
            .relative()
            .aria_label(format!("Actions for {}", file.name))
            .child(text)
            .child(
                canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_click(move |_, window, cx| {
                anchor.set(bounds.get());
                log_close.set(report_close);
                controller.open(
                    MenuOpenOptions {
                        payload: Some(file.into()),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            })
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(button(
            FILES[0],
            true,
            format!("Open {} Actions", FILES[0].name),
        ))
        .children(FILES.map(|file| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(file.name)
                .child(div().text_sm().text_color(colors.muted).child(file.size))
                .child(button(file, false, "⋯".into()))
        }))
        .child(menu)
}
