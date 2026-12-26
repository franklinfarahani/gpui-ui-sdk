// Adapted from UI SDK's Create Lasso examples (Apache-2.0).
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    App, Context, FocusHandle, MouseButton, PathBuilder, Render, Role, Window, canvas, div, point,
    prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    button::Button,
    direct_manipulation::Point,
    direct_manipulation::{Move, MoveOptions, PartBounds, Pointer, Rect, create_move},
    selection::{Lasso, LassoOptions, create_lasso},
};

const PALETTE: [(&str, u32); 5] = [
    ("Yellow", 0xf2c230),
    ("Blue", 0x62b0f0),
    ("Pink", 0xf08fb0),
    ("Green", 0x7fcf8a),
    ("Violet", 0xa996f2),
];
const ITEMS: [(&str, f64, f64, f64, f64, usize); 5] = [
    ("Sun", 184., 64., 56., 56., 0),
    ("Peak", 64., 100., 120., 96., 1),
    ("Hill", 152., 132., 96., 64., 4),
    ("Ground", 52., 196., 208., 56., 3),
    ("Kite", 84., 56., 32., 40., 2),
];

struct Poster {
    lasso: Lasso,
    movement: Move,
    selected: Rc<RefCell<Vec<String>>>,
    fills: [usize; 5],
    surface: Rc<Cell<Rect>>,
    focus: FocusHandle,
    active: usize,
}

impl Poster {
    fn share_selection(&mut self) {
        self.selected.replace(self.lasso.selection().to_vec());
    }

    fn select(&mut self, keys: Vec<String>) {
        self.lasso.sync_selection(keys);
        self.share_selection();
    }

