use super::{bind_drag_dial as dial, bind_drag_scrub as scrub};
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, KeyDownEvent, Pixels, Point, Render, Role,
    Subscription, Window, canvas, div, prelude::*,
};
use gpui_ui_sdk::drag_and_drop::{
    BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd, PointerSample,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Scrub,
    Dial,
}

fn angle(center: Point<Pixels>, position: Point<Pixels>) -> Option<f32> {
    let delta = position - center;
    let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
    (dx.hypot(dy) >= 12.).then(|| dy.atan2(dx).to_degrees())
}

struct Turn {
    from: f32,
    level: f32,
    last: Option<f32>,
}

pub(super) struct Meter {
    example: Example,
    value: f32,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    turn: Option<Turn>,
    pub(super) locked: bool,
    binding: DragBinding,
    _activation: Subscription,
    focus: FocusHandle,
}

impl Meter {
    fn press(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if self.example == Example::Dial {
            self.turn = Some(Turn {
                from: self.value,
                level: self.value,
                last: angle(self.bounds.get().center(), position),
            });
            cx.notify();
        }
    }

    fn moved(&mut self, sample: PointerSample) {
        match self.example {
            Example::Scrub => {
                self.value = (self.value + f32::from(sample.movement_x) / 2.)
                    .clamp(0., 100.)
                    .round()
            }
            Example::Dial => {
                let Some(turn) = self.turn.as_mut() else {
                    return;
                };
                let next = angle(self.bounds.get().center(), gpui::point(sample.x, sample.y));
                if let (Some(last), Some(now)) = (turn.last, next) {
                    let delta = (now - last + 540.) % 360. - 180.;
                    turn.level = (turn.level + delta / dial::SWEEP * 100.).clamp(0., 100.);
                    self.value = turn.level.round();
                }
                turn.last = next;
            }
        }
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = match event.keystroke.key.as_str() {
            "left" | "down" => -1.,
            "right" | "up" => 1.,
            "pageup" if self.example == Example::Dial => 10.,
            "pagedown" if self.example == Example::Dial => -10.,
            "home" if self.example == Example::Dial => -100.,
            "end" if self.example == Example::Dial => 100.,
            _ => return,
        };
        self.value = (self.value + delta).clamp(0., 100.);
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for Meter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = self.bounds.clone();
        let owner = cx.weak_entity();
        let label = match self.example {
            Example::Dial => "Volume",
            Example::Scrub => "Opacity",
        };
        let handle = div()
            .id("drag-handle")
            .debug_selector(|| "drag-handle".to_owned())
            .role(Role::Slider)
            .aria_label(label)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .aria_numeric_value(self.value.into())
            .track_focus(&self.focus)
            .tab_stop(true)
            .relative()
            .when(self.example == Example::Dial, |s| s.cursor_grab())
            .when(self.turn.is_some(), |s| s.cursor_move())
            .child(
                canvas(move |rect, _, _| bounds.set(rect), |_, (), _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(self.binding.touch_handle(move |event, window, cx| {
                owner
                    .update(cx, |this, cx| this.press(event.start_position, window, cx))
                    .is_ok()
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    if !window.default_prevented()
                        && !window.last_input_was_touch()
                        && this.binding.press(event)
                    {
                        this.press(event.position, window, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(Self::keydown));
        let body = match self.example {
            Example::Dial => dial::layout(handle, self.value),
            Example::Scrub => scrub::layout(handle, self.value, self.locked, cx),
        };
        self.binding.keyboard(body.child(self.binding.listener()))
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: example == Example::Dial,
                lock: example == Example::Scrub,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut Meter, _, _window, _cx| {
                #[cfg(target_family = "wasm")]
                if !this.locked
                    && let Some(input) = this.binding.pointer_lock_input()
                {
                    crate::request_pointer_lock(input, _window, _cx);
                }
                !this.locked
            },
            |this, sample, _, cx| {
                this.moved(sample);
                cx.notify();
            },
            |this, end, _, cx| {
                if let Some(turn) = this.turn.take() {
                    if matches!(end, DragEnd::Canceled(..)) {
                        this.value = turn.from;
                    }
                    cx.notify();
                }
            },
        );
        Meter {
            example,
            value: match example {
                Example::Dial => 40.,
                Example::Scrub => 50.,
            },
            bounds: Default::default(),
            turn: None,
            locked: false,
            binding,
            _activation: activation,
            focus: cx.focus_handle().tab_stop(true),
        }
    })
}
