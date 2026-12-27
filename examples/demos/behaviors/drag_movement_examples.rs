use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, Subscription, Window, canvas,
    div, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{
    BindDragOptions, DragBinding, DragEnd, MoveKeyResult, Reorder, ReorderInput, ReorderOptions,
    create_reorder,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const FIELDS: [&str; 5] = ["Full name", "Email", "Phone", "Preferred date", "Notes"];

struct MovementDemo {
    movement: Reorder,
    focus: HashMap<String, FocusHandle>,
    geometry: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    binding: DragBinding,
    _activation: Subscription,
    active: Option<String>,
}

impl MovementDemo {
    fn place(&mut self, pointer: Point<Pixels>) {
        let order = self.movement.order().to_vec();
        let geometry = self.geometry.borrow();
        self.movement.pointer_position(
            pointer,
            false,
            order
                .iter()
                .filter_map(|item| geometry.get(item).map(|bounds| (item, *bounds))),
        );
    }
}

impl Render for MovementDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let name = "Form builder";
        let order = self.movement.order().to_vec();
        let display = styles::row()
            .id("drag-movement")
            .debug_selector(|| "drag-movement".to_owned())
            .items_start();
        let mut panel = styles::stack()
            .id(name)
            .relative()
            .w(px(140.))
            .flex_shrink_0()
            .child(name);
        let mut rows = Vec::new();
        for item in order {
            let focus = self.focus[&item].clone();
            let keyboard_focus = focus.clone();
            let geometry = self.geometry.clone();
            let measure_key = item.clone();
            let press_key = item.clone();
            let keydown_key = item.clone();
            let binding = self.binding.clone();
            let moving = self.movement.moving(&item);
            let row = div()
                .id(item.clone())
                .role(gpui::Role::Button)
                .aria_label(item.clone())
                .relative()
                .track_focus(&focus)
                .tab_stop(true)
                .min_h(px(32.))
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .p_1()
                .when(moving, |element| element.bg(colors.surface_2))
                .child(item.clone())
                .child(
                    canvas(
                        move |bounds, _, _| {
                            geometry.borrow_mut().insert(measure_key, bounds);
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        if window.default_prevented() {
                            return;
                        }
                        focus.focus(window, cx);
                        if binding.press(event) {
                            this.active = Some(press_key.clone());
                        }
                    }),
                )
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    if !keyboard_focus.is_focused(window) {
                        return;
                    }
                    let result = this.movement.keydown(event, &keydown_key, false, 1);
                    result.apply(window, cx);
                    if result != MoveKeyResult::Unhandled {
                        cx.notify();
                    }
                }));
            rows.push(row);
        }
        let rows = styles::stack()
            .id(format!("move-rows-{name}"))
            .children(rows);
        panel = panel.child(rows);
        let mut shell = styles::stack()
            .child(display.child(panel))
            .child(self.binding.listener());
        if let Some(message) = self.movement.announcement() {
            shell = shell.child(
                div()
                    .id("move-announcement")
                    .role(gpui::Role::Status)
                    .aria_label(message.to_owned())
                    .child(message.to_owned()),
            );
        }
        shell
    }
}

pub(crate) fn open(window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let order = FIELDS.map(str::to_owned).to_vec();
        let focus = order
            .iter()
            .map(|item| (item.clone(), cx.focus_handle().tab_stop(true)))
            .collect();
        let movement = create_reorder(order, ReorderOptions::default());
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: px(5.),
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut MovementDemo, _, _, _| {
                this.active
                    .as_deref()
                    .is_some_and(|active| this.movement.grab(active, ReorderInput::Pointer))
            },
            |this, sample, _, cx| {
                this.place(sample.event.position);
                cx.notify();
            },
            |this, end, _, cx| {
                if matches!(end, DragEnd::Released(_)) {
                    this.movement.drop();
                } else {
                    this.movement.cancel();
                }
                this.active = None;
                cx.notify();
            },
        );
        MovementDemo {
            movement,
            focus,
            binding,
            _activation: activation,
            geometry: Rc::default(),
            active: None,
        }
    })
}
