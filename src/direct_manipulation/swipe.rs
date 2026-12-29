use crate::drag_and_drop::is_drag;
use crate::motion::{
    Listen, VelocityOptions, VelocityTracker, create_velocity_tracker, rubber_band,
};
use gpui::{
    AnyElement, App, AppContext, Context, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource,
    SharedString, StatefulInteractiveElement, Styled, Subscription, TouchPhase, Window, accesskit,
    div, px,
};
use std::{borrow::Cow, rc::Rc};
use web_time::Instant;

const SLOP: f64 = 8.0;
const FLICK: f64 = 0.3;

/// Logical side where a row's actions sit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SwipeSide {
    /// Leading actions.
    #[doc(alias = "start")]
    Start,
    /// Trailing actions.
    #[doc(alias = "end")]
    End,
}

/// Row and side whose actions are open.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SwipeOpen {
    /// Stable row key.
    pub key: SharedString,
    /// Visible side.
    pub side: SwipeSide,
}

/// Live visual state of a horizontal drag.
#[derive(Clone, Debug, PartialEq)]
pub struct SwipeDraft {
    /// Stable row key.
    pub key: SharedString,
    /// Horizontal displacement in pixels, positive toward the right.
    pub x: f64,
    /// Whether releasing here can invoke the first action.
    pub full: bool,
}

/// Native input that released a swipe.
#[derive(Clone, Debug)]
pub enum SwipeRelease {
    /// The primary mouse button was released.
    Mouse(MouseUpEvent),
    /// A move with no button pressed revealed a missed release.
    MouseMove(MouseMoveEvent),
    /// A horizontal touchscreen pan ended.
    Touch(ScrollEvent),
}

type FullSwipe = Rc<dyn Fn(&str, SwipeSide, &SwipeRelease, &mut Window, &mut App) -> bool>;
type Disabled = Rc<dyn Fn(&str, &App) -> bool>;

/// Configures a group of rows that share one open side.
#[derive(Default)]
pub struct SwipeActionsOptions {
    /// Native store field for the currently open strip.
    pub key: Option<Rc<std::cell::RefCell<Option<SwipeOpen>>>>,
    /// Native store field for the transient swipe offset.
    pub draft: Option<super::DraftKey<SwipeDraft>>,
    /// Reads the fraction of row width needed to trigger a full swipe at pickup. Defaults to 0.6.
    #[doc(alias = "fullSwipe")]
    pub full_swipe: Option<Rc<dyn Fn() -> f64>>,
    /// Runs a side's first action. True closes the row after the action.
    #[doc(alias = "onFullSwipe")]
    pub on_full_swipe: Option<FullSwipe>,
    /// Whether a row is disabled.
    pub disabled: Option<Disabled>,
}

impl std::fmt::Debug for SwipeActionsOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwipeActionsOptions")
            .field("full_swipe", &self.full_swipe.is_some())
            .finish_non_exhaustive()
    }
}

/// Geometry and keyboard targets of one action strip.
#[derive(Debug, Clone, Default)]
pub struct SwipeStrip {
    /// Width of the strip in pixels.
    pub width: Pixels,
    /// Action focus handles in logical reading order.
    pub buttons: Vec<FocusHandle>,
}

/// Stable identity, focus and geometry of one swipeable row.
#[derive(Debug, Clone)]
pub struct SwipeRow {
    /// Stable row key, unique within the group.
    pub key: SharedString,
    /// Right-to-left layout direction.
    pub rtl: bool,
    /// Focus target for the row, with its tab-stop preference set by the owner.
    pub focus: FocusHandle,
    /// Leading action strip.
    pub start: SwipeStrip,
    /// Trailing action strip.
    pub end: SwipeStrip,
}

impl SwipeRow {
    fn strip(&self, side: SwipeSide) -> &SwipeStrip {
        match side {
            SwipeSide::Start => &self.start,
            SwipeSide::End => &self.end,
        }
    }

    fn sign(&self, side: SwipeSide) -> f64 {
        if (side == SwipeSide::Start) != self.rtl {
            1.0
        } else {
            -1.0
        }
    }

