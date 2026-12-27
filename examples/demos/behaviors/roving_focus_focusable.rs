// Adapted from UI SDK's roving focus example (Apache-2.0).
use super::spatial_examples::{button, options};
use crate::shared::styles;
use gpui::{
    App, Context, IntoElement, Render, Role, SharedString, Subscription, Window, prelude::*,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, create_roving_focus},
    kernel::{Parts, commit},
};
use std::{cell::Cell, rc::Rc};

const FOLDERS: [(&str, bool); 7] = [
    ("Inbox", false),
    ("Drafts", false),
    ("Labels", false),
    ("Work", true),
    ("Family", true),
    ("Travel", true),
    ("Trash", false),
];

struct Folders {
    group: RovingFocus<bool>,
    open: Rc<Cell<bool>>,
    _bindings: Vec<Subscription>,
}

impl Render for Folders {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open.get();
        let colors = styles::colors();
        styles::stack()
            .id("folders")
            .gap_1()
            .role(Role::Group)
            .aria_label("Folders")
            .children(self.group.items().into_iter().map(|item| {
                let toggle = item.key == "Labels";
                button(
                    &self.group,
                    &item,
                    cx,
                    |_, _| {},
                    move |folders, _, cx| {
                        if toggle {
                            folders.open.set(!folders.open.get());
                            folders.group.check();
                            cx.notify();
                        }
                    },
                )
                .aria_label(item.key.clone())
                .when(toggle, |row| row.aria_expanded(open))
                .when(*item.props, |row| row.ml_4())
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .focus_visible(move |s| s.bg(colors.tint))
                .px_2()
                .py_1()
                .child(item.key.clone())
                .when(toggle, |row| {
                    row.child(if open {
                        styles::chevron_down_icon()
                    } else {
                        styles::Icon("m9 18 6-6-6-6", 14.)
                    })
                })
            }))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let open = Rc::new(Cell::new(false));
        let read_open = open.clone();
        let mut settings = options::<bool>("item");
        settings.focusable = Some(Rc::new(move |item| !*item.props || read_open.get()));
        let group = create_roving_focus(settings);
        let parts = Parts::default();
        let bindings = FOLDERS
            .into_iter()
            .map(|(name, nested)| {
                let key = SharedString::from(name);
                let el = parts.ensure("item", &key, cx);
                commit(&el, Rc::new(nested));
                group.bind(el, window, cx)
            })
            .collect();
        group.check();
        Folders {
            group,
            open,
            _bindings: bindings,
        }
    })
}
