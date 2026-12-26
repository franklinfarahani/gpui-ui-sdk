use crate::motion::Listen;
use crate::motion::gesture::{
    VelocityOptions, VelocityTracker, create_velocity_tracker, rubber_band,
};
use gpui::{
    AnyElement, App, AppContext, Context, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource,
    SharedString, StatefulInteractiveElement, Styled, Subscription, TouchPhase, Window, accesskit,
    div, px,
};
use std::rc::Rc;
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
    /// A horizontal touchscreen pan ended.
    Touch(ScrollEvent),
}

type FullSwipe = Rc<dyn Fn(&str, SwipeSide, &SwipeRelease, &mut Window, &mut App) -> bool>;
type Disabled = Rc<dyn Fn(&str, &App) -> bool>;

/// Configures a group of rows that share one open side.
pub struct SwipeActionsOptions {
    /// Native store field for the currently open strip.
    pub key: Option<Rc<std::cell::RefCell<Option<SwipeOpen>>>>,
    /// Publishes the transient swipe offset to the owner.
    pub draft: Option<super::DraftWriter<SwipeDraft>>,
    /// Fraction of row width needed to trigger a full swipe.
    #[doc(alias = "fullSwipe")]
    pub full_swipe: f64,
    /// Runs a side's first action. True closes the row after the action.
    #[doc(alias = "onFullSwipe")]
    pub on_full_swipe: Option<FullSwipe>,
    /// Whether a row is disabled.
    pub disabled: Option<Disabled>,
}

impl std::fmt::Debug for SwipeActionsOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwipeActionsOptions")
            .field("full_swipe", &self.full_swipe)
            .finish_non_exhaustive()
    }
}

impl Default for SwipeActionsOptions {
    fn default() -> Self {
        Self {
            key: None,
            draft: None,
            full_swipe: 0.6,
            on_full_swipe: None,
            disabled: None,
        }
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
    /// Focus target on the row itself.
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
    start: Instant,
    velocity: VelocityTracker,
}

/// Shared controller for swipeable rows.
#[derive(Debug)]
pub struct SwipeActions {
    options: SwipeActionsOptions,
    open: Option<SwipeOpen>,
    draft: Option<SwipeDraft>,
    drag: Option<Drag>,
    suppress_momentum: Option<SharedString>,
    pending_touch: Option<(SharedString, Instant, Point<Pixels>)>,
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
                    if this.drag.take().is_none() {
                        return;
                    }
                    this.publish(None);
                    cx.notify();
                }
            });
        let open = options
            .key
            .as_ref()
            .and_then(|field| field.borrow().clone());
        SwipeActions {
            options,
            open,
            draft: None,
            drag: None,
            suppress_momentum: None,
            pending_touch: None,
            _activation: activation,
        }
    })
}

impl SwipeActions {
    /// Currently open row and side.
    #[must_use]
    pub fn open(&self) -> Option<&SwipeOpen> {
        self.open.as_ref()
    }

    /// Current live swipe, once horizontal movement has passed the slop.
    #[must_use]
    pub fn draft(&self) -> Option<&SwipeDraft> {
        self.draft.as_ref()
    }

    /// Current displacement in pixels for a row.
    #[must_use]
    pub fn offset(&self, row: &SwipeRow) -> f64 {
        if let Some(draft) = self.draft.as_ref().filter(|draft| draft.key == row.key) {
            return draft.x;
        }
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
        let was_open = self.open.is_some();
        self.set_open(None, cx);
        was_open
    }

    fn shown_side(&self, row: &SwipeRow) -> Option<SwipeSide> {
        self.open
            .as_ref()
            .filter(|open| open.key == row.key)
            .map(|open| open.side)
    }

    fn publish(&mut self, draft: Option<SwipeDraft>) {
        if self.draft == draft {
            return;
        }
        self.draft = draft;
        if let Some(write) = &self.options.draft {
            write(self.draft.as_ref());
        }
    }

    fn set_open(&mut self, open: Option<SwipeOpen>, cx: &mut Context<Self>) {
        self.drag = None;
        self.pending_touch = None;
        self.publish(None);
        if let Some(field) = &self.options.key {
            field.replace(open.clone());
        }
        self.open = open;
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
            || self.disabled(row, cx)
            || (row.start.width <= px(0.0) && row.end.width <= px(0.0))
        {
            return;
        }
        let mut velocity = create_velocity_tracker(VelocityOptions::default());
        velocity.add(0.0, f64::from(origin.x));
        self.drag = Some(Drag {
            row: row.clone(),
            origin,
            touch_x: touch.then(|| f64::from(origin.x)),
            width: width.max(1.0),
            from: self.offset(row),
            start: cx.background_executor().now(),
            velocity,
        });
    }

    fn movement(&mut self, row: &SwipeRow, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self
            .drag
            .as_mut()
            .filter(|drag| drag.row.key == row.key && drag.touch_x.is_none())
        else {
            return false;
        };
        if !event.dragging() {
            self.drag = None;
            self.publish(None);
            cx.notify();
            return false;
        }
        let delta = event.position - drag.origin;
        let dx = f64::from(f32::from(delta.x));
        let dy = f64::from(f32::from(delta.y));
        if self.draft.is_none() {
            if dx.hypot(dy) < SLOP {
                return false;
            }
            if dy.abs() >= dx.abs() {
                self.drag = None;
                return false;
            }
        }
        self.place(row, f64::from(event.position.x), true, cx);
        true
    }