    fn side(&self, x: f64) -> SwipeSide {
        if (x > 0.0) != self.rtl {
            SwipeSide::Start
        } else {
            SwipeSide::End
        }
    }

    fn width(&self, side: SwipeSide) -> f64 {
        f64::from(f32::from(self.strip(side).width)).max(0.0)
    }
}

#[derive(Debug)]
struct Drag {
    row: SwipeRow,
    origin: Point<Pixels>,
    touch_x: Option<f64>,
    width: f64,
    from: f64,
    fraction: f64,
    start: Instant,
    velocity: VelocityTracker,
    last: Option<(SwipeSide, f64, bool)>,
    pickup: Option<Point<Pixels>>,
    dragged_after_pickup: bool,
}

#[derive(Debug)]
struct PendingTouch {
    drag: Drag,
    delta: Point<Pixels>,
}

/// Shared controller for swipeable rows.
#[derive(Debug)]
pub struct SwipeActions {
    options: SwipeActionsOptions,
    open: Option<SwipeOpen>,
    draft: Option<SwipeDraft>,
    drag: Option<Drag>,
    suppress_momentum: Option<(SharedString, Point<Pixels>)>,
    pending_touch: Option<PendingTouch>,
    watching_mount: bool,
    _activation: Subscription,
}

/// Creates a native swipe actions controller for a group of rows.
#[doc(alias = "createSwipeActions")]
pub fn create_swipe_actions(
    options: SwipeActionsOptions,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SwipeActions> {
    cx.new(|cx| {
        cx.on_release(|this: &mut SwipeActions, _| this.publish(None))
            .detach();
        let activation =
            cx.observe_window_activation(window, |this: &mut SwipeActions, window, cx| {
                if !window.is_window_active() {
                    this.pending_touch = None;
                    this.suppress_momentum = None;
                    if let Some(drag) = this.drag.take() {
                        this.settle(&drag.row, drag.last, None, cx);
                    }
                }
            });
        SwipeActions {
            options,
            open: None,
            draft: None,
            drag: None,
            suppress_momentum: None,
            pending_touch: None,
            watching_mount: false,
            _activation: activation,
        }
    })
}

impl SwipeActions {
    /// Currently open row and side.
    #[must_use]
    pub fn open(&self) -> Option<Cow<'_, SwipeOpen>> {
        match &self.options.key {
            Some(field) => field.borrow().clone().map(Cow::Owned),
            None => self.open.as_ref().map(Cow::Borrowed),
        }
    }

    /// Current live swipe, once horizontal movement has passed the slop.
    #[must_use]
    pub fn draft(&self) -> Option<Cow<'_, SwipeDraft>> {
        match &self.options.draft {
            Some(field) => (field.read)().map(Cow::Owned),
            None => self.draft.as_ref().map(Cow::Borrowed),
        }
    }

    /// Current displacement in pixels for a row.
    #[must_use]
    pub fn offset(&self, row: &SwipeRow) -> f64 {
        if let Some(draft) = self.draft().filter(|draft| draft.key == row.key) {
            return draft.x;
        }
        self.open_offset(row)
    }

    fn open_offset(&self, row: &SwipeRow) -> f64 {
        self.shown_side(row)
            .map_or(0.0, |side| row.sign(side) * row.width(side))
    }

    /// Whether the strip's controls should participate in focus and accessible input.
    #[must_use]
    #[doc(alias = "actionsAttrs")]
    pub fn actions_attrs(&self, row: &SwipeRow, side: SwipeSide) -> bool {
        self.shown_side(row) == Some(side)
    }

    /// Shows an available side, optionally moving focus to its first action.
    pub fn show(
        &mut self,
        row: &SwipeRow,
        side: SwipeSide,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if row.width(side) == 0.0 || self.disabled(row, cx) {
            return false;
        }
        self.set_open(
            Some(SwipeOpen {
                key: row.key.clone(),
                side,
            }),
            cx,
        );
        if focus && let Some(button) = row.strip(side).buttons.first() {
            button.focus(window, cx);
        }
        true
    }

    /// Closes the open row's actions.
    pub fn close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.open().is_none() {
            return false;
        }
        self.set_open(None, cx);
        true
    }

    /// Closes the named open row and restores focus to its content.
    /// GPUI hosts supply the mounted row because the controller has no DOM registry.
    pub fn close_with_focus(
        &mut self,
        row: &SwipeRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shown_side(row).is_none() {
            return false;
        }
        row.focus.focus(window, cx);
        self.set_open(None, cx);
        true
    }

    fn shown_side(&self, row: &SwipeRow) -> Option<SwipeSide> {
        self.open()
            .filter(|open| open.key == row.key)
            .map(|open| open.side)
    }

    fn publish(&mut self, draft: Option<SwipeDraft>) {
        if self.draft().as_deref() == draft.as_ref() {
            return;
        }
        if let Some(field) = &self.options.draft {
            (field.write)(draft.as_ref());
        } else {
            self.draft = draft;
        }
    }

    fn set_open(&mut self, open: Option<SwipeOpen>, cx: &mut Context<Self>) {
        if let Some(field) = &self.options.key {
            field.replace(open);
        } else {
            self.open = open;
        }
        self.publish(None);
        cx.notify();
    }

    fn disabled(&self, row: &SwipeRow, cx: &App) -> bool {
        self.options
            .disabled
            .as_ref()
            .is_some_and(|disabled| disabled(&row.key, cx))
    }

    /// Starts tracking a press on a measured row.
    pub fn pointerdown(
        &mut self,
        row: &SwipeRow,
        width: f64,
        origin: Point<Pixels>,
        touch: bool,
        cx: &App,
    ) {
        if self.drag.is_some()
            || (!touch && self.pending_touch.is_some())
            || self.disabled(row, cx)
            || (row.start.width <= px(0.0) && row.end.width <= px(0.0))
        {
            return;
        }
        self.drag = Some(self.press(row, width, origin, touch, cx));
    }

    fn press(
        &self,
        row: &SwipeRow,
        width: f64,
        origin: Point<Pixels>,
        touch: bool,
        cx: &App,
    ) -> Drag {
        let mut velocity = create_velocity_tracker(VelocityOptions::default());
        velocity.add(0.0, f64::from(origin.x));
        Drag {
            row: row.clone(),
            origin,
            touch_x: touch.then(|| f64::from(origin.x)),
            width: width.max(1.0),
            from: self.open_offset(row),
            fraction: self.options.full_swipe.as_ref().map_or(0.6, |read| read()),
            start: cx.background_executor().now(),
            velocity,
            last: None,
            pickup: None,
            dragged_after_pickup: false,
        }
    }

    fn watch_mount(&mut self, window: &Window, cx: &Context<Self>) {
        if self.watching_mount || (self.drag.is_none() && self.pending_touch.is_none()) {
            return;
        }
        self.watching_mount = true;
        let entity = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.watching_mount = false;
                if let Some(drag) = this
                    .drag
                    .take_if(|drag| !drag.row.focus.is_rendered(window))
                {
                    this.settle(&drag.row, drag.last, None, cx);
                }
                if this
                    .pending_touch
                    .as_ref()
                    .is_some_and(|pending| !pending.drag.row.focus.is_rendered(window))
                {
                    this.pending_touch = None;
                }
                this.watch_mount(window, cx);
            });
        });
    }

    fn movement(
        &mut self,
        row: &SwipeRow,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self
            .drag
            .as_mut()
            .filter(|drag| drag.row.key == row.key && drag.touch_x.is_none())
        else {
            return false;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            if event.pressed_button.is_none() {
                if drag.last.is_some() {
                    return self.release(
                        row,
                        SwipeRelease::MouseMove(event.clone()),
                        false,
                        window,
                        cx,
                    );
                }
                self.drag = None;
            }
            return false;
        }
        let delta = event.position - drag.origin;
        let dx = f64::from(f32::from(delta.x));
        let dy = f64::from(f32::from(delta.y));
        if let Some(pickup) = drag.pickup {
            drag.dragged_after_pickup |= is_drag(event.position - pickup);
        } else {
            if dx.hypot(dy) < SLOP {
                return false;
            }
            if dy.abs() >= dx.abs() {
                self.drag = None;
                return false;
            }
            drag.pickup = Some(event.position);
        }
        self.place(row, f64::from(event.position.x), cx);
        true
    }

    fn place(&mut self, row: &SwipeRow, position: f64, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let time = cx
            .background_executor()
            .now()
            .saturating_duration_since(drag.start);
        drag.velocity.add(time.as_secs_f64() * 1000.0, position);
        let dx = position - f64::from(drag.origin.x);
        let raw = drag.from + dx;
        let side = row.side(raw);
        let room = row.width(side);
        let has_full = self.options.on_full_swipe.is_some() && room > 0.0;
        let limit = if has_full { drag.width } else { room };
        let x = raw.signum() * (raw.abs().min(limit) + rubber_band(raw.abs() - limit, drag.width));
        let full = has_full && raw.abs() >= drag.width * drag.fraction;
        drag.last = Some((side, x, full));
        self.publish(Some(SwipeDraft {
            key: row.key.clone(),
            x,
            full,
        }));
        cx.notify();
    }

    fn release(
        &mut self,
        row: &SwipeRow,
        event: SwipeRelease,
        canceled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self
            .drag
            .as_ref()
            .is_some_and(|drag| drag.row.key == row.key)
        {
            return false;
        }
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let Some((side, _, full)) = drag.last else {
            if !canceled && drag.from != 0.0 {
                self.close(cx);
            }
            return false;
        };
        let consume = match &event {
            SwipeRelease::Mouse(up) => {
                drag.dragged_after_pickup
                    || (is_drag(up.position - drag.origin)
                        && drag
                            .pickup
                            .is_some_and(|pickup| !is_drag(up.position - pickup)))
            }
            SwipeRelease::MouseMove(_) | SwipeRelease::Touch(_) => true,
        };
        if !canceled
            && !self.disabled(row, cx)
            && full
            && self
                .options
                .on_full_swipe
                .as_ref()
                .is_some_and(|callback| callback(&row.key, side, &event, window, cx))
        {
            self.set_open(None, cx);
            return consume;
        }
        let time = cx
            .background_executor()
            .now()
            .saturating_duration_since(drag.start);
        let velocity = (!canceled).then(|| drag.velocity.velocity(time.as_secs_f64() * 1000.0));
        self.settle(row, drag.last, velocity, cx);
        consume
    }

    fn settle(
        &mut self,
        row: &SwipeRow,
        last: Option<(SwipeSide, f64, bool)>,
        speed: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        let Some((side, x, _)) = last else {
            return;
        };
        let room = row.width(side);
        let opening = match speed.filter(|speed| speed.abs() >= FLICK) {
            Some(speed) => speed.signum() == x.signum(),
            None => x.abs() >= room / 2.0,
        };
        let open =
            (!self.disabled(row, cx) && opening && room > 0.0 && x != 0.0).then(|| SwipeOpen {
                key: row.key.clone(),
                side,
            });
        self.set_open(open, cx);
    }

    fn touch_pan(
        &mut self,
        row: &SwipeRow,
        hitbox: &gpui::Hitbox,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ScrollDelta::Pixels(delta) = event.delta else {
            return false;
        };
        if event.touch_phase == TouchPhase::Started {
            if self.drag.is_some() {
                return false;
            }
            self.suppress_momentum = None;
            if self.shown_side(row).is_some()
                && !hitbox.bounds.contains(&event.position)
                && self
                    .pending_touch
                    .as_ref()
                    .is_none_or(|pending| pending.drag.origin == event.position)
            {
                self.close(cx);
            }
            if self.pending_touch.is_none()
                && !window.default_prevented()
                && hitbox.should_handle_scroll(window)
                && !self.disabled(row, cx)
            {
                let x = f64::from(event.position.x - hitbox.bounds.origin.x);
                let offset = self.offset(row);
                let width = f64::from(hitbox.bounds.size.width);
                if x >= offset
                    && x <= width + offset
                    && (row.width(SwipeSide::Start) > 0. || row.width(SwipeSide::End) > 0.)
                {
                    self.pending_touch = Some(PendingTouch {
                        drag: self.press(row, width, event.position, true, cx),
                        delta: Point::default(),
                    });
                }
            }
        }
        let ending = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let mut movement = delta;
        if let Some(pending) = self.pending_touch.as_mut()
            && pending.drag.row.key == row.key
            && pending.drag.origin == event.position
        {
            pending.delta += delta;
            movement = pending.delta;
            let dx = f64::from(movement.x);
            let dy = f64::from(movement.y);
            if ending {
                self.pending_touch = None;
                return false;
            }
            if dx.hypot(dy) < SLOP {
                return false;
            }
            let Some(pending) = self.pending_touch.take() else {
                return false;
            };
            if dx.abs() > dy.abs() {
                self.drag = Some(pending.drag);
            }
        }
        let Some(drag) = self
            .drag
            .as_mut()
            .filter(|drag| drag.row.key == row.key && event.position == drag.origin)
        else {
            return self
                .suppress_momentum
                .as_ref()
                .is_some_and(|(key, origin)| key == &row.key && *origin == event.position);
        };
        let Some(position) = &mut drag.touch_x else {
            return false;
        };
        if !ending && movement.x != px(0.) {
            *position += f64::from(movement.x);
            let position = *position;
            self.place(row, position, cx);
        }
        if ending {
            self.release(
                row,
                SwipeRelease::Touch(event.clone()),
                event.touch_phase == TouchPhase::Cancelled,
                window,
                cx,
            );
            self.suppress_momentum = Some((row.key.clone(), event.position));
        }
        true
    }

    /// Handles the keyboard command for an action row.
    pub fn keydown(
        &mut self,
        row: &SwipeRow,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.alt || modifiers.control || modifiers.platform || modifiers.shift {
            return false;
        }
        let shown = self.shown_side(row);
        if key == "escape" && shown.is_some() {
            self.close_with_focus(row, window, cx);
            return true;
        }
        let dx = match key {
            "left" => -1,
            "right" => 1,
            _ => return false,
        };
        let Some(side) = shown else {
            return self.show(row, row.side(dx as f64), true, window, cx);
        };
        let toward_content = dx as f64 == row.sign(side);
        let buttons = &row.strip(side).buttons;
        let index = buttons.iter().position(|button| button.is_focused(window));
        let logical_dx = if row.rtl { -dx } else { dx };
        let next = match index {
            Some(index) => index.checked_add_signed(logical_dx),
            None if !toward_content => Some(0),
            None => None,
        };
        if let Some(button) = next.and_then(|index| buttons.get(index)) {
            button.focus(window, cx);
        } else if toward_content {
            self.close_with_focus(row, window, cx);
        }
        true
    }

    /// Visual translation and draft state for a row's content.
    #[must_use]
    #[doc(alias = "contentAttrs")]
    pub fn content_attrs(&self, row: &SwipeRow) -> (f64, Option<SwipeSide>, bool, bool) {
        let draft = self.draft().filter(|draft| draft.key == row.key);
        let x = draft
            .as_ref()
            .map_or_else(|| self.open_offset(row), |draft| draft.x);
        (
            x,
            (x != 0.).then(|| row.side(x)),
            draft.is_some(),
            draft.is_some_and(|draft| draft.full),
        )
    }

    /// Positions the supplied actions and reports whether their controls are active.
    #[doc(alias = "bindActions")]
    pub fn bind_actions(
        &self,
        row: &SwipeRow,
        side: SwipeSide,
        actions: impl FnOnce(SwipeSide, bool) -> AnyElement,
    ) -> AnyElement {
        let strip = div().absolute().top_0().bottom_0().w(row.strip(side).width);
        let strip = if row.sign(side) > 0. {
            strip.left_0()
        } else {
            strip.right_0()
        };
        strip
            .child(actions(side, self.actions_attrs(row, side)))
            .into_any_element()
    }

    /// Builds a row and the action strip revealed underneath it. The strip renderer receives
    /// whether its controls are active, so previews can leave them outside the focus order.
    #[doc(alias = "bindRow")]
    pub fn bind_row(
        group: &Entity<Self>,
        id: impl Into<ElementId>,
        row: SwipeRow,
        content: impl IntoElement,
        actions: impl FnOnce(SwipeSide, bool) -> AnyElement,
        cx: &App,
    ) -> AnyElement {
        let this = group.read(cx);
        let (x, side, _, _) = this.content_attrs(&row);
        let visual_side = side.or_else(|| this.shown_side(&row));
        let pointer = group.downgrade();
        let key = pointer.clone();
        let key_row = row.clone();
        let down_row = row.clone();
        let width = Rc::new(std::cell::Cell::new(1.0));
        let down_width = width.clone();
        let moving = div()
            .relative()
            .left(px(x as f32))
            .w_full()
            .child(content)
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                if !window.default_prevented() {
                    let _ = pointer.update(cx, |this, cx| {
                        if window.last_input_was_touch() {
                            // GPUI synthesizes the button pair after recognizing a tap.
                            if this.drag.is_none()
                                && this.pending_touch.is_none()
                                && this.shown_side(&down_row).is_some()
                                && !this.disabled(&down_row, cx)
                            {
                                this.close(cx);
                            }
                        } else {
                            this.pointerdown(
                                &down_row,
                                down_width.get(),
                                event.position,
                                false,
                                cx,
                            );
                            this.watch_mount(window, cx);
                        }
                    });
                }
            });
        let mut target = div()
            .id(id)
            .relative()
            .overflow_hidden()
            .track_focus(&row.focus)
            .role(accesskit::Role::ListItem)
            .on_key_down(move |event, window, cx| {
                if !window.default_prevented()
                    && key
                        .update(cx, |this, cx| this.keydown(&key_row, event, window, cx))
                        .unwrap_or(false)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            });
        if let Some(side) = visual_side {
            target = target.child(this.bind_actions(&row, side, actions));
        }
        let motion = group.downgrade();
        let release = motion.clone();
        let outside = motion.clone();
        let motion_row = row.clone();
        let outside_row = row.clone();
        Listen {
            child: target.child(moving).into_any_element(),
            listener: Some(Box::new(move |hitbox, window, _| {
                let bounds = hitbox.bounds;
                let pan = motion.clone();
                let pan_row = motion_row.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.source == ScrollSource::Touch
                        && pan
                            .update(cx, |this, cx| {
                                let consumed = this.touch_pan(&pan_row, &hitbox, event, window, cx);
                                this.watch_mount(window, cx);
                                consumed
                            })
                            .unwrap_or(false)
                    {
                        if !matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                            window.prevent_default();
                        }
                        cx.stop_propagation();
                    }
                });
                width.set(f64::from(f32::from(bounds.size.width)));
                let tap = Rc::new(std::cell::Cell::new(false));
                let tap_down = tap.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    if event.button == MouseButton::Left {
                        tap_down.set(window.last_input_was_touch());
                    }
                    let _ = outside.update(cx, |this, cx| {
                        // A new primary mouse press recovers a missed release, even on a different row.
                        if event.button == MouseButton::Left
                            && !window.last_input_was_touch()
                            && let Some(drag) = this.drag.take_if(|drag| {
                                drag.touch_x.is_none() && drag.row.key == outside_row.key
                            })
                        {
                            this.settle(&outside_row, drag.last, None, cx);
                        }
                        if !bounds.contains(&event.position)
                            && this.drag.is_none()
                            && this.pending_touch.is_none()
                            && this.shown_side(&outside_row).is_some()
                        {
                            this.close(cx);
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && motion
                            .update(cx, |this, cx| this.movement(&motion_row, event, window, cx))
                            .unwrap_or(false)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && !tap.take()
                        && release
                            .update(cx, |this, cx| {
                                if this
                                    .drag
                                    .as_ref()
                                    .is_some_and(|drag| drag.touch_x.is_some())
                                {
                                    false
                                } else {
                                    this.release(
                                        &row,
                                        SwipeRelease::Mouse(event.clone()),
                                        false,
                                        window,
                                        cx,
                                    )
                                }
                            })
                            .unwrap_or(false)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
            })),
        }
        .into_any()
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "direct_manipulation")))]
mod tests {
    use super::*;
    use gpui::{Empty, Keystroke, TestAppContext, point};
    use std::cell::{Cell, RefCell};