    fn bounds(&self, index: usize) -> Rect {
        let (name, _, _, width, height, _) = ITEMS[index];
        let at = self.movement.positions()[name];
        let delta = self.movement.style(name).unwrap_or_default();
        let left = at.x + delta.x;
        let top = at.y + delta.y;
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn start(&mut self, pointer: Pointer) {
        let surface = self.surface.get();
        let x = pointer.position.x - surface.left;
        let y = pointer.position.y - surface.top;
        let index = (0..ITEMS.len()).rev().find(|&index| {
            let rect = self.bounds(index);
            (rect.left..=rect.right).contains(&x) && (rect.top..=rect.bottom).contains(&y)
        });
        if let Some(index) = index {
            self.active = index;
            let name = ITEMS[index].0;
            if !self.lasso.selection().iter().any(|key| key == name) {
                let mut keys = if pointer.modifiers.shift {
                    self.lasso.selection().to_vec()
                } else {
                    Vec::new()
                };
                keys.push(name.to_owned());
                self.select(keys);
            }
            self.movement.pointer_down(pointer, name);
        } else {
            let items = (0..ITEMS.len())
                .map(|index| {
                    let rect = self.bounds(index);
                    PartBounds {
                        key: ITEMS[index].0.to_owned(),
                        rect: Rect {
                            left: surface.left + rect.left,
                            right: surface.left + rect.right,
                            top: surface.top + rect.top,
                            bottom: surface.top + rect.bottom,
                        },
                    }
                })
                .collect::<Vec<_>>();
            self.lasso.pointer_down(pointer, surface, &items);
        }
    }

    fn key(&mut self, event: &gpui::KeyDownEvent) -> bool {
        let key = &event.keystroke;
        if self.lasso.key_down(key) {
            return true;
        }
        if key.key == "escape" && self.movement.draft().is_some() {
            self.movement.cancel();
            return true;
        }
        if (key.modifiers.platform || key.modifiers.control) && key.key == "a" {
            self.select(ITEMS.iter().map(|item| item.0.to_owned()).collect());
            return true;
        }
        let name = ITEMS[self.active].0;
        if key.modifiers.alt {
            return self.movement.key_down(key, name);
        }
        match key.key.as_str() {
            "space" => {
                let mut keys = self.lasso.selection().to_vec();
                if let Some(index) = keys.iter().position(|key| key == name) {
                    keys.remove(index);
                } else {
                    keys.push(name.to_owned());
                }
                self.select(keys);
            }
            "left" | "up" => self.active = self.active.saturating_sub(1),
            "right" | "down" => self.active = (self.active + 1).min(ITEMS.len() - 1),
            _ => return false,
        }
        true
    }
}

impl Render for Poster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        let surface = self.surface.clone();
        let focus = self.focus.is_focused(window);
        let end = |view: &mut Self,
                   event: &gpui::MouseUpEvent,
                   _: &mut Window,
                   cx: &mut Context<Self>| {
            view.movement.pointer_up(event.into());
            if view.lasso.pointer_up(event.into()) {
                view.share_selection();
            }
            cx.notify();
        };
        let items = (0..ITEMS.len()).map(|index| {
            let (name, ..) = ITEMS[index];
            let color = rgb(PALETTE[self.fills[index]].1);
            let rect = self.bounds(index);
            let selected =
                self.lasso.selection().iter().any(|key| key == name) || self.lasso.touches(name);
            div()
                .id(name)
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(selected)
                .absolute()
                .left(px(rect.left as f32))
                .top(px(rect.top as f32))
                .w(px(rect.width() as f32))
                .h(px(rect.height() as f32))
                .when(selected || (focus && index == self.active), |node| {
                    node.border_1().border_color(colors.ink)
                })
                .when(index == 0, |node| node.bg(color).rounded_full())
                .when(index == 3, |node| node.bg(color))
                .when(index != 0 && index != 3, |node| {
                    node.child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| {
                                let at = |x: f32, y: f32| {
                                    point(
                                        bounds.origin.x + bounds.size.width * x,
                                        bounds.origin.y + bounds.size.height * y,
                                    )
                                };
                                let mut path = PathBuilder::fill();
                                path.move_to(at(0.5, 0.));
                                path.line_to(at(1., if index == 4 { 0.5 } else { 1. }));
                                if index == 4 {
                                    path.line_to(at(0.5, 1.));
                                }
                                path.line_to(at(0., if index == 4 { 0.5 } else { 1. }));
                                path.close();
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, color);
                                }
                            },
                        )
                        .size_full(),
                    )
                })
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("poster-fills")
                    .role(Role::Group)
                    .aria_label("Fill")
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_sm()
                    .child("Fill")
                    .children(
                        PALETTE
                            .into_iter()
                            .enumerate()
                            .map(|(index, (name, color))| {
                                crate::shared::styles::button(Button::new(), false)
                                    .bg(rgb(color))
                                    .child(name)
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        for (item, data) in ITEMS.iter().enumerate() {
                                            if view
                                                .lasso
                                                .selection()
                                                .iter()
                                                .any(|key| key == data.0)
                                            {
                                                view.fills[item] = index;
                                            }
                                        }
                                        cx.notify();
                                    }))
                            }),
                    ),
            )
            .child(
                div()
                    .id("poster-editor")
                    .role(Role::Group)
                    .aria_label("Poster editor")
                    .track_focus(&self.focus)
                    .relative()
                    .w(px(312.))
                    .h(px(278.))
                    .overflow_hidden()
                    .bg(colors.surface_2)
                    .rounded_md()
                    .child(
                        canvas(
                            move |bounds, _, _| surface.set(bounds.into()),
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_4()
                            .left(px(44.))
                            .w(px(224.))
                            .h(px(244.))
                            .bg(colors.paper)
                            .text_sm()
                            .p_2()
                            .child("Poster"),
                    )
                    .children(items)
                    .children(self.lasso.style().map(|rect| {
                        div()
                            .absolute()
                            .left(px(rect.left as f32))
                            .top(px(rect.top as f32))
                            .w(px(rect.width() as f32))
                            .h(px(rect.height() as f32))
                            .bg(colors.ink.opacity(0.12))
                            .border_1()
                            .border_color(colors.ink)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, event: &gpui::MouseDownEvent, window, cx| {
                            view.start(event.into());
                            view.focus.focus(window, cx);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|view, event: &gpui::MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            view.lasso.pointer_move(event.into());
                            view.movement.pointer_move(event.into());
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(end))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(end))
                    .on_key_down(cx.listener(|view, event: &gpui::KeyDownEvent, window, cx| {
                        if view.key(event) {
                            window.prevent_default();
                            cx.notify();
                        }
                    })),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-poster-editor", cx, |_, cx| {
        let initial = vec!["Sun".to_owned(), "Kite".to_owned()];
        let selected = Rc::new(RefCell::new(initial.clone()));
        let moving = selected.clone();
        Poster {
            lasso: create_lasso(initial, LassoOptions::default()),
            movement: create_move(
                ITEMS
                    .map(|(name, x, y, ..)| (name.to_owned(), Point { x, y }))
                    .into(),
                MoveOptions {
                    group: Some(Box::new(move |key| {
                        let selected = moving.borrow();
                        if selected.iter().any(|item| item == key) {
                            selected.clone()
                        } else {
                            vec![key.to_owned()]
                        }
                    })),
                    ..Default::default()
                },
            ),
            selected,
            fills: ITEMS.map(|item| item.5),
            surface: Rc::default(),
            focus: cx.focus_handle().tab_stop(true),
            active: 0,
        }
    })
}
