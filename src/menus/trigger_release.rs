//! The trigger owns a single primary press. GPUI routes mouse-up through the
//! current frame, which can contain newly opened or overlapping panels.

use super::*;
use gpui::{ElementId, Hitbox, HitboxBehavior, MouseUpEvent};

#[derive(Clone, Copy, Default)]
pub(super) enum Target {
    #[default]
    Outside,
    Panel,
    Item {
        depth: usize,
        id: usize,
    },
}

pub(super) struct TriggerPress {
    opener: Option<ElementId>,
    start: Point<Pixels>,
    at: Instant,
    on_trigger: Cell<bool>,
    target: Cell<Target>,
    button: RefCell<Option<Hitbox>>,
    panel_hits: RefCell<Vec<(Hitbox, Target)>>,
}

impl TriggerPress {
    pub(super) fn new(
        event: Option<&InputEvent>,
        opener: Option<ElementId>,
        cx: &App,
    ) -> Option<Rc<Self>> {
        let Some(InputEvent::MouseDown(event)) = event else {
            return None;
        };
        Some(Rc::new(Self {
            opener,
            start: event.position,
            // GPUI 0.3 has no mouse event timestamps. Sample dispatch time
            // before any application callbacks, on the executor's clock.
            at: cx.background_executor().now(),
            on_trigger: Cell::new(false),
            target: Cell::new(Target::Outside),
            button: RefCell::default(),
            panel_hits: RefCell::default(),
        }))
    }
}

fn qualifies(elapsed: Duration, displacement: Point<Pixels>, on_trigger: bool) -> bool {
    elapsed >= Duration::from_millis(200) && (!on_trigger || displacement.magnitude() > 4.0)
}

impl MenuState {
    pub(super) fn cancel_press(&self) {
        self.press.take();
    }

    pub(super) fn unbind_opener(&self, key: &ElementId) {
        self.press
            .borrow_mut()
            .take_if(|press| press.opener.as_ref() == Some(key));
    }

    pub(super) fn measure_button(
        &self,
        key: Option<&ElementId>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        if let Some(press) = self.press.borrow().as_ref()
            && press.opener.as_ref() == key
        {
            press
                .button
                .replace(Some(window.insert_hitbox(bounds, HitboxBehavior::Normal)));
        }
    }

    pub(super) fn measure_release(
        &self,
        target: Target,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        if let Some(press) = self.press.borrow().as_ref() {
            press
                .panel_hits
                .borrow_mut()
                .push((window.insert_hitbox(bounds, HitboxBehavior::Normal), target));
        }
    }

    pub(super) fn hit_trigger(&self, event: &MouseUpEvent, key: Option<&ElementId>) {
        if event.button == MouseButton::Left
            && let Some(press) = self.press.borrow().as_ref()
            && press.opener.as_ref() == key
        {
            press.on_trigger.set(true);
        }
    }

    pub(super) fn hit(&self, event: &MouseUpEvent, target: Target) {
        if event.button == MouseButton::Left
            && let Some(press) = self.press.borrow().as_ref()
        {
            press.target.set(target);
        }
    }

    pub(super) fn watch_press(
        self: &Rc<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        // A menu entity may outlive the rendered content. Its old gesture
        // must not follow it when it mounts again.
        window.use_keyed_state(("menu-press", self.entity.entity_id()), cx, |_, cx| {
            self.cancel_press();
            let state = Rc::downgrade(self);
            cx.on_release(move |_, _| {
                if let Some(state) = state.upgrade() {
                    state.cancel_press();
                    state.outside_return.take();
                }
            })
            .detach();
        });
        let state = self.clone();
        let frame = self.clone();
        gpui::canvas(
            move |_, _, _| {
                if let Some(press) = frame.press.borrow().as_ref() {
                    press.panel_hits.borrow_mut().clear();
                }
            },
            move |_, (), window, _| {
                let down = state.clone();
                window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, _, _| {
                    if phase.capture() {
                        down.cancel_press();
                    }
                });
                let movement = state.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, _| {
                    if phase.capture() && event.pressed_button != Some(MouseButton::Left) {
                        movement.cancel_press();
                    }
                });
                let exit = state.clone();
                window.on_mouse_event(move |event: &gpui::MouseExitEvent, phase, _, _| {
                    if phase.capture() && event.pressed_button != Some(MouseButton::Left) {
                        exit.cancel_press();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    state.finish_outside_press(window, cx);
                    if event.button != MouseButton::Left {
                        return;
                    }
                    let current = state.press.borrow();
                    let Some(press) = current.as_ref() else {
                        return;
                    };
                    // GPUI suppresses hover after keydown, including the
                    // capture_any_mouse_up handlers, until the mouse moves.
                    // A held press still releases against the painted frame.
                    if window.last_input_was_keyboard() {
                        let hit = |b: &Hitbox| {
                            b.bounds.contains(&event.position)
                                && b.is_hovered_at(event.position, window)
                        };
                        press
                            .on_trigger
                            .set(press.button.borrow().as_ref().is_some_and(hit));
                        // Children prepaint before the containing panel.
                        if let Some((_, target)) =
                            press.panel_hits.borrow().iter().find(|(b, _)| hit(b))
                        {
                            press.target.set(*target);
                        }
                    }
                    let press = Rc::downgrade(press);
                    let now = cx.background_executor().now();
                    let event = event.clone();
                    let menu = state.entity.clone();
                    // Let the trigger, panel and row capture handlers report
                    // their actual GPUI hits, regardless of detached render order.
                    // A close, cancellation or newer press drops this weak token.
                    cx.defer(move |cx| {
                        if let Some(press) = press.upgrade() {
                            _ = menu.update(cx, |menu, cx| {
                                menu.state.cancel_press();
                                menu.release_trigger(&press, event, now, cx);
                            });
                        }
                    });
                });
            },
        )
        .absolute()
        .size_0()
    }
}

impl Menu {
    fn release_trigger(
        &mut self,
        press: &TriggerPress,
        event: MouseUpEvent,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        if !self.is_open()
            || !qualifies(
                now.saturating_duration_since(press.at),
                event.position - press.start,
                press.on_trigger.get(),
            )
        {
            return;
        }
        match press.target.get() {
            Target::Item { depth, id } => {
                if !matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_)) {
                    self.activate(
                        depth,
                        id,
                        MenuSource::Pointer,
                        Some(InputEvent::MouseUp(event)),
                        cx,
                    );
                }
            }
            Target::Outside
                if !press.on_trigger.get()
                    && !self
                        .menubar
                        .upgrade()
                        .is_some_and(|bar| bar.on_trigger(event.position)) =>
            {
                self.propose_close(
                    ChangeReason::TriggerRelease,
                    Some(InputEvent::MouseUp(event)),
                    None,
                    FocusReturn::Skip,
                    cx,
                );
            }
            _ => {}
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
#[test]
fn release_threshold_uses_distance_only_when_still_on_the_trigger() {
    for (x, y, moved) in [
        (0., 0., false),
        (4., 0., false),
        (5., 0., true),
        (3., 3., true),
    ] {
        let displacement = point(px(x), px(y));
        for on_trigger in [true, false] {
            assert!(!qualifies(
                Duration::from_millis(199),
                displacement,
                on_trigger
            ));
            assert_eq!(
                qualifies(Duration::from_millis(200), displacement, on_trigger),
                moved || !on_trigger
            );
        }
    }
}
