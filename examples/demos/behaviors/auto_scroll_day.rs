// Adapted from UI SDK's day schedule example (Apache-2.0).
use super::{auto_scroll::visible_slot, drag_preview_examples::preview_label, spatial_examples};
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, Pixels, Point, Render, ScrollHandle, Subscription, Window,
    canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    drag_and_drop::{
        AutoScroll, AutoScrollOptions, BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd,
        DragPreview, ScrollTarget, bind_drag_preview, create_auto_scroll,
    },
    focus::{RovingFocus, create_roving_focus},
    kernel::{Parts, commit},
    platform::{AnnounceOptions, announce},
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
const START: [usize; EVENTS.len()] = [0, 2, 3, 5, 8, 10, 12];
const SLOTS: usize = 14;

fn clock(slot: usize) -> String {
    let hour = slot + 7;
    format!(
        "{} {}",
        (hour + 11) % 12 + 1,
        if hour < 12 { "AM" } else { "PM" }
    )
}

struct Schedule {
    slots: [usize; EVENTS.len()],
    group: RovingFocus<usize>,
    parts: Parts,
    bindings: [Option<Subscription>; EVENTS.len()],
    bounds: Rc<RefCell<[Bounds<Pixels>; EVENTS.len()]>>,
    scroll: ScrollHandle,
    auto: AutoScroll,
    drag: DragBinding,
    _activation: Subscription,
    source: Option<usize>,
    target: Option<usize>,
    pointer: Point<Pixels>,
    preview: Option<DragPreview>,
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
        visible_slot(&self.scroll, SLOTS, pointer).filter(|&target| self.free(item, target))
    }

    fn move_event(
        &mut self,
        item: usize,
        target: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.slots[item] != target {
            self.slots[item] = target;
            announce(
                format!("{} moved to {}.", EVENTS[item], clock(target)),
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
            self.group.focus(Some(EVENTS[item].into()), window, cx);
            self.scroll.scroll_to_item(target);
            cx.notify();
        }
    }

    fn keydown(
        &mut self,
        item: usize,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.default_prevented() {
            return;
        }
        let keys = &event.keystroke;
        let current = self.slots[item];
        if keys.modifiers.alt {
            let target = match keys.key.as_str() {
                "up" => (0..current).rev().find(|&target| self.free(item, target)),
                "down" => (current + 1..SLOTS).find(|&target| self.free(item, target)),
                _ => return,
            };
            if let Some(target) = target {
                self.move_event(item, target, window, cx);
            }
        } else {
            let Some(part) = self.parts.get("event", EVENTS[item]) else {
                return;
            };
            let Some(moved) = self.group.keydown(event, part.focus(), false, window, cx) else {
                return;
            };
            if let Some(next) = EVENTS.iter().position(|&label| label == moved.key.as_ref()) {
                self.scroll.scroll_to_item(self.slots[next]);
            }
            cx.notify();
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl Render for Schedule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        // Join in hour order so arrow navigation reflects rescheduling.
        self.parts.begin_frame();
        let mut order: [usize; EVENTS.len()] = std::array::from_fn(|i| i);
        order.sort_by_key(|&item| self.slots[item]);
        for item in order {
            let part = self
                .parts
                .join("event", &EVENTS[item].into(), cx.entity_id(), cx);
            self.bindings[item].get_or_insert_with(|| {
                commit(&part, Rc::new(item));
                self.group.bind(part, window, cx)
            });
        }
        self.group.check();
        let events = self.group.items();
        let mut hours = div()
            .id("drag-movement")
            .debug_selector(|| "drag-movement".to_owned())
            .role(gpui::Role::List)
            .aria_label("Thursday, by the hour")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for slot in 0..SLOTS {
            let caption = clock(slot);
            let mut row = styles::row()
                .id(("schedule-hour", slot))
                .debug_selector(move || format!("day-hour-{slot}"))
                .h(px(40.))
                .flex_shrink_0()
                .pr_2()
                .role(gpui::Role::ListItem)
                .aria_label(caption.clone())
                .border_b_1()
                .border_color(colors.line)
                .when(self.target == Some(slot), |row| row.bg(colors.tint))
                .child(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .text_right()
                        .text_xs()
                        .text_color(colors.muted)
                        .child(caption.clone()),
                );
            if let Some(event) = events.iter().find(|e| self.slots[*e.props] == slot) {
                let item = *event.props;
                let tab = self.group.tab_index(event) == 0;
                let focus = event.el.focus().clone().tab_stop(tab);
                let bounds = self.bounds.clone();
                let dragging = self.source == Some(item) && self.preview.is_some();
                row = row.child(
                    div()
                        .id(("schedule-event", item))
                        .debug_selector(move || format!("day-event-{item}"))
                        .role(gpui::Role::Group)
                        .aria_label(format!("{}, {caption}", EVENTS[item]))
                        .aria_keyshortcuts("Alt+ArrowUp Alt+ArrowDown")
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_role_description("event")
                        })
                        .track_focus(&focus)
                        .tab_stop(tab)
                        .focus_visible(styles::search_focus)
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .px_3()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.ink)
                        .bg(colors.surface_2)
                        .text_sm()
                        .overflow_hidden()
                        .cursor_grab()
                        .when(dragging, |event| {
                            event
                                .bg(colors.surface_1)
                                .border_color(colors.line)
                                .text_color(colors.muted)
                        })
                        .child(div().truncate().child(EVENTS[item]))
                        .child(
                            canvas(
                                move |area, _, _| bounds.borrow_mut()[item] = area,
                                |_, (), _, _| {},
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        )
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, event, window, cx| {
                                if !window.default_prevented() && this.drag.press(event) {
                                    this.source = Some(item);
                                    this.group.pointer_down();
                                    focus.focus(window, cx);
                                    cx.notify();
                                }
                            }),
                        )
                        .on_key_down(cx.listener(move |this, event, window, cx| {
                            this.keydown(item, event, window, cx)
                        })),
                );
            }
            hours = hours.child(row);
        }
        let mut schedule = div()
            .id("day-schedule")
            .w_full()
            .h(px(320.))
            .flex()
            .flex_col()
            .rounded_lg()
            .bg(colors.surface_1)
            .child(
                styles::row()
                    .flex_none()
                    .justify_between()
                    .py_3()
                    .px_4()
                    .border_b_1()
                    .border_color(colors.line)
                    .child(
                        div()
                            .id("day-heading")
                            .role(gpui::Role::Heading)
                            .child("Thursday"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.muted)
                            .child(format!("{} events", EVENTS.len())),
                    ),
            )
            .child(hours)
            .child(self.drag.listener());
        if let Some(preview) = &self.preview
            && let Some(item) = self.source
        {
            schedule = schedule.child(preview.layer(move |bounds, window, cx| {
                preview_label(EVENTS[item].to_owned(), bounds, window, cx);
            }));
        }
        self.drag.keyboard(schedule)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let view: gpui::WeakEntity<Schedule> = cx.weak_entity();
        let auto = create_auto_scroll(AutoScrollOptions {
            edge: px(40.),
            speed: px(6.),
            on_scroll: Some(Rc::new(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.target = this.hit(this.pointer);
                    cx.notify();
                });
            })),
            ..Default::default()
        });
        let (drag, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut Schedule, _, _, _| this.source.is_some(),
            |this, sample, window, cx| {
                let Some(item) = this.source else { return };
                let pointer = gpui::point(sample.x, sample.y);
                let preview = this.preview.get_or_insert_with(|| {
                    bind_drag_preview(this.bounds.borrow()[item], sample.origin)
                });
                preview.r#move(pointer);
                this.pointer = pointer;
                this.target = this.hit(pointer);
                this.auto.update(
                    pointer,
                    Some(vec![ScrollTarget {
                        id: 0,
                        handle: this.scroll.clone(),
                        inset: Default::default(),
                    }]),
                    window,
                );
                cx.notify();
            },
            |this, end, window, cx| {
                if this.preview.take().is_some()
                    && matches!(end, DragEnd::Released(..))
                    && let Some(item) = this.source
                    && let Some(hour) = this.target
                    && this.free(item, hour)
                {
                    this.move_event(item, hour, window, cx);
                }
                this.source = None;
                this.target = None;
                this.auto.stop();
                cx.notify();
            },
        );
        Schedule {
            slots: START,
            group: create_roving_focus(spatial_examples::options("event")),
            parts: Parts::default(),
            bindings: std::array::from_fn(|_| None),
            bounds: Rc::default(),
            scroll: ScrollHandle::new(),
            auto,
            drag,
            _activation: activation,
            source: None,
            target: None,
            pointer: Point::default(),
            preview: None,
        }
    })
}
