//! Keep a result alive between a touch press, a targetless blur and the tap.
use super::*;
use gpui::{
    DispatchPhase, Hitbox, HitboxBehavior, MouseDownEvent, MouseUpEvent, ScrollEvent,
    TouchDragEvent, TouchPhase,
};

#[derive(Debug)]
pub(super) struct Press {
    session: u64,
    held: Option<Task<()>>,
}

impl Combobox {
    pub(super) fn hold_touch_blur(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(press) = &mut self.touch_press else {
            return false;
        };
        let session = press.session;
        if self.popup.session() != session {
            return false;
        }
        self.popup.hold_content_blur(true);
        press.held = Some(cx.spawn_in(window, async move |combo, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            _ = combo.update_in(cx, |combo, window, cx| {
                if combo.popup.session() == session {
                    combo.popup.hold_content_blur(false);
                    combo.touch_press = None;
                    combo.close_if_unfocused(window, cx);
                }
            });
        }));
        true
    }

    fn finish_press(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(Press {
            session,
            held: Some(_),
        }) = self.touch_press.take()
        {
            self.popup.hold_content_blur(false);
            // The item click runs later in the same dispatch and may close
            // the popup itself, or return focus to the input. Resolve this
            // blur directly so a second press cannot inherit the first wait.
            cx.defer_in(window, move |combo, window, cx| {
                if combo.popup.session() == session {
                    combo.close_if_unfocused(window, cx);
                }
            });
        }
    }
}

// Observe the offer without claiming it. GPUI then synthesizes a mouse down/up
// for a tap or sends scroll events for a pan, preserving ordinary list scrolling.
pub(super) fn watch(owner: WeakEntity<Combobox>) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox: Hitbox, window, _| {
            let touch = owner.clone();
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || event.phase == TouchPhase::Moved {
                    return;
                }
                _ = touch.update(cx, |combo, cx| {
                    combo.finish_press(window, cx);
                    if event.phase == TouchPhase::Started
                        && hitbox.is_hovered_at(event.start_position, window)
                    {
                        combo.touch_press = Some(Press {
                            session: combo.popup.session(),
                            held: None,
                        });
                    }
                });
            });
            let release = move |window: &Window, cx: &mut App| {
                _ = owner.update(cx, |combo, cx| combo.finish_press(window, cx));
            };
            let click = release.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    click(window, cx);
                }
            });
            let down = release.clone();
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && !window.last_input_was_touch() {
                    down(window, cx);
                }
            });
            window.on_mouse_event(move |_: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    release(window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}
