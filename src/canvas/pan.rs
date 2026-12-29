use super::{CanvasViewport, ViewportChange};
use crate::layout::Point;
use gpui::{
    Context, Div, ElementId, FocusHandle, InteractiveElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Stateful, Styled, Window, canvas,
};
use std::{cell::Cell, rc::Rc};

struct PanBinding {
    button: Rc<Cell<Option<MouseButton>>>,
    _activation: gpui::Subscription,
    _focus: gpui::Subscription,
    _release: gpui::Subscription,
}

pub(super) fn screen(position: gpui::Point<gpui::Pixels>) -> Point {
    Point {
        x: position.x.into(),
        y: position.y.into(),
    }
}

impl CanvasViewport {
    /// Lets middle-button and Space+primary-button presses pan from any child.
    ///
    /// Use a stable ID distinct from the surface's ID. The supplied focus handle
    /// identifies the surface. `takes_space` identifies focused descendants
    /// that use Space for editing or activation since GPUI exposes no DOM roles
    /// on the focused handle.
    #[doc(alias = "bindPan")]
    #[allow(clippy::too_many_arguments)]
    pub fn bind_pan<T: 'static>(
        element: Stateful<Div>,
        id: impl Into<ElementId>,
        focus: &FocusHandle,
        viewport: fn(&mut T) -> &mut Self,
        takes_space: impl Fn(&T, &Window) -> bool + 'static,
        changed: fn(&mut T, Option<ViewportChange>, &mut Context<T>),
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Stateful<Div> {
        let owner = cx.weak_entity();
        let active = window.use_keyed_state(id, cx, |window, cx| {
            let button = Rc::new(Cell::new(None));
            let active = button.clone();
            let blur = owner.clone();
            let leave = owner.clone();
            let release = owner.clone();
            PanBinding {
                button,
                _activation: cx.observe_window_activation(window, move |_, window, cx| {
                    if !window.is_window_active() {
                        active.set(None);
                        let _ = blur.update(cx, |view, cx| {
                            viewport(view).cancel();
                            cx.notify();
                        });
                    }
                }),
                _focus: window.on_focus_out(focus, cx, move |_, _, cx| {
                    let _ = leave.update(cx, |view, cx| {
                        viewport(view).set_space_held(false);
                        cx.notify();
                    });
                }),
                _release: cx.on_release(move |_, cx| {
                    let _ = release.update(cx, |view, cx| {
                        viewport(view).cancel();
                        cx.notify();
                    });
                }),
            }
        });
        let button = active.read(cx).button.clone();
        let pressed = button.clone();
        let keyboard = button.clone();
        let move_view = owner.clone();
        element
            .on_key_down(
                cx.listener(move |view, event: &gpui::KeyDownEvent, window, cx| {
                    let modifiers = event.keystroke.modifiers;
                    if event.keystroke.key == "escape" && keyboard.take().is_some() {
                        viewport(view).cancel();
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    if event.keystroke.key == "space"
                        && !modifiers.modified()
                        && !window.default_prevented()
                        && !takes_space(view, window)
                    {
                        viewport(view).set_space_held(true);
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .on_key_up(cx.listener(move |view, event: &gpui::KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" && viewport(view).space_held {
                    viewport(view).set_space_held(false);
                    cx.notify();
                }
            }))
            .capture_any_mouse_down(
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    let viewport = viewport(view);
                    if pressed.get().is_none()
                        && (event.button == MouseButton::Middle
                            || (event.button == MouseButton::Left && viewport.space_held))
                        && viewport.pointer_down(0, screen(event.position), true)
                    {
                        window.prevent_default();
                        pressed.set(Some(event.button));
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, (), window, _| {
                        let moved = move_view.clone();
                        let released = owner.clone();
                        let moving = button.clone();
                        let ending = button.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                            if !phase.capture() {
                                return;
                            }
                            let Some(pressed) = moving.get() else { return };
                            let _ = moved.update(cx, |view, cx| {
                                if event.pressed_button == Some(pressed) {
                                    let delta = viewport(view).pointer_move(
                                        gpui::PlatformInput::MouseMove(event.clone()),
                                    );
                                    changed(view, delta, cx);
                                    cx.stop_propagation();
                                } else {
                                    moving.set(None);
                                    viewport(view).cancel();
                                    cx.notify();
                                }
                            });
                        });
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                            if phase.capture() && ending.get() == Some(event.button) {
                                ending.set(None);
                                let _ = released.update(cx, |view, cx| {
                                    if viewport(view).pointer_up(0) {
                                        cx.stop_propagation();
                                    }
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}
