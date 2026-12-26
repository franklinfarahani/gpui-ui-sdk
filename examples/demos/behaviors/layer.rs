// Adapted from UI SDK's share layer example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Render, Window, canvas, div, prelude::*,
};
use gpui_ui_sdk::{
    menu::{Menu, MenuItem, MenuOptions, MenuTrigger, MenuTriggerProps},
    platform::{BindLayerOptions, VirtualAnchor, bind_layer, position},
};
use std::{cell::Cell, rc::Rc};

const ACCESS: [(&str, &str); 3] = [
    ("view", "Can view"),
    ("comment", "Can comment"),
    ("edit", "Can edit"),
];

struct Share {
    open: bool,
    trigger: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    access: Rc<Cell<&'static str>>,
    menu: Option<Entity<Menu>>,
}

impl Render for Share {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let view = cx.weak_entity();
        let bounds = self.bounds.clone();
        let trigger = div()
            .id("share-trigger")
            .debug_selector(|| "share-trigger".to_string())
            .track_focus(&self.trigger)
            .tab_stop(true)
            .role(gpui::Role::Button)
            .aria_label("Share")
            .aria_expanded(self.open)
            .relative()
            .border_1()
            .border_color(colors.line)
            .rounded_md()
            .px_2()
            .py_1()
            .child(
                canvas(
                    move |bounds_now, _, _| bounds.set(bounds_now),
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child("Share")
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open = !this.open;
                if this.open {
                    let access = this.access.clone();
                    let choice = access.clone();
                    this.menu = Some(cx.new(|cx| {
                        crate::shared::menu::menu(
                            access.get(),
                            MenuOptions {
                                items: ACCESS
                                    .map(|(key, label)| MenuItem::action(key, label).into())
                                    .into(),
                                on_action: Some(Rc::new(move |value, _| {
                                    if let Some((_, label)) =
                                        ACCESS.iter().find(|(key, _)| *key == value.as_ref())
                                    {
                                        choice.set(label);
                                    }
                                    None
                                })),
                                ..Default::default()
                            },
                            window,
                            cx,
                        )
                        .trigger(
                            MenuTrigger::new(MenuTriggerProps::default(), move |_| {
                                div()
                                    .border_1()
                                    .border_color(colors.line)
                                    .rounded_md()
                                    .px_2()
                                    .py_1()
                                    .child(access.get())
                            }),
                            window,
                            cx,
                        )
                    }));
                } else {
                    this.menu = None;
                }
                cx.notify();
            }));
        let panel = self.menu.clone().map(|menu| {
            let measured = self.bounds.clone();
            let opener = self.bounds.clone();
            position(
                VirtualAnchor::Rect(Rc::new(move || measured.get())),
                move |_, _, _| {
                    let view = view.clone();
                    let mut options = BindLayerOptions::new(move |_, _, window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.open = false;
                            this.menu = None;
                            this.trigger.focus(window, cx);
                            cx.notify();
                        });
                    });
                    let opener = opener.clone();
                    options.contains = Some(Rc::new(move |point| opener.get().contains(&point)));
                    bind_layer(
                        styles::stack()
                            .id("share-panel")
                            .debug_selector(|| "share-panel".to_string())
                            .role(gpui::Role::Dialog)
                            .aria_label("Share")
                            .bg(colors.paper)
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .px_2()
                            .py_1()
                            .child("Anyone with the link")
                            .child(menu.clone()),
                        options,
                    )
                },
                Default::default(),
                None,
            )
        });
        styles::stack().child(trigger).children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Share {
        open: false,
        trigger: cx.focus_handle().tab_stop(true),
        bounds: Rc::default(),
        access: Rc::new(Cell::new("Can view")),
        menu: None,
    })
}