    #[gpui::test]
    fn showing_another_row_preserves_the_active_swipe_and_its_press_fraction(
        cx: &mut TestAppContext,
    ) {
        let fraction = Rc::new(Cell::new(0.9));
        let read_fraction = fraction.clone();
        let field = Rc::new(RefCell::new(None::<SwipeDraft>));
        let read = field.clone();
        let write = field.clone();
        let full = Rc::new(Cell::new(0));
        let record = full.clone();
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        cx.update(|window, cx| {
            let group = create_swipe_actions(
                SwipeActionsOptions {
                    draft: Some(super::super::DraftKey {
                        read: Rc::new(move || read.borrow().clone()),
                        write: Rc::new(move |draft| {
                            write.replace(draft.cloned());
                        }),
                    }),
                    full_swipe: Some(Rc::new(move || read_fraction.get())),
                    on_full_swipe: Some(Rc::new(move |_, _, _, _, _| {
                        record.set(record.get() + 1);
                        true
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            group.update(cx, |group, cx| {
                let row = |key: &'static str| SwipeRow {
                    key: key.into(),
                    rtl: false,
                    focus: cx.focus_handle(),
                    start: Default::default(),
                    end: SwipeStrip {
                        width: px(80.),
                        buttons: vec![],
                    },
                };
                let a = row("a");
                let b = row("b");
                let origin = point(px(100.), px(10.));
                let end = point(px(40.), px(10.));
                group.pointerdown(&a, 100., origin, false, cx);
                fraction.set(0.1);
                assert!(group.movement(
                    &a,
                    &MouseMoveEvent {
                        position: end,
                        pressed_button: Some(MouseButton::Left),
                        ..Default::default()
                    },
                    window,
                    cx,
                ));
                assert!(!field.borrow().as_ref().unwrap().full);
                assert!(group.show(&b, SwipeSide::End, false, window, cx));
                assert!(field.borrow().is_none());
                // An owner write drives the visible draft while the active pointer
                // still settles from its own last sample.
                field.replace(Some(SwipeDraft {
                    key: b.key.clone(),
                    x: -10.,
                    full: false,
                }));
                assert_eq!(
                    group.content_attrs(&b),
                    (-10., Some(SwipeSide::End), true, false)
                );
                assert!(group.release(
                    &a,
                    SwipeRelease::Mouse(MouseUpEvent {
                        position: end,
                        button: MouseButton::Left,
                        ..Default::default()
                    }),
                    false,
                    window,
                    cx,
                ));
                assert_eq!(group.open().unwrap().key, a.key);
                assert!(field.borrow().is_none());
                assert_eq!(full.get(), 0);
            });
        });
    }

    #[gpui::test]
    fn controlled_swipe_reads_the_latest_open_row_and_rtl_traversal(cx: &mut TestAppContext) {
        let field = Rc::new(std::cell::RefCell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        cx.update(|window, cx| {
            let group = create_swipe_actions(
                SwipeActionsOptions {
                    key: Some(field.clone()),
                    ..Default::default()
                },
                window,
                cx,
            );
            group.update(cx, |group, cx| {
                let row = SwipeRow {
                    key: "a".into(),
                    rtl: true,
                    focus: cx.focus_handle(),
                    start: SwipeStrip {
                        width: px(80.),
                        buttons: vec![cx.focus_handle(), cx.focus_handle()],
                    },
                    end: Default::default(),
                };
                assert_eq!(group.offset(&row), 0.);
                field.replace(Some(SwipeOpen {
                    key: row.key.clone(),
                    side: SwipeSide::Start,
                }));
                assert_eq!(group.offset(&row), -80.);
                assert!(group.actions_attrs(&row, SwipeSide::Start));
                field.replace(None);
                assert!(!group.actions_attrs(&row, SwipeSide::Start));

                let key = |key| KeyDownEvent {
                    keystroke: Keystroke::parse(key).unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                };
                assert!(!group.keydown(&row, &key("right"), window, cx));
                assert!(group.keydown(&row, &key("left"), window, cx));
                assert_eq!(field.borrow().as_ref().unwrap().side, SwipeSide::Start);
                assert!(row.start.buttons[0].is_focused(window));
                assert!(group.keydown(&row, &key("left"), window, cx));
                assert!(row.start.buttons[1].is_focused(window));
                assert!(group.keydown(&row, &key("escape"), window, cx));
                assert!(field.borrow().is_none());
                assert!(row.focus.is_focused(window));
            });
        });
    }
}
