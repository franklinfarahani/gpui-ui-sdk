// Adapted from UI SDK's day schedule example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, ScrollHandle, Subscription,
    Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{
    AutoScroll, AutoScrollOptions, BindDragOptions, DragBinding, DragEnd, ScrollTarget,
    create_auto_scroll,
};
use std::{cell::RefCell, rc::Rc};

const EVENTS: [&str; 7] = [
    "Morning run",
    "Team standup",
    "Design review",
    "Lunch with Sam",
    "Dentist",
    "Pick up groceries",
    "Dinner at home",
];
const START: [usize; 7] = [0, 2, 3, 5, 8, 10, 12];
const SLOTS: usize = 14;

struct Schedule {
    slots: [usize; 7],
    focus: Vec<FocusHandle>,
    bounds: Rc<RefCell<[Bounds<Pixels>; SLOTS]>>,
    scroll: ScrollHandle,
    auto: AutoScroll,
    drag: DragBinding,
    _activation: Subscription,
    source: Option<usize>,
    target: Option<usize>,
    pointer: Point<Pixels>,
}

impl Schedule {
    fn free(&self, item: usize, target: usize) -> bool {
        self.slots
            .iter()
            .enumerate()
            .all(|(index, hour)| index == item || *hour != target)
    }

    fn hit(&self, pointer: Point<Pixels>) -> Option<usize> {
        let item = self.source?;
        self.bounds
            .borrow()
            .iter()
            .enumerate()
            .find(|(hour, bounds)| bounds.contains(&pointer) && self.free(item, *hour))
            .map(|(hour, _)| hour)
    }
}

impl Render for Schedule {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let mut schedule = styles::stack()
            .id("drag-movement")
            .debug_selector(|| "drag-movement".to_owned())
            .max_h(px(300.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for slot in 0..SLOTS {
            let hour = slot + 7;
            let caption = format!(
                "{} {}",
                (hour + 11) % 12 + 1,
                if hour < 12 { "AM" } else { "PM" }
            );
            let bounds = self.bounds.clone();
            let mut row = styles::row()
                .id(("schedule-hour", slot))
                .relative()
                .h(px(38.))
                .flex_shrink_0()
                .role(gpui::Role::Group)
                .aria_label(caption.clone())
                .when(self.target == Some(slot), |row| row.bg(colors.surface_2))
                .child(div().w(px(55.)).text_xs().child(caption))
                .child(
                    canvas(
                        move |area, _, _| bounds.borrow_mut()[slot] = area,
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
            if let Some(item) = self.slots.iter().position(|hour| *hour == slot) {
                let focus = self.focus[item].clone();
                let binding = self.drag.clone();
                row = row.child(
                    div()
                        .id(("schedule-event", item))
                        .role(gpui::Role::Button)
                        .aria_label(EVENTS[item])
                        .track_focus(&focus)
                        .tab_stop(true)
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(colors.surface_2)
                        .child(EVENTS[item])
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, event, window, cx| {
                                if binding.press(event) {
                                    this.source = Some(item);
                                    focus.focus(window, cx);
                                }
                            }),
                        )
                        .on_key_down(cx.listener(
                            move |this, event: &gpui::KeyDownEvent, window, cx| {
                                let step = match (
                                    event.keystroke.modifiers.alt,
                                    event.keystroke.key.as_str(),
                                ) {
                                    (true, "up") => -1,
                                    (true, "down") => 1,
                                    _ => return,
                                };
                                let mut next = this.slots[item] as isize + step;
                                while (0..SLOTS as isize).contains(&next)
                                    && !this.free(item, next as usize)
                                {
                                    next += step;
                                }
                                if (0..SLOTS as isize).contains(&next) {
                                    this.slots[item] = next as usize;
                                    this.scroll.scroll_to_item(next as usize);
                                    cx.notify();
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                            },
                        )),
                );
            }
            schedule = schedule.child(row);
        }
        styles::stack()
            .child("Day schedule")
            .child(schedule)
            .child(self.drag.listener())
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let view: gpui::WeakEntity<Schedule> = cx.weak_entity();
        let on_scroll = Rc::new(
            move |_: &[gpui_ui_sdk::drag_and_drop::Scrolled], window: &mut Window, _: &mut App| {
                let view = view.clone();
                window.on_next_frame(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.target = this.hit(this.pointer);
                        cx.notify();
                    });
                });
            },
        );
        let auto = create_auto_scroll(AutoScrollOptions {
            edge: px(40.),
            speed: px(6.),
            on_scroll: Some(on_scroll),
            ..Default::default()
        });
        let (drag, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: px(5.),
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut Schedule, _, _, _| this.source.is_some(),
            |this, sample, window, cx| {
                this.pointer = sample.event.position;
                this.target = this.hit(this.pointer);
                this.auto.update(
                    this.pointer,
                    Some(vec![ScrollTarget {
                        id: 0,
                        handle: this.scroll.clone(),
                        inset: Default::default(),
                    }]),
                    window,
                );
                cx.notify();
            },
            |this, end, _, cx| {
                if let DragEnd::Released(pointer) = end
                    && let Some(item) = this.source
                    && let Some(hour) = this.hit(pointer)
                {
                    this.slots[item] = hour;
                }
                this.source = None;
                this.target = None;
                this.auto.stop();
                cx.notify();
            },
        );
        Schedule {
            slots: START,
            focus: EVENTS
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            bounds: Rc::new(RefCell::new([Bounds::default(); SLOTS])),
            scroll: ScrollHandle::new(),
            auto,
            drag,
            _activation: activation,
            source: None,
            target: None,
            pointer: Point::default(),
        }
    })
}
