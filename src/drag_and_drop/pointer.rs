use crate::kernel::InputEvent;
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gpui::{
    App, Bounds, Canvas, Context, DispatchPhase, Hitbox, HitboxBehavior, InteractiveElement,
    KeyDownEvent, LongPressEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Styled, Subscription, TouchDragEvent, TouchPhase, Window, canvas,
    px,
};

/// The displacement on either axis that distinguishes a drag from a click.
#[doc(alias = "dragThreshold")]
pub const DRAG_THRESHOLD: Pixels = px(3.);

pub(crate) fn is_drag_press(event: &MouseDownEvent) -> bool {
    event.button == MouseButton::Left
}

/// Tests whether either axis has reached the standard drag threshold.
#[must_use]
pub(crate) fn is_drag(displacement: Point<Pixels>) -> bool {
    displacement.x.abs() >= DRAG_THRESHOLD || displacement.y.abs() >= DRAG_THRESHOLD
}

/// The latest pointer move and the accumulated movement since the preceding report.
#[derive(Clone, Debug)]
pub struct PointerSample {
    /// The original press position in window coordinates.
    pub origin: Point<Pixels>,
    /// The host input, preserving touch and long-press events. The lock
    /// bridge supplies virtual mouse coordinates and the host modifiers.
    pub event: InputEvent,
    /// Latest window x coordinate.
    pub x: Pixels,
    /// Latest window y coordinate.
    pub y: Pixels,
    /// Horizontal motion since the previous report.
    #[doc(alias = "movementX")]
    pub movement_x: Pixels,
    /// Vertical motion since the previous report.
    #[doc(alias = "movementY")]
    pub movement_y: Pixels,
    /// Whether the host granted relative pointer input.
    pub locked: bool,
}

/// Why a pointer binding ended.
#[derive(Clone, Debug)]
pub enum DragEnd {
    /// The left button was released or the finger lifted.
    /// The host lock bridge can report a release without a native event.
    Released(Point<Pixels>, Option<InputEvent>),
    /// Escape, window deactivation, or touch cancellation ended the capture.
    /// Carries a touch cancellation or the last known pointer input.
    Canceled(Point<Pixels>, InputEvent),
}

/// Settings for a pointer binding.
#[derive(Default)]
pub struct BindDragOptions {
    /// Ask the host to supply a pointer-lock bridge after threshold.
    pub lock: bool,
    /// Return false to decline the first movement.
    #[doc(alias = "onStart")]
    pub on_start: Option<Box<Start>>,
    /// Coalesced movement delivered once per frame.
    #[doc(alias = "onMove")]
    pub on_move: Option<Box<Move>>,
    /// Final release or cancellation.
    #[doc(alias = "onEnd")]
    pub on_end: Option<Box<End>>,
    /// Minimum displacement on either axis before the first report.
    pub threshold: Pixels,
    /// Consume Escape and cancel an active gesture.
    #[doc(alias = "cancelOnEscape")]
    pub cancel_on_escape: bool,
}

impl std::fmt::Debug for BindDragOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BindDragOptions")
            .field("threshold", &self.threshold)
            .field("lock", &self.lock)
            .field("cancel_on_escape", &self.cancel_on_escape)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DragSource {
    Mouse,
    Touch,
    TouchHold,
}

#[derive(Debug)]
struct Gesture {
    source: DragSource,
    id: usize,
    origin: Point<Pixels>,
    press_before_pickup: Option<Point<Pixels>>,
    last: Point<Pixels>,
    last_input: InputEvent,
    started: bool,
    dragged: bool,
    pending: Option<PointerSample>,
    pointer_lock: Option<PointerLockLease>,
}

type Start = dyn Fn(&InputEvent, &mut Window, &mut App) -> bool;
type Move = dyn Fn(PointerSample, &mut Window, &mut App);
type End = dyn Fn(DragEnd, &mut Window, &mut App);

type Pick = dyn Fn(&MouseMoveEvent, &mut Window, &mut App) -> Option<bool>;
type Tap = dyn Fn(InputEvent, &mut Window, &mut App);

struct Waiting {
    pick: Box<Pick>,
    tap: Box<Tap>,
}

struct Binding {
    waiting: RefCell<Option<Rc<Waiting>>>,
    preview: Rc<Cell<Option<DragPreview>>>,
    cleanup: RefCell<Option<crate::kernel::Subscription>>,
    options: BindDragOptions,
    next_id: Cell<usize>,
    swallow_release: Cell<bool>,
    gesture: RefCell<Option<Gesture>>,
    ignore_touch_tap_release: Cell<bool>,
    touch_hold_origin: Cell<Option<(Point<Pixels>, gpui::GlobalElementId)>>,
    owner_release: RefCell<Option<Subscription>>,
    start: Option<Box<Start>>,
    moved: Box<Move>,
    end: Box<End>,
}

impl std::fmt::Debug for Binding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Binding")
            .field("options", &self.options)
            .field("next_id", &self.next_id)
            .field("swallow_release", &self.swallow_release)
            .field("gesture", &self.gesture)
            .field("ignore_touch_tap_release", &self.ignore_touch_tap_release)
            .field("owner_release", &self.owner_release)
            .finish_non_exhaustive()
    }
}

/// Persistent state for a GPUI pointer binding.
#[derive(Debug, Clone)]
pub struct DragBinding(Rc<Binding>);

#[derive(Debug, Clone)]
pub(super) struct WeakDragBinding(Weak<Binding>);

impl WeakDragBinding {
    pub(super) fn upgrade(&self) -> Option<DragBinding> {
        self.0.upgrade().map(DragBinding)
    }
}

/// Creates a pointer binding. Keep it in the owning view and mount its listener
/// once alongside its handles. Moves are coalesced until the next frame.
#[must_use]
#[doc(alias = "bindDrag")]
pub fn bind_drag(mut options: BindDragOptions) -> DragBinding {
    let start = options.on_start.take();
    let moved = options
        .on_move
        .take()
        .unwrap_or_else(|| Box::new(|_, _, _| {}));
    let end = options
        .on_end
        .take()
        .unwrap_or_else(|| Box::new(|_, _, _| {}));
    DragBinding::new(options, start, moved, end)
}

#[cfg(test)]
pub(crate) fn test_drag(
    options: BindDragOptions,
    on_start: impl Fn(&InputEvent, &mut Window, &mut App) -> bool + 'static,
    on_move: impl Fn(PointerSample, &mut Window, &mut App) + 'static,
    on_end: impl Fn(DragEnd, &mut Window, &mut App) + 'static,
) -> DragBinding {
    bind_drag(BindDragOptions {
        on_start: Some(Box::new(on_start)),
        on_move: Some(Box::new(on_move)),
        on_end: Some(Box::new(on_end)),
        ..options
    })
}

impl DragBinding {
    pub(super) fn downgrade(&self) -> WeakDragBinding {
        WeakDragBinding(Rc::downgrade(&self.0))
    }

    /// Current floating geometry to paint in the host window.
    #[must_use]
    pub fn preview(&self) -> Option<DragPreview> {
        self.0.preview.get()
    }
    pub(super) fn on_release(&self, cleanup: crate::kernel::Subscription) {
        self.0.cleanup.replace(Some(cleanup));
    }
    pub(super) fn set_preview(&mut self, preview: Rc<Cell<Option<DragPreview>>>) {
        Rc::get_mut(&mut self.0)
            .expect("fresh drag binding")
            .preview = preview;
    }

    /// Creates a binding with no first-move guard. With a zero threshold,
    /// Escape can cancel from the press when enabled.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
    fn without_start(
        options: BindDragOptions,
        on_move: impl Fn(PointerSample, &mut Window, &mut App) + 'static,
        on_end: impl Fn(DragEnd, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(options, None, on_move, on_end)
    }

    fn new(
        options: BindDragOptions,
        start: Option<Box<Start>>,
        on_move: impl Fn(PointerSample, &mut Window, &mut App) + 'static,
        on_end: impl Fn(DragEnd, &mut Window, &mut App) + 'static,
    ) -> Self {
        DragBinding(Rc::new(Binding {
            waiting: RefCell::default(),
            preview: Rc::default(),
            cleanup: RefCell::default(),
            options,
            next_id: Cell::new(0),
            swallow_release: Cell::new(false),
            gesture: RefCell::default(),
            ignore_touch_tap_release: Cell::new(false),
            touch_hold_origin: Cell::new(None),
            owner_release: RefCell::default(),
            start,
            moved: Box::new(on_move),
            end: Box::new(on_end),
        }))
    }
}

struct PointerLockLease(Option<Box<dyn FnOnce()>>);

impl std::fmt::Debug for PointerLockLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PointerLockLease").finish_non_exhaustive()
    }
}

