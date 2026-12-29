// Adapted from UI SDK's spatial-focus example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Pixels, Render, Role, SharedString, Subscription, Window, div,
    prelude::*, px, relative,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, create_roving_focus, spatial_move},
    kernel::{Parts, commit},
};
use std::{cell::RefCell, rc::Rc};

const NOTES: &[(&str, f32, f32)] = &[
    ("Call Hollis", 0.08, 0.12),
    ("Ship docs", 0.62, 0.06),
    ("Lunch", 0.36, 0.44),
    ("Review", 0.04, 0.70),
    ("Gym", 0.70, 0.64),
];

struct Pinboard {
    group: RovingFocus<usize>,
    _bindings: Vec<Subscription>,
    bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
}

impl Render for Pinboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let bounds = self.bounds.clone();
        let mut board = div()
            .on_children_prepainted(move |children, _, _| {
                bounds.replace(children);
            })
            .id("pinboard")
            .role(Role::Group)
            .aria_label("Notes")
            .relative()
            .w_full()
            .h(px(224.))
            .bg(colors.surface_1)
            .rounded_lg()
            .shadow_sm();
        for note in self.group.items() {
            let (name, x, y) = NOTES[*note.props];
            let tab = self.group.tab_index(&note) == 0;
            let handle = note.el.focus().clone();
            board = board.child(
                div()
                    .id(name)
                    .debug_selector(move || name.to_owned())
                    .role(Role::Button)
                    .aria_label(name)
                    .child(name)
                    .track_focus(&handle.clone().tab_stop(tab))
                    .tab_stop(tab)
                    .absolute()
                    .left(relative(x))
                    .top(relative(y))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.ink)
                    .bg(colors.surface_1)
                    .text_sm()
                    .whitespace_nowrap()
                    .shadow_sm()
                    .hover(move |style| style.bg(colors.tint))
                    .focus_visible(move |style| style.bg(colors.tint))
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if this
                            .group
                            .keydown(event, &handle, false, window, cx)
                            .is_some()
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    })),
            );
        }
        board
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let bounds = Rc::new(RefCell::new(Vec::<Bounds<Pixels>>::new()));
        let measured = bounds.clone();
        let mut options = spatial_examples::options::<usize>("note");
        // A raw GPUI div has no SDK part renderer. Give spatial_move the
        // resulting layout, including the text width and the current board size.
        options.r#move = Some(Rc::new(spatial_move(Some(Rc::new(move |part, _| {
            let index = *part.props::<usize>()?;
            measured.borrow().get(index).copied().map(Into::into)
        })))));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let mut bindings = Vec::new();
        for (index, &(name, _, _)) in NOTES.iter().enumerate() {
            let part = parts.ensure("note", &SharedString::from(name), cx);
            commit(&part, Rc::new(index));
            bindings.push(group.bind(part, window, cx));
        }
        group.check();
        Pinboard {
            group,
            bounds,
            _bindings: bindings,
        }
    })
}