    fn place(&mut self, row: &SwipeRow, position: f64, sample: bool, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        if sample {
            let time = cx
                .background_executor()
                .now()
                .saturating_duration_since(drag.start);
            drag.velocity.add(time.as_secs_f64() * 1000.0, position);
        }
        let dx = position - f64::from(drag.origin.x);
        let raw = drag.from + dx;
        let room = row.width(row.side(raw));
        let has_full = self.options.on_full_swipe.is_some() && room > 0.0;
        let limit = if has_full { drag.width } else { room };
        let x = raw.signum() * (raw.abs().min(limit) + rubber_band(raw.abs() - limit, drag.width));
        let full = has_full && raw.abs() >= drag.width * self.options.full_swipe;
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
        let Some(draft) = self.draft.take() else {
            if !canceled && drag.from != 0.0 {
                self.close(cx);
                return true;
            }
            return false;
        };
        if let Some(write) = &self.options.draft {
            write(None);
        }
        let side = row.side(draft.x);
        if self.disabled(row, cx)
            || (!canceled
                && draft.full
                && self
                    .options
                    .on_full_swipe
                    .as_ref()
                    .is_some_and(|callback| callback(&row.key, side, &event, window, cx)))
        {
            self.close(cx);
            return true;
        }
        let time = cx
            .background_executor()
            .now()
            .saturating_duration_since(drag.start);
        let velocity = if canceled {
            0.0
        } else {
            drag.velocity.velocity(time.as_secs_f64() * 1000.0)
        };
        let room = row.width(side);
        let opening = if velocity.abs() >= FLICK {
            velocity.signum() == draft.x.signum()
        } else {
            draft.x.abs() >= room / 2.0
        };
        let open = (opening && room > 0.0 && draft.x != 0.0).then(|| SwipeOpen {
            key: row.key.clone(),
            side,
        });
        self.set_open(open, cx);
        true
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
            if self.drag.is_some() || self.pending_touch.is_some() {
                return false;
            }
            self.suppress_momentum = None;
            if window.default_prevented() {
                return false;
            }
            if hitbox.should_handle_scroll(window) {
                let x = f64::from(event.position.x - hitbox.bounds.origin.x);
                let offset = self.offset(row);
                if x >= offset && x <= f64::from(hitbox.bounds.size.width) + offset {
                    self.pending_touch = Some((
                        row.key.clone(),
                        cx.background_executor().now(),
                        event.position,
                    ));
                }
            }
        }
        if let Some((key, start, origin)) = self.pending_touch.as_ref()
            && key == &row.key
            && event.position == *origin
            && (delta != Point::default()
                || matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled))
        {
            let (start, origin) = (*start, *origin);
            self.pending_touch = None;
            if f64::from(delta.x).abs() > f64::from(delta.y).abs()
                && matches!(event.touch_phase, TouchPhase::Started | TouchPhase::Moved)
            {
                self.pointerdown(row, f64::from(hitbox.bounds.size.width), origin, true, cx);
                if let Some(drag) = self
                    .drag
                    .as_mut()
                    .filter(|d| d.row.key == row.key && d.touch_x.is_some())
                {
                    drag.start = start;
                }
            }
        }
        let Some(drag) = self
            .drag
            .as_mut()
            .filter(|drag| drag.row.key == row.key && event.position == drag.origin)
        else {
            return self.suppress_momentum.as_ref() == Some(&row.key);
        };
        let Some(position) = &mut drag.touch_x else {
            return false;
        };
        let ending = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        if delta.x != px(0.) {
            *position += f64::from(delta.x);
            let position = *position;
            self.place(row, position, !ending, cx);
        }
        if ending {
            self.release(
                row,
                SwipeRelease::Touch(event.clone()),
                event.touch_phase == TouchPhase::Cancelled,
                window,
                cx,
            );
            self.suppress_momentum = Some(row.key.clone());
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
            self.close(cx);
            row.focus.focus(window, cx);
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
            self.close(cx);
            row.focus.focus(window, cx);
        }
        true
    }

    /// Visual translation and draft state for a row's content.
    #[must_use]
    #[doc(alias = "contentAttrs")]
    pub fn content_attrs(&self, row: &SwipeRow) -> (f64, Option<SwipeSide>, bool, bool) {
        let x = self.offset(row);
        let draft = self.draft.as_ref().filter(|draft| draft.key == row.key);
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
                        this.pointerdown(&down_row, down_width.get(), event.position, false, cx)
                    });
                }
            });
        let mut target = div()
            .id(id)
            .relative()
            .overflow_hidden()
            .track_focus(&row.focus.clone().tab_stop(true))
            .role(accesskit::Role::Group)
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
                                this.touch_pan(&pan_row, &hitbox, event, window, cx)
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
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && !bounds.contains(&event.position) {
                        let _ = outside.update(cx, |this, cx| {
                            if this.drag.is_none() && this.shown_side(&outside_row).is_some() {
                                this.close(cx);
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && motion
                            .update(cx, |this, cx| this.movement(&motion_row, event, cx))
                            .unwrap_or(false)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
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