impl Drop for PointerLockLease {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

/// Bridge from a platform's pointer lock and relative mouse events to a GPUI drag.
/// Platform callbacks must deliver events on the GPUI window thread.
#[derive(Debug, Clone)]
pub struct PointerLockInput {
    binding: Weak<Binding>,
    gesture: usize,
}

impl PointerLockInput {
    /// Attaches a granted platform lock to this gesture. If its drag ended
    /// while the request was pending, the callback releases the stale lock
    /// immediately. Release must also be safe after external lock loss.
    pub fn granted(&self, release: impl FnOnce() + 'static) -> bool {
        let mut lease = Some(PointerLockLease(Some(Box::new(release))));
        let Some(binding) = self.binding.upgrade() else {
            return false;
        };
        let mut slot = binding.gesture.borrow_mut();
        let Some(gesture) = slot
            .as_mut()
            .filter(|gesture| gesture.id == self.gesture && gesture.pointer_lock.is_none())
        else {
            return false;
        };
        gesture.pointer_lock = lease.take();
        true
    }

    /// Reports a delta in logical window pixels. The drag's virtual position can
    /// travel beyond the window, even while the system cursor stays still.
    pub fn relative_move(
        &self,
        delta: Point<Pixels>,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(binding) = self.binding.upgrade() else {
            return;
        };
        let position = binding.gesture.borrow().as_ref().and_then(|gesture| {
            (gesture.id == self.gesture && gesture.pointer_lock.is_some())
                .then_some(gesture.last + delta)
        });
        if let Some(position) = position {
            DragBinding(binding).sample(
                position,
                InputEvent::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                }),
                window,
                cx,
            );
        }
    }

    /// Ends the drag when the host receives the release outside GPUI dispatch.
    pub fn released(&self, window: &mut Window, cx: &mut App) {
        self.finish(false, window, cx);
    }

    /// Flushes movement and cancels the drag when the host loses pointer lock.
    pub fn lost(&self, window: &mut Window, cx: &mut App) {
        self.finish(true, window, cx);
    }

    fn finish(&self, canceled: bool, window: &mut Window, cx: &mut App) {
        let Some(binding) = self.binding.upgrade() else {
            return;
        };
        let last = binding.gesture.borrow().as_ref().and_then(|gesture| {
            (gesture.id == self.gesture && gesture.pointer_lock.is_some())
                .then(|| (gesture.last, gesture.last_input.clone()))
        });
        if let Some((position, input)) = last {
            binding.swallow_release.set(true);
            let end = if canceled {
                DragEnd::Canceled(position, input)
            } else {
                DragEnd::Released(position, None)
            };
            DragBinding(binding).finish(end, window, cx);
        }
    }
}

