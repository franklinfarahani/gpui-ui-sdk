// Adapted from UI SDK's Create Lasso example (Apache-2.0).
use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, FocusHandle, MouseButton, Render, Role, Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    direct_manipulation::{PartBounds, Pointer, Rect},
    selection::{Lasso, LassoOptions, create_lasso},
};

const SHAPES: [(&str, f64, f64, bool); 4] = [
    ("Circle", 24., 24., true),
    ("Square", 134., 36., false),
    ("Dot", 70., 130., true),
    ("Tile", 206., 116., false),
];
const SIDE: f64 = 44.;

struct Shapes {
    lasso: Lasso,
    surface: Rc<Cell<Rect>>,
    focus: FocusHandle,
}

impl Shapes {
    fn start(&mut self, event: Pointer) -> bool {
        let surface = self.surface.get();
        let items: Vec<_> = SHAPES
            .iter()
            .map(|(name, x, y, _)| PartBounds {
                key: (*name).to_owned(),
                rect: Rect {
                    left: surface.left + x,
                    top: surface.top + y,
                    right: surface.left + x + SIDE,
                    bottom: surface.top + y + SIDE,
                },
            })
            .collect();
        if items.iter().any(|item| {
            let rect = item.rect;
            (rect.left..=rect.right).contains(&event.position.x)
                && (rect.top..=rect.bottom).contains(&event.position.y)
        }) {
            return false;
        }
        self.lasso.pointer_down(event, surface, &items)
    }
}

impl Render for Shapes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let surface = self.surface.clone();
        let selected = self.lasso.selection();
        let release = |view: &mut Self,
                       event: &gpui::MouseUpEvent,
                       _: &mut Window,
                       cx: &mut Context<Self>| {
            if view.lasso.pointer_up(event.into()) {
                let selected = view.lasso.selection();
                crate::shared::log(format!(
                    "Selected: {}",
                    if selected.is_empty() {
                        "none".to_owned()
                    } else {
                        selected.join(", ")
                    }
                ));
            }
            cx.notify();
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("lasso-shapes")
                    .role(Role::Group)
                    .aria_label("Shapes")
                    .track_focus(&self.focus)
                    .relative()
                    .overflow_hidden()
                    .w(px(280.))
                    .h(px(200.))
                    .bg(colors.surface_2)
                    .child(
                        canvas(
                            move |bounds, _, _| surface.set(bounds.into()),
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children(SHAPES.map(|(name, x, y, round)| {
                        let active =
                            selected.iter().any(|key| key == name) || self.lasso.touches(name);
                        div()
                            .absolute()
                            .left(px(x as f32))
                            .top(px(y as f32))
                            .size(px(SIDE as f32))
                            .bg(if active { colors.ink } else { colors.muted })
                            .when(round, |shape| shape.rounded_full())
                            .when(!round, |shape| shape.rounded_sm())
                    }))
                    .children(self.lasso.style().map(|rect| {
                        div()
                            .absolute()
                            .left(px(rect.left as f32))
                            .top(px(rect.top as f32))
                            .w(px(rect.width() as f32))
                            .h(px(rect.height() as f32))
                            .border_1()
                            .border_color(colors.ink)
                            .bg(colors.ink.opacity(0.12))
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, event: &gpui::MouseDownEvent, window, cx| {
                            if view.start(event.into()) {
                                view.focus.focus(window, cx);
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                        view.lasso.pointer_move(event.into());
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(release))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(release))
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                        if view.lasso.key_down(&event.keystroke) {
                            window.prevent_default();
                            cx.notify();
                        }
                    })),
            )
            .child(div().text_sm().child(format!(
                "Selected: {}",
                if selected.is_empty() {
                    "none".to_owned()
                } else {
                    selected.join(", ")
                },
            )))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-lasso", cx, |_, cx| Shapes {
        lasso: create_lasso(Vec::new(), LassoOptions::default()),
        surface: Rc::default(),
        focus: cx.focus_handle().tab_stop(true),
    })
}