impl DragBinding {
    /// Creates a binding for entity callbacks and subscribes to window blur.
    /// Store the returned subscription with the view for as long as it is mounted.
    pub fn for_view<T: 'static>(
        options: BindDragOptions,
        window: &mut Window,
        cx: &Context<T>,
        on_start: impl Fn(&mut T, &InputEvent, &mut Window, &mut Context<T>) -> bool + 'static,
        on_move: impl Fn(&mut T, PointerSample, &mut Window, &mut Context<T>) + 'static,
        on_end: impl Fn(&mut T, DragEnd, &mut Window, &mut Context<T>) + 'static,
    ) -> (Self, Subscription) {
        let start = cx.weak_entity();
        let moved = start.clone();
        let end = start.clone();
        let binding = Self::new(
            options,
            Some(Box::new(move |event, window, cx| {
                start
                    .update(cx, |view, cx| on_start(view, event, window, cx))
                    .unwrap_or(false)
            })),
            move |sample, window, cx| {
                let _ = moved.update(cx, |view, cx| on_move(view, sample, window, cx));
            },
            move |event, window, cx| {
                let _ = end.update(cx, |view, cx| on_end(view, event, window, cx));
            },
        );
        let weak = Rc::downgrade(&binding.0);
        let subscription = cx.observe_window_activation(window, move |_, window, cx| {
            if !window.is_window_active() {
                let weak = weak.clone();
                let id = weak.upgrade().and_then(|binding| {
                    binding.touch_hold_origin.set(None);
                    binding.gesture.borrow().as_ref().map(|g| g.id)
                });
                window.defer(cx, move |window, cx| {
                    if let Some(binding) = weak.upgrade()
                        && id.is_some_and(|id| {
                            binding
                                .gesture
                                .borrow()
                                .as_ref()
                                .is_some_and(|g| g.id == id)
                        })
                    {
                        DragBinding(binding).cancel(window, cx);
                    }
                });
            }
        });
        let weak = Rc::downgrade(&binding.0);
        binding
            .0
            .owner_release
            .replace(Some(cx.on_release(move |_, _| {
                if let Some(binding) = weak.upgrade() {
                    DragBinding(binding).stop();
                }
            })));
        (binding, subscription)
    }

    /// Starts tracking a primary-button press. Use this from a dedicated handle
    /// when its callback must select the item being dragged.
    #[must_use]
    pub fn press(&self, event: &MouseDownEvent) -> bool {
        is_drag_press(event)
            && self.begin(
                DragSource::Mouse,
                event.position,
                InputEvent::MouseDown(event.clone()),
            )
    }

    /// Waits for a move to choose between a drag and ordinary scrolling.
    /// Return None to wait, Some(false) to yield or Some(true) to follow from
    /// that move. A release while waiting is a tap and leaves the click intact.
    #[doc(alias = "startOnMove")]
    #[must_use]
    pub fn start_on_move(
        &self,
        event: &MouseDownEvent,
        pick: impl Fn(&MouseMoveEvent, &mut Window, &mut App) -> Option<bool> + 'static,
        on_tap: impl Fn(InputEvent, &mut Window, &mut App) + 'static,
    ) -> bool {
        if !self.press(event) {
            return false;
        }
        if let Some(gesture) = self.0.gesture.borrow_mut().as_mut() {
            gesture.started = false;
        }
        self.0.waiting.replace(Some(Rc::new(Waiting {
            pick: Box::new(pick),
            tap: Box::new(on_tap),
        })));
        true
    }

    // Both Swipe Actions and Toast attach the binding to the active press.
    // Keep entity access outside gesture borrows, including the final flush.
    pub(crate) fn swipe<T: 'static>(
        down: &MouseDownEvent,
        cx: &Context<T>,
        pick: impl Fn(&mut T, Point<Pixels>, &mut Context<T>) -> Option<bool> + 'static,
        moved: impl Fn(&mut T, Point<Pixels>, &mut Context<T>) + 'static,
        release: impl Fn(&mut T, Point<Pixels>, InputEvent, &mut Window, &mut Context<T>) + 'static,
        tap: impl Fn(&mut T, InputEvent, &mut Context<T>) + 'static,
    ) -> Option<Self> {
        let moving = cx.weak_entity();
        let ending = moving.clone();
        let picking = moving.clone();
        let tapping = moving.clone();
        let binding = bind_drag(BindDragOptions {
            on_move: Some(Box::new(move |sample, _, cx| {
                let _ = moving.update(cx, |this, cx| {
                    moved(this, gpui::point(sample.x, sample.y), cx)
                });
            })),
            on_end: Some(Box::new(move |end, window, cx| {
                if let DragEnd::Released(position, Some(event)) = end {
                    let _ =
                        ending.update(cx, |this, cx| release(this, position, event, window, cx));
                }
            })),
            ..Default::default()
        });
        binding
            .start_on_move(
                down,
                move |event, _, cx| {
                    picking
                        .update(cx, |this, cx| pick(this, event.position, cx))
                        .unwrap_or(Some(false))
                },
                move |event, _, cx| {
                    let _ = tapping.update(cx, |this, cx| tap(this, event, cx));
                },
            )
            .then_some(binding)
    }

    pub(crate) fn take_pending(&self) -> Option<PointerSample> {
        self.0.gesture.borrow_mut().as_mut()?.pending.take()
    }

    // Rows can appear or disappear between the press and the release. Look
    // up the current gesture at dispatch, without retaining its owner.
    pub(crate) fn listen_for_swipe(
        window: &mut Window,
        current: impl Fn(&mut App) -> Option<Self> + 'static,
    ) {
        let current = Rc::new(current);
        let moving = current.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase.capture()
                && !window.last_input_was_touch()
                && let Some(binding) = moving(cx)
            {
                binding.motion(event, window, cx);
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase.capture()
                && event.button == MouseButton::Left
                && !window.last_input_was_touch()
                && let Some(binding) = current(cx)
                && binding.finish(
                    DragEnd::Released(event.position, Some(InputEvent::MouseUp(event.clone()))),
                    window,
                    cx,
                )
            {
                window.prevent_default();
                cx.stop_propagation();
            }
        });
    }

    fn begin(&self, source: DragSource, position: Point<Pixels>, input: InputEvent) -> bool {
        let mut slot = self.0.gesture.borrow_mut();
        if slot.is_some() {
            return false;
        }
        let id = self.0.next_id.get().wrapping_add(1);
        self.0.next_id.set(id);
        if source == DragSource::Mouse {
            self.0.swallow_release.set(false);
        }
        *slot = Some(Gesture {
            id,
            source,
            origin: position,
            press_before_pickup: None,
            last: position,
            last_input: input,
            started: self.0.options.threshold == px(0.) && self.0.start.is_none(),
            dragged: false,
            pending: None,
            pointer_lock: None,
        });
        true
    }

    /// Gets a gesture-specific input bridge once the standard drag threshold
    /// is reached. Request platform lock then and call `PointerLockInput::granted`
    /// when the host confirms it. A refused request leaves ordinary GPUI input active.
    #[must_use]
    pub fn pointer_lock_input(&self) -> Option<PointerLockInput> {
        if !self.0.options.lock {
            return None;
        }
        let slot = self.0.gesture.borrow();
        let gesture = slot
            .as_ref()
            .filter(|gesture| gesture.source == DragSource::Mouse && gesture.dragged)?;
        Some(PointerLockInput {
            binding: Rc::downgrade(&self.0),
            gesture: gesture.id,
        })
    }

    /// Adds the primary-button press handler to an element.
    pub fn handle<E: InteractiveElement>(&self, element: E) -> E {
        let binding = self.clone();
        element.on_mouse_down(MouseButton::Left, move |event, window, _| {
            if !window.default_prevented() && !window.last_input_was_touch() {
                let _ = binding.press(event);
            }
        })
    }

    /// Adds an absolute, full-size touch surface to a dedicated drag handle.
    /// Mount it as a child of the handle and mount [`Self::listener`] alongside it.
    /// The press callback can select the item, focus its handle, or decline the
    /// gesture to leave native tapping and panning available. An accepted touch
    /// is reserved for this drag even if it lifts before the movement threshold.
    pub fn touch_handle(
        &self,
        on_press: impl Fn(&TouchDragEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Canvas<Hitbox> {
        let weak = Rc::downgrade(&self.0);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble
                        && event.phase == TouchPhase::Started
                        && !window.default_prevented()
                        && hitbox.is_hovered_at(event.start_position, window)
                        && let Some(binding) = weak.upgrade()
                        && DragBinding(binding.clone()).source().is_none()
                        && on_press(event, window, cx)
                        && DragBinding(binding).begin(
                            DragSource::Touch,
                            event.start_position,
                            InputEvent::TouchDrag(event.clone()),
                        )
                    {
                        window.prevent_default();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Adds a touch handle that picks up after GPUI recognizes a long press.
    /// Mount this inside the handle alongside [`Self::listener`]. Short taps
    /// and pans before pickup retain GPUI's normal click and scroll behavior.
    pub fn touch_hold_handle(
        &self,
        on_pickup: impl Fn(&LongPressEvent, &mut Window, &mut App) -> bool + 'static,
    ) -> Canvas<Hitbox> {
        let weak = Rc::downgrade(&self.0);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                let handle = window.with_global_id("drag-touch-hold".into(), |id, _| id.clone());
                let pressed_handle = handle.clone();
                let presses = weak.clone();
                let press_hitbox = hitbox.clone();
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, _| {
                    if phase == DispatchPhase::Bubble
                        && event.phase == TouchPhase::Started
                        && !window.default_prevented()
                        && press_hitbox.is_hovered_at(event.start_position, window)
                        && let Some(binding) = presses.upgrade()
                        && binding.gesture.borrow().is_none()
                    {
                        binding
                            .touch_hold_origin
                            .set(Some((event.start_position, pressed_handle.clone())));
                    }
                });
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.phase != TouchPhase::Started
                        || window.default_prevented()
                        || !hitbox.is_hovered_at(event.start_position, window)
                    {
                        return;
                    }
                    let Some(binding) = weak.upgrade() else {
                        return;
                    };
                    if binding.touch_hold_origin.take()
                        != Some((event.start_position, handle.clone()))
                        || binding.gesture.borrow().is_some()
                        || !on_pickup(event, window, cx)
                    {
                        return;
                    }
                    let binding = DragBinding(binding);
                    let input = InputEvent::LongPress(event.clone());
                    if binding.begin(DragSource::TouchHold, event.start_position, input.clone()) {
                        let id = binding.0.next_id.get();
                        if binding.start_gesture(id, event.position, &input, window, cx) {
                            window.prevent_default();
                        }
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Mounts window-wide mouse and touch movement and release listeners.
    /// Insert this in the focused view's element tree on each render.
    #[must_use]
    pub fn listener(&self) -> Canvas<()> {
        let weak = Rc::downgrade(&self.0);
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moves = weak.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(binding) = moves.upgrade()
                    {
                        DragBinding(binding).motion(event, window, cx);
                    }
                });
                let touches = weak.clone();
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(binding) = touches.upgrade()
                    {
                        if event.phase == TouchPhase::Started {
                            binding.touch_hold_origin.set(None);
                        }
                        DragBinding(binding).touch(
                            DragSource::Touch,
                            InputEvent::TouchDrag(event.clone()),
                            event.phase,
                            event.position,
                            window,
                            cx,
                        );
                    }
                });
                let holds = weak.clone();
                window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(binding) = holds.upgrade()
                    {
                        DragBinding(binding).touch(
                            DragSource::TouchHold,
                            InputEvent::LongPress(event.clone()),
                            event.phase,
                            event.position,
                            window,
                            cx,
                        );
                    }
                });
                let presses = weak.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(binding) = presses.upgrade()
                    {
                        let binding = DragBinding(binding);
                        if window.last_input_was_touch() {
                            binding.0.ignore_touch_tap_release.set(true);
                        } else if matches!(binding.source(), None | Some(DragSource::Mouse)) {
                            binding.0.swallow_release.set(false);
                            binding.cancel(window, cx);
                        }
                    }
                });
                let releases = weak.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(binding) = releases.upgrade()
                        && !binding.ignore_touch_tap_release.replace(false)
                        && (binding.swallow_release.replace(false)
                            || (DragBinding(binding.clone()).source() == Some(DragSource::Mouse)
                                && DragBinding(binding.clone()).finish(
                                    DragEnd::Released(
                                        lock_position(&binding).unwrap_or(event.position),
                                        Some(InputEvent::MouseUp(event.clone())),
                                    ),
                                    window,
                                    cx,
                                )))
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .absolute()
        .size(px(0.))
    }

    /// Installs Escape handling on the focus path of the drag handles.
    pub fn keyboard<E: InteractiveElement>(&self, element: E) -> E {
        let binding = self.clone();
        element.capture_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape"
                && binding.0.options.cancel_on_escape
                && binding
                    .0
                    .gesture
                    .borrow()
                    .as_ref()
                    .is_some_and(|g| g.started)
            {
                if binding.source() == Some(DragSource::Mouse) {
                    let dragged = binding
                        .0
                        .gesture
                        .borrow()
                        .as_ref()
                        .is_some_and(|g| g.dragged);
                    binding.0.swallow_release.set(dragged);
                }
                binding.cancel(window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
        })
    }

    /// Cancels the gesture, flushing a pending move before reporting the end.
    /// Call this on window deactivation.
    pub fn cancel(&self, window: &mut Window, cx: &mut App) {
        self.0.touch_hold_origin.set(None);
        let last = self
            .0
            .gesture
            .borrow()
            .as_ref()
            .map(|g| (g.last, g.last_input.clone()));
        if let Some((last, input)) = last {
            self.finish(DragEnd::Canceled(last, input), window, cx);
        }
    }

    /// Clears capture and pending work without firing any more callbacks.
    pub fn stop(&self) {
        let gesture = self.0.gesture.borrow_mut().take();
        self.0.swallow_release.set(false);
        self.0.ignore_touch_tap_release.set(false);
        self.0.touch_hold_origin.set(None);
        drop(gesture);
        self.0.waiting.take();
        self.0.cleanup.take();
    }

    pub(super) fn source(&self) -> Option<DragSource> {
        self.0
            .gesture
            .borrow()
            .as_ref()
            .map(|gesture| gesture.source)
    }

    fn touch(
        &self,
        source: DragSource,
        input: InputEvent,
        phase: TouchPhase,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.source() != Some(source) {
            return;
        }
        match phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => self.sample(position, input, window, cx),
            TouchPhase::Ended => {
                self.finish(DragEnd::Released(position, Some(input)), window, cx);
            }
            TouchPhase::Cancelled => {
                self.finish(DragEnd::Canceled(position, input), window, cx);
            }
        }
    }

    fn motion(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        if self.source() != Some(DragSource::Mouse) || lock_position(&self.0).is_some() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.finish(
                DragEnd::Released(event.position, Some(InputEvent::MouseMove(event.clone()))),
                window,
                cx,
            );
            return;
        }
        self.sample(
            event.position,
            InputEvent::MouseMove(event.clone()),
            window,
            cx,
        );
    }

    fn sample(
        &self,
        position: Point<Pixels>,
        input: InputEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((id, origin, started)) = self
            .0
            .gesture
            .borrow()
            .as_ref()
            .map(|gesture| (gesture.id, gesture.origin, gesture.started))
        else {
            return;
        };
        let displacement = position - origin;
        let waiting = self.0.waiting.borrow().clone();
        if let Some(waiting) = waiting {
            let InputEvent::MouseMove(event) = &input else {
                return;
            };
            let Some(picked) = (waiting.pick)(event, window, cx) else {
                return;
            };
            let mut slot = self.0.gesture.borrow_mut();
            let Some(gesture) = slot.as_mut().filter(|g| g.id == id) else {
                return;
            };
            self.0.waiting.take();
            if picked {
                gesture.press_before_pickup = Some(origin);
                gesture.origin = position;
                gesture.last = position;
                gesture.last_input = input;
                gesture.started = self.0.options.threshold == px(0.) && self.0.start.is_none();
            } else {
                slot.take();
            }
            return;
        }
        if !started {
            let threshold = self.0.options.threshold;
            if displacement.x.abs() < threshold && displacement.y.abs() < threshold {
                return;
            }
            if !self.start_gesture(id, position, &input, window, cx) {
                return;
            }
        }
        let mut slot = self.0.gesture.borrow_mut();
        let Some(gesture) = slot.as_mut().filter(|gesture| gesture.id == id) else {
            return;
        };
        gesture.dragged |= is_drag(displacement);
        let delta = position - gesture.last;
        gesture.last = position;
        gesture.last_input = input.clone();
        if let Some(sample) = gesture.pending.as_mut() {
            sample.event = input;
            sample.movement_x += delta.x;
            sample.movement_y += delta.y;
            sample.x = position.x;
            sample.y = position.y;
            sample.locked = gesture.pointer_lock.is_some();
            return;
        }
        gesture.pending = Some(PointerSample {
            event: input,
            origin: gesture.origin,
            x: position.x,
            y: position.y,
            movement_x: delta.x,
            movement_y: delta.y,
            locked: gesture.pointer_lock.is_some(),
        });
        let id = gesture.id;
        let weak = Rc::downgrade(&self.0);
        window.on_next_frame(move |window, cx| {
            if let Some(binding) = weak.upgrade() {
                let sample = binding
                    .gesture
                    .borrow_mut()
                    .as_mut()
                    .filter(|g| g.id == id)
                    .and_then(|g| g.pending.take());
                if let Some(sample) = sample {
                    (binding.moved)(sample, window, cx);
                }
            }
        });
    }

    fn start_gesture(
        &self,
        id: usize,
        position: Point<Pixels>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        {
            let mut slot = self.0.gesture.borrow_mut();
            let Some(gesture) = slot.as_mut().filter(|gesture| gesture.id == id) else {
                return false;
            };
            gesture.started = true;
            gesture.dragged |= is_drag(position - gesture.origin);
        }
        let accepted = self
            .0
            .start
            .as_ref()
            .is_none_or(|start| start(event, window, cx));
        let mut slot = self.0.gesture.borrow_mut();
        if accepted {
            slot.as_ref().is_some_and(|gesture| gesture.id == id)
        } else {
            let rejected = slot.take_if(|gesture| gesture.id == id);
            drop(slot);
            drop(rejected);
            false
        }
    }

    fn finish(&self, end: DragEnd, window: &mut Window, cx: &mut App) -> bool {
        let Some(gesture) = self.0.gesture.borrow_mut().take() else {
            return false;
        };
        let waiting = self.0.waiting.take();
        if let Some(waiting) = waiting {
            if let DragEnd::Released(_, Some(event)) = end {
                (waiting.tap)(event, window, cx);
            }
            return false;
        }
        if let Some(pending) = gesture.pending {
            (self.0.moved)(pending, window, cx);
        }
        drop(gesture.pointer_lock);
        let dragged = gesture.dragged
            || matches!(end, DragEnd::Released(position, _) if
            gesture.press_before_pickup.is_some_and(|press| {
                is_drag(position - press) && !is_drag(position - gesture.origin)
            }));
        (self.0.end)(end, window, cx);
        dragged
    }
}

fn lock_position(binding: &Binding) -> Option<Point<Pixels>> {
    let slot = binding.gesture.borrow();
    let gesture = slot.as_ref()?;
    gesture.pointer_lock.as_ref()?;
    Some(gesture.last)
}

/// The window-space geometry of a drag preview.
#[derive(Clone, Copy, Debug)]
pub struct DragPreview {
    /// Number of items carried by this preview, for painting a group badge.
    pub count: usize,
    /// Current window-space bounds of the floating copy, absent after removal.
    pub el: Option<Bounds<Pixels>>,
    grab_offset: Point<Pixels>,
}

/// Creates a floating preview with the source's original bounds and grab offset.
#[must_use]
#[doc(alias = "bindDragPreview")]
pub fn bind_drag_preview(bounds: Bounds<Pixels>, pointer: Point<Pixels>) -> DragPreview {
    DragPreview {
        el: Some(bounds),
        count: 1,
        grab_offset: pointer - bounds.origin,
    }
}

impl DragPreview {
    /// Sets the latest pointer position.
    pub fn r#move(&mut self, pointer: Point<Pixels>) {
        if let Some(bounds) = &mut self.el {
            bounds.origin = pointer - self.grab_offset;
        }
    }

    /// Removes the preview from the next paint.
    pub fn remove(&mut self) {
        self.el = None;
    }

    /// Draws an inert preview at its window-space bounds. Mount at the window
    /// root to escape scroll clipping and drop the layer to remove the preview.
    pub fn layer(
        self,
        paint: impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> impl gpui::IntoElement {
        gpui::deferred(
            canvas(
                |_, _, _| (),
                move |_, (), window, cx| {
                    if let Some(bounds) = self.el {
                        paint(bounds, window, cx)
                    }
                },
            )
            .absolute()
            .size(px(0.)),
        )
        .with_priority(usize::MAX)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drag_and_drop")))]
mod tests {
    use super::*;
    use gpui::{Context, Render, TestAppContext, div, point, prelude::*};

    struct HandleView {
        binding: DragBinding,
        log: Rc<RefCell<Vec<&'static str>>>,
    }

    impl Render for HandleView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let log = self.log.clone();
            div().size_full().child(self.binding.listener()).child(
                self.binding
                    .handle(div().id("handle").size(px(20.)))
                    .on_click(move |_, _, _| log.borrow_mut().push("click")),
            )
        }
    }

    #[gpui::test]
    fn native_preview_paints_at_the_pointer_without_owning_hits_or_accessibility(
        cx: &mut TestAppContext,
    ) {
        struct PreviewView {
            preview: DragPreview,
            clicks: Rc<Cell<usize>>,
            paints: Rc<RefCell<Vec<Bounds<Pixels>>>>,
        }

        impl Render for PreviewView {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let clicks = self.clicks.clone();
                let paints = self.paints.clone();
                div()
                    .size_full()
                    .child(
                        div()
                            .id("underlying-action")
                            .size(px(100.))
                            .role(gpui::Role::Button)
                            .aria_label("Underlying action")
                            .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                    )
                    .child(self.preview.layer(move |bounds, window, _| {
                        paints.borrow_mut().push(bounds);
                        window.paint_quad(gpui::fill(bounds, gpui::rgb(0xA04020)));
                    }))
            }
        }

        let clicks = Rc::new(Cell::new(0));
        let paints = Rc::new(RefCell::new(Vec::new()));
        let source = Bounds::new(point(px(5.), px(8.)), gpui::size(px(30.), px(20.)));
        let (view, cx) = cx.add_window_view(|_, _| PreviewView {
            preview: bind_drag_preview(source, point(px(10.), px(12.))),
            clicks: clicks.clone(),
            paints: paints.clone(),
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        assert_eq!(paints.borrow().last(), Some(&source));
        assert_eq!(view.read_with(cx, |view, _| view.preview.el), Some(source));
        view.update(cx, |view, cx| {
            view.preview.r#move(point(px(31.), px(18.)));
            cx.notify();
        });
        crate::testing::settle(cx);
        let translated = Bounds::new(point(px(26.), px(14.)), source.size);
        assert_eq!(paints.borrow().last(), Some(&translated));
        assert_eq!(
            view.read_with(cx, |view, _| view.preview.el),
            Some(translated)
        );
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let buttons: Vec<_> = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "Button")
                .collect();
            assert_eq!(buttons.len(), 1);
            assert_eq!(buttons[0]["aria"]["label"], "Underlying action");
        });
        let middle = translated.center();
        cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
        assert_eq!(clicks.get(), 1);

        view.update(cx, |view, cx| {
            view.preview.remove();
            view.preview.r#move(point(px(5.), px(5.)));
            assert!(view.preview.el.is_none());
            cx.notify();
        });
        paints.borrow_mut().clear();
        crate::testing::settle(cx);
        assert!(paints.borrow().is_empty());
    }

    #[derive(Debug, PartialEq)]
    enum TouchReport {
        Start(Pixels),
        Move(Pixels, Pixels, Pixels),
        Release(Pixels),
        Cancel(Pixels),
        Escape,
        Click,
        Scroll,
    }

    struct TouchHandleView {
        _activation: Option<Subscription>,
        binding: DragBinding,
        focus: gpui::FocusHandle,
        reports: Rc<RefCell<Vec<TouchReport>>>,
    }

    impl Render for TouchHandleView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let keys = self.reports.clone();
            let clicks = self.reports.clone();
            let scroll = self.reports.clone();
            let focus = self.focus.clone();
            self.binding.keyboard(
                div()
                    .size_full()
                    .track_focus(&self.focus)
                    .on_key_down(move |event, _, _| {
                        if event.keystroke.key == "escape" {
                            keys.borrow_mut().push(TouchReport::Escape);
                        }
                    })
                    .on_scroll(move |_, _, _| scroll.borrow_mut().push(TouchReport::Scroll))
                    .child(self.binding.listener())
                    .child(
                        self.binding.handle(
                            div()
                                .id("touch-handle")
                                .relative()
                                .size(px(20.))
                                .child(self.binding.touch_handle(move |_, window, cx| {
                                    focus.focus(window, cx);
                                    true
                                }))
                                .on_click(move |_, _, _| {
                                    clicks.borrow_mut().push(TouchReport::Click)
                                }),
                        ),
                    ),
            )
        }
    }

    fn start_position(event: &InputEvent) -> Point<Pixels> {
        match event {
            InputEvent::TouchDrag(e) => e.position,
            InputEvent::LongPress(e) => e.position,
            InputEvent::MouseMove(e) => e.position,
            _ => panic!("unexpected start event"),
        }
    }

    fn touch_binding(reports: &Rc<RefCell<Vec<TouchReport>>>) -> DragBinding {
        let starts = reports.clone();
        let moves = reports.clone();
        let ends = reports.clone();
        test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            move |event, _, _| {
                starts
                    .borrow_mut()
                    .push(TouchReport::Start(start_position(event).x));
                true
            },
            move |sample, _, _| {
                assert!(
                    matches!(&sample.event,
                        InputEvent::TouchDrag(e) if e.position.x == sample.x && e.phase == TouchPhase::Moved
                    ) || matches!(&sample.event, InputEvent::LongPress(e) if e.position.x == sample.x && e.phase == TouchPhase::Moved)
                        || matches!(&sample.event, InputEvent::MouseMove(e) if e.position.x == sample.x && e.pressed_button.is_some())
                );
                moves.borrow_mut().push(TouchReport::Move(
                    sample.origin.x,
                    sample.x,
                    sample.movement_x,
                ));
            },
            move |end, _, _| {
                ends.borrow_mut().push(match end {
                    DragEnd::Released(position, _) => TouchReport::Release(position.x),
                    DragEnd::Canceled(position, input) => {
                        assert!(matches!(
                            input,
                            InputEvent::MouseDown(_)
                                | InputEvent::MouseMove(_)
                                | InputEvent::TouchDrag(_)
                                | InputEvent::LongPress(_)
                        ));
                        TouchReport::Cancel(position.x)
                    }
                });
            },
        )
    }

    fn touch_event(id: u64, phase: TouchPhase, x: f32, y: f32) -> gpui::TouchEvent {
        gpui::TouchEvent {
            id: gpui::TouchId(id),
            phase,
            position: point(px(x), px(y)),
            ..Default::default()
        }
    }

    struct TouchHoldView {
        binding: DragBinding,
        reports: Rc<RefCell<Vec<TouchReport>>>,
    }

    impl Render for TouchHoldView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.reports.clone();
            let scrolls = self.reports.clone();
            div()
                .size_full()
                .on_scroll(move |_, _, _| scrolls.borrow_mut().push(TouchReport::Scroll))
                .child(self.binding.listener())
                .child(
                    self.binding
                        .handle(div().id("hold-handle").relative().size(px(20.)))
                        .child(self.binding.touch_hold_handle(|_, _, _| true))
                        .on_click(move |_, _, _| clicks.borrow_mut().push(TouchReport::Click)),
                )
        }
    }

    #[gpui::test]
    fn touch_hold_picks_up_at_the_native_delay_and_drags_outside_the_handle(
        app: &mut TestAppContext,
    ) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let executor = app.executor();
        let (_, cx) = app.add_window_view(|_, _| TouchHoldView {
            binding: touch_binding(&reports),
            reports: reports.clone(),
        });
        let delay = gpui::GestureTuning::default().long_press_duration;
        let tick = std::time::Duration::from_millis(1);
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        executor.advance_clock(delay - tick);
        assert!(reports.borrow().is_empty());
        executor.advance_clock(tick);
        assert_eq!(*reports.borrow(), [TouchReport::Start(px(5.))]);
        cx.simulate_event(touch_event(2, TouchPhase::Started, 6., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Ended, 6., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 40., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 42., 5.));
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Start(px(5.)),
                TouchReport::Move(px(5.), px(40.), px(35.)),
                TouchReport::Release(px(42.)),
            ]
        );

        reports.borrow_mut().clear();
        cx.simulate_event(touch_event(4, TouchPhase::Started, 5., 5.));
        executor.advance_clock(delay);
        cx.simulate_event(touch_event(4, TouchPhase::Cancelled, 5., 5.));
        assert_eq!(
            *reports.borrow(),
            [TouchReport::Start(px(5.)), TouchReport::Cancel(px(5.))]
        );
    }

    #[gpui::test]
    fn releasing_before_touch_hold_pickup_falls_back_to_a_single_click(app: &mut TestAppContext) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let executor = app.executor();
        let (_, cx) = app.add_window_view(|_, _| TouchHoldView {
            binding: touch_binding(&reports),
            reports: reports.clone(),
        });
        let delay = gpui::GestureTuning::default().long_press_duration;
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        executor.advance_clock(delay / 2);
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 7., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 7., 5.));
        executor.advance_clock(delay);
        assert_eq!(*reports.borrow(), [TouchReport::Click]);

        reports.borrow_mut().clear();
        cx.simulate_event(touch_event(2, TouchPhase::Started, 5., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Moved, 5., 60.));
        cx.simulate_event(touch_event(2, TouchPhase::Ended, 5., 60.));
        executor.advance_clock(delay);
        assert!(!reports.borrow().is_empty());
        assert!(
            reports
                .borrow()
                .iter()
                .all(|report| *report == TouchReport::Scroll)
        );
    }

    #[gpui::test]
    fn replacing_the_touch_hold_view_does_not_pick_up_the_previous_views_press(
        app: &mut TestAppContext,
    ) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let executor = app.executor();
        let (_, cx) = app.add_window_view(|_, _| TouchHoldView {
            binding: touch_binding(&reports),
            reports: reports.clone(),
        });
        let delay = gpui::GestureTuning::default().long_press_duration;
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        executor.advance_clock(delay / 2);
        cx.update(|window, app| {
            window.replace_root(app, |_, _| TouchHoldView {
                binding: touch_binding(&reports),
                reports: reports.clone(),
            });
            window.simulate_next_frame(app);
        });
        executor.advance_clock(delay);
        assert!(reports.borrow().is_empty());
        cx.simulate_event(touch_event(1, TouchPhase::Cancelled, 5., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Started, 5., 5.));
        executor.advance_clock(delay);
        assert_eq!(*reports.borrow(), [TouchReport::Start(px(5.))]);
    }

    #[gpui::test]
    fn native_touch_uses_one_finger_and_reports_threshold_then_frame_then_release(
        cx: &mut TestAppContext,
    ) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let binding = touch_binding(&reports);
        let (_, cx) = cx.add_window_view(|_, cx| TouchHandleView {
            _activation: None,
            binding: binding.clone(),
            focus: cx.focus_handle(),
            reports: reports.clone(),
        });
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 7., 5.));
        assert!(reports.borrow().is_empty());
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 9., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Started, 6., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Moved, 80., 5.));
        cx.simulate_event(touch_event(2, TouchPhase::Ended, 80., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 30., 5.));
        assert_eq!(*reports.borrow(), [TouchReport::Start(px(9.))]);
        assert!(binding.pointer_lock_input().is_none());
        cx.update(|window, app| window.simulate_next_frame(app));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 35., 5.));
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Start(px(9.)),
                TouchReport::Move(px(5.), px(30.), px(25.)),
                TouchReport::Release(px(35.)),
            ]
        );
        cx.simulate_event(touch_event(3, TouchPhase::Started, 5., 5.));
        cx.simulate_event(touch_event(3, TouchPhase::Moved, 20., 5.));
        cx.simulate_event(touch_event(3, TouchPhase::Cancelled, 21., 5.));
        assert_eq!(
            reports.borrow()[3..],
            [
                TouchReport::Start(px(20.)),
                TouchReport::Move(px(5.), px(20.), px(15.)),
                TouchReport::Cancel(px(21.)),
            ]
        );
    }

    #[gpui::test]
    fn touch_escape_only_cancels_after_threshold_and_mouse_can_click_next(cx: &mut TestAppContext) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let binding = touch_binding(&reports);
        let (_, cx) = cx.add_window_view(|_, cx| TouchHandleView {
            _activation: None,
            binding,
            focus: cx.focus_handle(),
            reports: reports.clone(),
        });
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        cx.simulate_keystrokes("escape");
        assert_eq!(*reports.borrow(), [TouchReport::Escape]);
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 25., 5.));
        cx.simulate_keystrokes("escape");
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 30., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 30., 5.));
        cx.simulate_keystrokes("escape");
        let point = point(px(5.), px(5.));
        cx.simulate_mouse_down(point, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Escape,
                TouchReport::Start(px(25.)),
                TouchReport::Move(px(5.), px(25.), px(20.)),
                TouchReport::Cancel(px(25.)),
                TouchReport::Escape,
                TouchReport::Release(px(5.)),
                TouchReport::Click,
            ]
        );
    }

    #[gpui::test]
    fn zero_threshold_without_start_guard_cancels_from_press(cx: &mut TestAppContext) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let ends = reports.clone();
        let binding = DragBinding::without_start(
            BindDragOptions {
                cancel_on_escape: true,
                ..Default::default()
            },
            |_, _, _| panic!("no input moved"),
            move |end, _, _| {
                let DragEnd::Canceled(at, _) = end else {
                    panic!("Escape must cancel the press");
                };
                ends.borrow_mut().push(TouchReport::Cancel(at.x));
            },
        );
        let (_, cx) = cx.add_window_view(|_, cx| TouchHandleView {
            _activation: None,
            binding,
            focus: cx.focus_handle(),
            reports: reports.clone(),
        });
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        cx.simulate_keystrokes("escape");
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 5., 5.));
        cx.simulate_keystrokes("escape");
        assert_eq!(
            *reports.borrow(),
            [TouchReport::Cancel(px(5.)), TouchReport::Escape]
        );
    }

    #[gpui::test]
    fn canceled_mouse_release_is_swallowed_during_a_touch_drag(cx: &mut TestAppContext) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let binding = touch_binding(&reports);
        let (_, cx) = cx.add_window_view(|_, cx| TouchHandleView {
            _activation: None,
            binding: binding.clone(),
            focus: cx.focus_handle(),
            reports: reports.clone(),
        });
        let mods = Modifiers::default();
        let origin = point(px(5.), px(5.));
        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(point(px(12.), px(5.)), MouseButton::Left, mods);
        let lock = binding.pointer_lock_input().unwrap();
        assert!(lock.granted(|| {}));
        cx.update(|window, app| lock.lost(window, app));
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 15., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 15., 5.));
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Start(px(12.)),
                TouchReport::Move(px(5.), px(12.), px(7.)),
                TouchReport::Cancel(px(12.)),
                TouchReport::Start(px(15.)),
                TouchReport::Move(px(5.), px(15.), px(10.)),
                TouchReport::Release(px(15.)),
            ]
        );
    }

    #[gpui::test]
    fn touch_tap_leaves_mouse_drag_active_and_unclaimed_touch_still_scrolls(
        cx: &mut TestAppContext,
    ) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let binding = touch_binding(&reports);
        let (_, cx) = cx.add_window_view(|_, cx| TouchHandleView {
            _activation: None,
            binding,
            focus: cx.focus_handle(),
            reports: reports.clone(),
        });
        let mods = Modifiers::default();
        cx.simulate_mouse_down(point(px(5.), px(5.)), MouseButton::Left, mods);
        cx.simulate_mouse_move(point(px(30.), px(5.)), MouseButton::Left, mods);
        cx.simulate_event(touch_event(1, TouchPhase::Started, 6., 6.));
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 6., 6.));
        assert_eq!(
            *reports.borrow(),
            [TouchReport::Start(px(30.)), TouchReport::Click]
        );
        cx.simulate_mouse_up(point(px(34.), px(5.)), MouseButton::Left, mods);
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Start(px(30.)),
                TouchReport::Click,
                TouchReport::Move(px(5.), px(30.), px(25.)),
                TouchReport::Release(px(34.)),
            ]
        );

        cx.simulate_event(touch_event(2, TouchPhase::Started, 50., 80.));
        cx.simulate_event(touch_event(2, TouchPhase::Moved, 50., 45.));
        cx.simulate_event(touch_event(2, TouchPhase::Ended, 50., 45.));
        assert!(reports.borrow().len() > 4);
        assert!(
            reports.borrow()[4..]
                .iter()
                .all(|report| *report == TouchReport::Scroll)
        );
    }

    #[gpui::test]
    fn releasing_the_touch_drag_view_discards_its_pending_move(cx: &mut TestAppContext) {
        struct Replacement;
        impl Render for Replacement {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        let reports = Rc::new(RefCell::new(Vec::new()));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let (binding, activation) = DragBinding::for_view(
                BindDragOptions {
                    threshold: DRAG_THRESHOLD,
                    cancel_on_escape: true,
                    lock: true,
                    ..Default::default()
                },
                window,
                cx,
                |view: &mut TouchHandleView, event, _, _| {
                    view.reports
                        .borrow_mut()
                        .push(TouchReport::Start(start_position(event).x));
                    true
                },
                |_, _, _, _| panic!("released view received movement"),
                |_, _, _, _| panic!("released view received a terminal event"),
            );
            TouchHandleView {
                _activation: Some(activation),
                binding,
                focus: cx.focus_handle(),
                reports: reports.clone(),
            }
        });
        let binding = cx.update(|_, app| view.read(app).binding.clone());
        cx.simulate_event(touch_event(1, TouchPhase::Started, 5., 5.));
        cx.simulate_event(touch_event(1, TouchPhase::Moved, 20., 5.));
        assert_eq!(*reports.borrow(), [TouchReport::Start(px(20.))]);
        drop(view);
        cx.update(|window, app| {
            window.replace_root(app, |_, _| Replacement);
        });
        cx.update(|window, app| {
            window.simulate_next_frame(app);
            binding.cancel(window, app);
        });
        cx.simulate_event(touch_event(1, TouchPhase::Ended, 40., 5.));
        assert_eq!(*reports.borrow(), [TouchReport::Start(px(20.))]);
        assert!(binding.press(&MouseDownEvent {
            button: MouseButton::Left,
            position: point(px(5.), px(5.)),
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }));
    }

    #[gpui::test]
    fn window_blur_flushes_the_last_move_and_cancels_once(app: &mut TestAppContext) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = app.add_window_view(|window, cx| {
            let (binding, activation) = DragBinding::for_view(
                BindDragOptions::default(),
                window,
                cx,
                |_: &mut TouchHandleView, _, _, _| true,
                |view, sample, _, _| {
                    view.reports.borrow_mut().push(TouchReport::Move(
                        sample.origin.x,
                        sample.x,
                        sample.movement_x,
                    ));
                },
                |view, end, _, _| {
                    let DragEnd::Canceled(at, _) = end else {
                        panic!("window blur must cancel the drag");
                    };
                    view.reports.borrow_mut().push(TouchReport::Cancel(at.x));
                },
            );
            TouchHandleView {
                _activation: Some(activation),
                binding,
                focus: cx.focus_handle(),
                reports: reports.clone(),
            }
        });
        let mut cx = cx.clone();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let mods = Modifiers::default();
        let origin = point(px(5.), px(5.));
        let moved = point(px(40.), px(5.));
        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(moved, MouseButton::Left, mods);

        let (_, other) = app.add_window_view(|_, _| HandleView {
            binding: DragBinding::without_start(
                BindDragOptions::default(),
                |_, _, _| {},
                |_, _, _| {},
            ),
            log: Rc::default(),
        });
        other.update(|window, _| window.activate_window());
        other.run_until_parked();
        cx.simulate_mouse_up(moved, MouseButton::Left, mods);
        cx.update(|window, app| window.simulate_next_frame(app));
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Move(px(5.), px(40.), px(35.)),
                TouchReport::Cancel(px(40.))
            ]
        );
    }

    #[gpui::test]
    fn delayed_drag_preserves_taps_yields_to_scroll_and_swallows_a_swipe(cx: &mut TestAppContext) {
        struct Swipe(DragBinding, Rc<RefCell<Vec<&'static str>>>);
        impl Render for Swipe {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let binding = self.0.clone();
                let taps = self.1.clone();
                let clicks = self.1.clone();
                div().size_full().child(binding.listener()).child(
                    div()
                        .id("swipe")
                        .size(px(100.))
                        .on_mouse_down(MouseButton::Left, move |down, _, _| {
                            let start = down.position;
                            let taps = taps.clone();
                            assert!(binding.start_on_move(
                                down,
                                move |event, _, _| {
                                    let delta = event.position - start;
                                    is_drag(delta).then(|| delta.x.abs() > delta.y.abs())
                                },
                                move |_, _, _| taps.borrow_mut().push("tap")
                            ));
                        })
                        .on_click(move |_, _, _| clicks.borrow_mut().push("click")),
                )
            }
        }
        let log = Rc::new(RefCell::new(Vec::new()));
        let ends = log.clone();
        let binding = bind_drag(BindDragOptions {
            lock: true,
            on_end: Some(Box::new(move |_, _, _| ends.borrow_mut().push("end"))),
            ..Default::default()
        });
        let (_, cx) = cx.add_window_view(|_, _| Swipe(binding.clone(), log.clone()));
        let start = point(px(4.), px(4.));
        for (x, y, up_x, expected) in [
            (6., 4., 6., &["tap", "click"][..]),
            (4., 25., 4., &["click"]),
            (25., 4., 26., &["end"]),
            (25., 4., 6., &["end", "click"]),
        ] {
            let pos = point(px(x), px(y));
            cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(pos, MouseButton::Left, Modifiers::default());
            assert!(binding.pointer_lock_input().is_none());
            cx.simulate_mouse_up(
                point(px(up_x), px(y)),
                MouseButton::Left,
                Modifiers::default(),
            );
            assert_eq!(log.take(), expected);
            assert!(binding.source().is_none());
        }
    }

    #[gpui::test]
    fn a_click_stays_a_click_and_drag_moves_coalesce_per_frame(cx: &mut TestAppContext) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let starts = log.clone();
        let moves = log.clone();
        let ends = log.clone();
        let binding = test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            move |_, _, _| {
                starts.borrow_mut().push("start");
                true
            },
            move |sample, _, _| {
                assert_eq!(sample.origin, point(px(5.), px(5.)));
                assert_eq!(
                    point(sample.movement_x, sample.movement_y),
                    point(px(65.), px(0.))
                );
                moves.borrow_mut().push("move");
            },
            move |_, _, _| ends.borrow_mut().push("end"),
        );
        let render_log = log.clone();
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding,
            log: render_log,
        });
        let start = point(px(5.), px(5.));
        let short = point(px(7.), px(5.));
        let beyond = point(px(70.), px(5.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(start, MouseButton::Left, mods);
        cx.simulate_mouse_move(short, MouseButton::Left, mods);
        cx.update(|window, app| window.simulate_next_frame(app));
        assert!(log.borrow().is_empty());
        cx.simulate_mouse_up(short, MouseButton::Left, mods);
        assert_eq!(*log.borrow(), ["end", "click"]);
        log.borrow_mut().clear();
        cx.simulate_mouse_down(start, MouseButton::Left, mods);
        cx.simulate_mouse_move(point(px(30.), px(5.)), MouseButton::Left, mods);
        cx.simulate_mouse_move(beyond, MouseButton::Left, mods);
        assert_eq!(*log.borrow(), ["start"]);
        cx.update(|window, app| window.simulate_next_frame(app));
        assert_eq!(*log.borrow(), ["start", "move"]);
        cx.simulate_mouse_up(beyond, MouseButton::Left, mods);
        assert_eq!(*log.borrow(), ["start", "move", "end"]);
    }

    #[gpui::test]
    fn a_new_primary_press_cancels_the_stale_drag_before_starting_another(cx: &mut TestAppContext) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let starts = log.clone();
        let moves = log.clone();
        let ends = log.clone();
        let binding = test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            move |event, _, _| {
                starts.borrow_mut().push(("start", start_position(event)));
                true
            },
            move |sample, _, _| {
                moves
                    .borrow_mut()
                    .push(("move", gpui::point(sample.x, sample.y)))
            },
            move |end, _, _| {
                let entry = match end {
                    DragEnd::Canceled(at, _) => ("cancel", at),
                    DragEnd::Released(at, _) => ("release", at),
                };
                ends.borrow_mut().push(entry);
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding,
            log: Rc::default(),
        });
        let mods = Modifiers::default();
        let first = point(px(5.), px(5.));
        let moved = point(px(30.), px(5.));
        let next = point(px(10.), px(10.));
        let released = point(px(40.), px(10.));
        cx.simulate_mouse_down(first, MouseButton::Right, mods);
        cx.simulate_mouse_move(moved, MouseButton::Right, mods);
        assert!(log.borrow().is_empty());
        cx.simulate_mouse_down(first, MouseButton::Left, mods);
        cx.simulate_mouse_move(moved, MouseButton::Left, mods);
        cx.simulate_mouse_down(next, MouseButton::Left, mods);
        assert_eq!(
            *log.borrow(),
            [("start", moved), ("move", moved), ("cancel", moved)]
        );
        cx.simulate_mouse_move(released, MouseButton::Left, mods);
        cx.simulate_mouse_up(released, MouseButton::Left, mods);
        assert_eq!(
            log.borrow()[3..],
            [
                ("start", released),
                ("move", released),
                ("release", released)
            ]
        );
    }

    #[gpui::test]
    fn locked_motion_uses_relative_deltas_and_loss_flushes_once(cx: &mut TestAppContext) {
        let samples = Rc::new(RefCell::new(Vec::new()));
        let ends = Rc::new(RefCell::new(Vec::new()));
        let moved = samples.clone();
        let ended = ends.clone();
        let binding = test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            |_, _, _| true,
            move |sample, _, _| moved.borrow_mut().push(sample),
            move |end, _, _| ended.borrow_mut().push(end),
        );
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding: binding.clone(),
            log: Rc::default(),
        });
        let mods = Modifiers::default();
        let start = point(px(5.), px(5.));
        let absolute = point(px(12.), px(5.));
        cx.simulate_mouse_down(start, MouseButton::Left, mods);
        cx.simulate_mouse_move(absolute, MouseButton::Left, mods);
        let released = Rc::new(Cell::new(0));
        let releases = released.clone();
        let host = binding.pointer_lock_input().unwrap();
        assert!(host.granted(move || releases.set(releases.get() + 1)));
        cx.simulate_mouse_move(point(px(180.), px(5.)), MouseButton::Left, mods);
        cx.update(|window, app| {
            host.relative_move(point(px(800.), px(0.)), mods, window, app);
            host.relative_move(
                point(px(200.), px(-3.)),
                Modifiers { alt: true, ..mods },
                window,
                app,
            );
            assert!(ends.borrow().is_empty());
            host.lost(window, app);
            host.lost(window, app);
        });
        let samples = samples.borrow();
        let last = samples.last().unwrap();
        assert!(matches!(&last.event, InputEvent::MouseMove(e) if e.modifiers.alt && last.locked));
        assert_eq!(point(last.x, last.y), point(px(1012.), px(2.)));
        let total = samples.iter().fold(Point::default(), |total, sample| {
            total + point(sample.movement_x, sample.movement_y)
        });
        assert_eq!(total, point(px(1007.), px(-3.)));
        assert!(
            matches!(ends.borrow().as_slice(), [DragEnd::Canceled(at, _)] if *at == point(last.x, last.y))
        );
        assert_eq!(released.get(), 1);
        let releases = released.clone();
        assert!(!host.granted(move || releases.set(releases.get() + 1)));
        assert_eq!(released.get(), 2);
    }

    #[gpui::test]
    fn pending_lock_preserves_absolute_input_and_cannot_attach_to_the_next_drag(
        cx: &mut TestAppContext,
    ) {
        let reports = Rc::new(RefCell::new(Vec::new()));
        let binding = touch_binding(&reports);
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding: binding.clone(),
            log: Rc::default(),
        });
        let mods = Modifiers::default();
        let at = |x| point(px(x), px(5.));
        cx.simulate_mouse_down(at(5.), MouseButton::Left, mods);
        cx.simulate_mouse_move(at(7.), MouseButton::Left, mods);
        assert!(binding.pointer_lock_input().is_none());
        cx.simulate_mouse_move(at(8.), MouseButton::Left, mods);
        let pending = binding.pointer_lock_input().unwrap();
        cx.update(|window, app| {
            pending.relative_move(at(1000.), mods, window, app);
            pending.lost(window, app);
        });
        cx.simulate_mouse_move(at(18.), MouseButton::Left, mods);
        cx.simulate_mouse_up(at(20.), MouseButton::Left, mods);
        assert_eq!(
            *reports.borrow(),
            [
                TouchReport::Start(px(8.)),
                TouchReport::Move(px(5.), px(18.), px(13.)),
                TouchReport::Release(px(20.)),
            ]
        );
        cx.simulate_mouse_down(at(5.), MouseButton::Left, mods);
        cx.simulate_mouse_move(at(8.), MouseButton::Left, mods);
        let released = Rc::new(Cell::new(false));
        let stale_release = released.clone();
        assert!(!pending.granted(move || stale_release.set(true)));
        assert!(released.get());
        cx.update(|window, app| pending.released(window, app));
        cx.simulate_mouse_up(at(9.), MouseButton::Left, mods);
        assert_eq!(
            reports.borrow()[3..],
            [
                TouchReport::Start(px(8.)),
                TouchReport::Move(px(5.), px(8.), px(3.)),
                TouchReport::Release(px(9.)),
            ]
        );
    }

    #[gpui::test]
    fn reorder_drag_uses_row_midpoints_and_drops_once(cx: &mut TestAppContext) {
        use crate::drag_and_drop::{ReorderOptions, ReorderReason, create_reorder};
        use gpui::size;

        let changes = Rc::new(RefCell::new(Vec::new()));
        let proposed = changes.clone();
        let reorder = Rc::new(RefCell::new(create_reorder(
            ["a", "b", "c", "d"].map(String::from).into(),
            ReorderOptions {
                set: Some(Box::new(move |order, change| {
                    proposed.borrow_mut().push((order.to_vec(), change.reason));
                    true
                })),
                ..Default::default()
            },
        )));
        let preview = Rc::new(RefCell::new(None));
        let pick = reorder.clone();
        let moving = reorder.clone();
        let dropping = reorder.clone();
        let tracking = preview.clone();
        let clearing = preview.clone();
        let row = |index| Bounds::new(point(px(0.), px(index * 40.)), size(px(20.), px(40.)));
        let binding = test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            move |_, _, _| pick.borrow_mut().grab_pointer("a"),
            move |sample, _, _| {
                let mut preview = tracking.borrow_mut();
                let ghost =
                    preview.get_or_insert_with(|| bind_drag_preview(row(0.), sample.origin));
                ghost.r#move(gpui::point(sample.x, sample.y));
                let rows = ["a", "b", "c", "d"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, key)| (key, row(index as f32)))
                    .chain([("removed", row(0.))]);
                moving
                    .borrow_mut()
                    .pointer_position(gpui::point(sample.x, sample.y), false, rows);
                assert_eq!(moving.borrow_mut().order(), ["b", "c", "a", "d"]);
                assert_eq!(
                    ghost.el.unwrap().origin - row(2.).origin,
                    point(px(5.), px(10.))
                );
            },
            move |end, _, _| {
                clearing.borrow_mut().take();
                match end {
                    DragEnd::Released(_, event) => dropping.borrow_mut().drop_pointer(event),
                    DragEnd::Canceled(..) => dropping.borrow_mut().cancel(),
                };
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding,
            log: Rc::default(),
        });
        let from = point(px(10.), px(15.));
        let to = point(px(15.), px(105.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(from, MouseButton::Left, mods);
        cx.simulate_mouse_move(from + point(px(0.), px(1.)), MouseButton::Left, mods);
        assert!(reorder.borrow().draft().is_none());
        cx.simulate_mouse_move(to, MouseButton::Left, mods);
        assert!(reorder.borrow().dragging("a"));
        assert!(changes.borrow().is_empty());
        cx.simulate_mouse_up(to, MouseButton::Left, mods);
        assert_eq!(
            *changes.borrow(),
            [(reorder.borrow_mut().order().to_vec(), ReorderReason::Drag)]
        );
        assert_eq!(reorder.borrow().committed(), ["b", "c", "a", "d"]);
        assert!(reorder.borrow().draft().is_none());
        assert!(preview.borrow().is_none());
    }

    #[gpui::test]
    fn cancel_before_threshold_ends_once_and_refusal_leaves_the_next_press_clear(
        cx: &mut TestAppContext,
    ) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let starts = log.clone();
        let moves = log.clone();
        let ends = log.clone();
        let accept = Rc::new(Cell::new(false));
        let accepting = accept.clone();
        let binding = test_drag(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                lock: true,
                ..Default::default()
            },
            move |_, _, _| {
                starts.borrow_mut().push("start");
                accepting.get()
            },
            move |_, _, _| moves.borrow_mut().push("move"),
            move |end, _, _| {
                ends.borrow_mut().push(match end {
                    DragEnd::Canceled(..) => "cancel",
                    DragEnd::Released(..) => "release",
                })
            },
        );
        let (_, cx) = cx.add_window_view(|_, _| HandleView {
            binding: binding.clone(),
            log: Rc::default(),
        });
        let origin = point(px(5.), px(5.));
        let beyond = point(px(30.), px(5.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.update(|window, app| binding.cancel(window, app));
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);
        assert_eq!(*log.borrow(), ["cancel"]);

        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(beyond, MouseButton::Left, mods);
        cx.update(|window, app| window.simulate_next_frame(app));
        cx.simulate_mouse_up(beyond, MouseButton::Left, mods);
        assert_eq!(*log.borrow(), ["cancel", "start"]);

        accept.set(true);
        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(beyond, MouseButton::Left, mods);
        cx.simulate_mouse_up(beyond, MouseButton::Left, mods);
        assert_eq!(
            *log.borrow(),
            ["cancel", "start", "start", "move", "release"]
        );
    }
}
