//! Tooltip, hover-card, and toast views for GPUI.

use crate::kernel::{ChangeSource, is_focus_from_keyboard, source_of};
use crate::motion::{VelocityTracker, create_velocity_tracker};
use gpui::{
    Anchor, AnyElement, App, Bounds, Context, EventEmitter, FocusHandle, Focusable, HitboxBehavior,
    KeyDownEvent, Pixels, Point, Role, SharedString, Subscription, Task, TouchDragEvent,
    TouchPhase, Window, anchored, deferred, div, prelude::*, px, rgb,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

mod agent;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "feedback")))]
mod parity_tests;

type ElementFactory = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// The text overlay shown by a tooltip trigger.
#[derive(Debug)]
pub struct TooltipKind;

/// An interactive overlay shown by a hover-card trigger.
#[derive(Debug)]
pub struct HoverCardKind;

/// A short description shown on pointer hover or keyboard focus.
pub type Tooltip<P = ()> = HoverOverlay<TooltipKind, P>;

/// An interactive preview that stays open while the trigger or preview is in use.
pub type HoverCard<P = ()> = HoverOverlay<HoverCardKind, P>;

type HoverContent<P> = Box<dyn Fn(Option<&P>, &mut Window, &mut App) -> AnyElement>;

type CloseHover = Box<dyn Fn(HoverReason, &mut App)>;
type ResumeHover = Box<dyn Fn(&Window, &mut App) -> bool>;

struct HoverEntry {
    id: gpui::EntityId,
    bounds: Option<Bounds<Pixels>>,
    close: CloseHover,
    resume: ResumeHover,
    suppress_hover: Box<dyn Fn(&mut App)>,
}

impl std::fmt::Debug for HoverEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoverEntry")
            .field("id", &self.id)
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

impl HoverEntry {
    fn surrounds(&self, inner: &Self) -> bool {
        self.bounds
            .zip(inner.bounds)
            .is_some_and(|(outer, inner)| strictly_encloses(outer, inner))
    }
}

fn strictly_encloses(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer != inner
        && outer.left() <= inner.left()
        && outer.top() <= inner.top()
        && outer.right() >= inner.right()
        && outer.bottom() >= inner.bottom()
}

#[derive(Debug)]
struct HoverStack {
    current: HoverEntry,
    covered: Vec<HoverEntry>,
}

#[derive(Debug, Default)]
struct TooltipWarmth {
    stacks: Vec<HoverStack>,
    closed_at: Option<Instant>,
}

/// Shared warm-up state for tooltips in the same window.
#[derive(Debug, Clone, Default)]
pub struct TooltipGroup(Rc<RefCell<TooltipWarmth>>);

#[derive(Default)]
struct WindowHoverGroups {
    tooltips: Vec<(gpui::AnyWindowHandle, Weak<RefCell<TooltipWarmth>>)>,
    cards: Vec<(gpui::AnyWindowHandle, Weak<RefCell<TooltipWarmth>>)>,
}

impl gpui::Global for WindowHoverGroups {}

impl TooltipGroup {
    fn for_window(window: gpui::AnyWindowHandle, tooltip: bool, cx: &mut App) -> Self {
        let groups = cx.default_global::<WindowHoverGroups>();
        let groups = if tooltip {
            &mut groups.tooltips
        } else {
            &mut groups.cards
        };
        groups.retain(|(_, group)| group.strong_count() > 0);
        if let Some(group) = groups
            .iter()
            .find_map(|(handle, group)| (*handle == window).then(|| group.upgrade()).flatten())
        {
            return Self(group);
        }
        let group = Self::default();
        groups.push((window, Rc::downgrade(&group.0)));
        group
    }

    fn is_warm(&self, now: Instant) -> bool {
        let state = self.0.borrow();
        !state.stacks.is_empty()
            || state
                .closed_at
                .is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(400))
    }
}

/// The last payload supplied when an overlay opened or its anchor changed.
#[derive(Debug)]
pub struct HoverPayloadChanged<P> {
    /// The payload the content renderer now receives.
    pub payload: Option<P>,
    /// What triggered the change.
    pub reason: HoverReason,
}

/// A weak handle for opening, inspecting and focusing a hover overlay.
#[derive(Debug)]
pub struct HoverController<K: 'static, P: Clone + 'static = ()>(
    gpui::WeakEntity<HoverOverlay<K, P>>,
);

impl<K: 'static, P: Clone + 'static> Clone for HoverController<K, P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<K: 'static, P: Clone + 'static> HoverController<K, P> {
    /// Reports whether the connected overlay is open.
    pub fn is_open(&self, cx: &App) -> bool {
        self.0.upgrade().is_some_and(|view| view.read(cx).is_open())
    }

    /// Returns the last supplied payload, even after the overlay closes.
    pub fn payload(&self, cx: &App) -> Option<P> {
        self.0
            .upgrade()
            .and_then(|view| view.read(cx).payload.clone())
    }

    /// Opens or updates the overlay with a payload and optional external anchor.
    /// Returns false if a hover card is disabled or the overlay has been released.
    pub fn open(&self, payload: Option<P>, anchor: Option<Bounds<Pixels>>, cx: &mut App) -> bool {
        self.0
            .update(cx, |view, cx| {
                view.show(payload, anchor, None, HoverReason::Imperative, cx)
            })
            .unwrap_or(false)
    }

    /// Sets visibility using the built-in trigger when opening.
    pub fn set_open(&self, open: bool, cx: &mut App) -> bool {
        self.0
            .update(cx, |view, cx| {
                let previous = view.open;
                view.set_open(open, cx);
                previous != view.open
            })
            .unwrap_or(false)
    }

    /// Closes the overlay and cancels any pending transition.
    pub fn close(&self, cx: &mut App) -> bool {
        self.set_open(false, cx)
    }

    /// Toggles visibility and returns whether it changed.
    pub fn toggle(&self, cx: &mut App) -> bool {
        self.set_open(!self.is_open(cx), cx)
    }

    /// Focuses the most recent trigger, or the built-in trigger on first use.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |view, cx| {
            view.last_trigger
                .as_ref()
                .unwrap_or(&view.focus)
                .focus(window, cx);
        });
    }

    /// Schedules an open from another trigger, with its bounds, focus handle and payload.
    /// Pass `TriggerFocus` for keyboard focus or `TriggerHover` for pointer entry.
    pub fn enter(
        &self,
        payload: Option<P>,
        bounds: Bounds<Pixels>,
        focus: FocusHandle,
        reason: HoverReason,
        window: &Window,
        cx: &mut App,
    ) {
        let _ = self.0.update(cx, |view, cx| {
            if view.options.disabled
                || reason == HoverReason::TriggerFocus
                    && (!is_focus_from_keyboard(window) || view.consume_restored_focus(&focus))
            {
                return;
            }
            view.external_trigger = Some(focus.clone());
            let delay = if view.open || reason == HoverReason::TriggerFocus && view.is_tooltip {
                Duration::ZERO
            } else {
                view.hover_delay(cx)
            };
            view.transition(delay, true, window, cx, move |view, _, cx| {
                view.show(payload, Some(bounds), Some(focus), reason, cx);
            });
        });
    }

    /// Ends an external trigger's hover or focus and applies the overlay's close delay.
    pub fn leave(&self, focus: &FocusHandle, window: &Window, cx: &mut App) {
        let _ = self.0.update(cx, |view, cx| {
            if view.external_trigger.as_ref() == Some(focus) {
                view.external_trigger = None;
                view.leave(HoverReason::PointerLeave, window, cx);
            }
        });
    }
}

/// Timing and press behavior shared by hover overlays.
#[derive(Debug, Clone, Copy)]
pub struct HoverOptions {
    /// Time before pointer hover opens the overlay.
    pub delay: Duration,
    /// Time before leaving the overlay closes it.
    pub close_delay: Duration,
    /// Prevents hover and focus from opening the overlay.
    pub disabled: bool,
    /// Enables toggling the overlay by pressing the trigger.
    pub toggleable: bool,
    /// Closes an open overlay when its trigger is pressed.
    pub close_on_press: bool,
}

impl Default for HoverOptions {
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(600),
            close_delay: Duration::ZERO,
            disabled: false,
            toggleable: false,
            close_on_press: true,
        }
    }
}

impl HoverOptions {
    /// Returns the upstream defaults for a hover card.
    #[must_use]
    pub fn hover_card() -> Self {
        Self {
            close_delay: Duration::from_millis(300),
            ..Self::default()
        }
    }
}

/// Why an overlay opened or closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HoverReason {
    /// The pointer entered the trigger.
    TriggerHover,
    /// The trigger gained focus.
    TriggerFocus,
    /// The trigger was pressed.
    TriggerPress,
    /// The pointer left the trigger and content.
    PointerLeave,
    /// Keyboard focus left the overlay.
    FocusOut,
    /// Escape was pressed.
    Escape,
    /// The application requested the change.
    Imperative,
}

/// An overlay visibility change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoverChanged {
    /// Whether the overlay is open.
    pub open: bool,
    /// What initiated the change.
    pub reason: HoverReason,
}

type HoverPayloadEquality<P> = Box<dyn Fn(&P, &P) -> bool>;
type HoverPayloadGuard<P> = Box<dyn Fn(Option<&P>, HoverReason) -> bool>;
type HoverOpenGuard = Box<dyn Fn(bool, HoverReason) -> bool>;

/// The shared GPUI implementation behind the tooltip and hover-card views.
pub struct HoverOverlay<K: 'static, P: Clone + 'static = ()> {
    kind: std::marker::PhantomData<K>,
    options: HoverOptions,
    description: Option<SharedString>,
    trigger: ElementFactory,
    content: HoverContent<P>,
    is_tooltip: bool,
    group: Option<TooltipGroup>,
    group_id: gpui::EntityId,
    trigger_payload: Option<P>,
    payload: Option<P>,
    payload_equality: Option<HoverPayloadEquality<P>>,
    payload_guard: Option<HoverPayloadGuard<P>>,
    open_guard: Option<HoverOpenGuard>,
    anchor: Option<Bounds<Pixels>>,
    last_trigger: Option<FocusHandle>,
    external_trigger: Option<FocusHandle>,
    focus: FocusHandle,
    panel_focus: FocusHandle,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    trigger_hovered: bool,
    suppress_hover: bool,
    panel_hovered: bool,
    focused: bool,
    restoring_focus: Option<FocusHandle>,
    opened_by_hover: bool,
    open: bool,
    timer: Option<(bool, Task<()>)>,
    _subscriptions: Vec<Subscription>,
}

impl<K: 'static, P: Clone + 'static> std::fmt::Debug for HoverOverlay<K, P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoverOverlay")
            .field("options", &self.options)
            .field("description", &self.description)
            .field("is_tooltip", &self.is_tooltip)
            .field("group", &self.group)
            .field("group_id", &self.group_id)
            .field("anchor", &self.anchor)
            .field("last_trigger", &self.last_trigger)
            .field("external_trigger", &self.external_trigger)
            .field("focus", &self.focus)
            .field("panel_focus", &self.panel_focus)
            .field("bounds", &self.bounds)
            .field("trigger_hovered", &self.trigger_hovered)
            .field("suppress_hover", &self.suppress_hover)
            .field("panel_hovered", &self.panel_hovered)
            .field("focused", &self.focused)
            .field("restoring_focus", &self.restoring_focus)
            .field("opened_by_hover", &self.opened_by_hover)
            .field("open", &self.open)
            .field("timer", &self.timer)
            .field("_subscriptions", &self._subscriptions)
            .finish_non_exhaustive()
    }
}

impl<K: 'static, P: Clone + 'static> EventEmitter<HoverChanged> for HoverOverlay<K, P> {}
impl<K: 'static, P: Clone + 'static> EventEmitter<HoverPayloadChanged<P>> for HoverOverlay<K, P> {}

impl<K: 'static, P: Clone + 'static> Focusable for HoverOverlay<K, P> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Tooltip {
    /// Creates a tooltip around a reusable trigger renderer.
    pub fn new(
        text: impl Into<SharedString>,
        trigger: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        options: HoverOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = text.into();
        Self::with_payload(
            text.clone(),
            trigger,
            move |_, _, _| div().child(text.clone()).into_any_element(),
            options,
            window,
            cx,
        )
    }
}

impl<P: Clone + 'static> Tooltip<P> {
    /// Creates a tooltip whose content can read a typed trigger or controller payload.
    pub fn with_payload(
        description: impl Into<SharedString>,
        trigger: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        content: impl Fn(Option<&P>, &mut Window, &mut App) -> AnyElement + 'static,
        options: HoverOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            Some(description.into()),
            Box::new(trigger),
            Box::new(content),
            options,
            window,
            cx,
        )
    }

    /// Groups this tooltip with others so only one shows and subsequent opens skip warm-up.
    #[must_use]
    pub fn in_group(mut self, group: &TooltipGroup) -> Self {
        self.group = Some(group.clone());
        self
    }
}

impl HoverCard {
    /// Creates a hover card around a trigger and an interactive content renderer.
    pub fn new(
        trigger: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        options: HoverOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_payload(
            trigger,
            move |_, window, cx| content(window, cx),
            options,
            window,
            cx,
        )
    }
}

impl<P: Clone + 'static> HoverCard<P> {
    /// Creates a hover card whose content can read a typed trigger or controller payload.
    pub fn with_payload(
        trigger: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
        content: impl Fn(Option<&P>, &mut Window, &mut App) -> AnyElement + 'static,
        options: HoverOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(
            None,
            Box::new(trigger),
            Box::new(content),
            options,
            window,
            cx,
        )
    }
}

impl<K: 'static, P: Clone + 'static> HoverOverlay<K, P> {
    fn build(
        description: Option<SharedString>,
        trigger: ElementFactory,
        content: HoverContent<P>,
        options: HoverOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let panel_focus = cx.focus_handle();
        let window_handle = window.window_handle();
        let subscriptions = vec![
            cx.on_focus_in(&focus, window, |this, window, cx| {
                let focus = this.focus.clone();
                if this.consume_restored_focus(&focus) || !is_focus_from_keyboard(window) {
                    return;
                }
                if this.external_trigger.take().is_some() {
                    this.timer = None;
                }
                this.focused = true;
                if this.open {
                    this.show_trigger(HoverReason::TriggerFocus, cx);
                    return;
                }
                let delay = if this.is_tooltip {
                    Duration::ZERO
                } else {
                    this.options.delay
                };
                this.schedule(true, delay, HoverReason::TriggerFocus, window, cx);
            }),
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.focused = false;
                this.leave(HoverReason::FocusOut, window, cx);
            }),
            cx.on_focus_in(&panel_focus, window, |this, _, _| {
                this.timer = None;
            }),
            cx.on_focus_out(&panel_focus, window, |this, _, window, cx| {
                this.leave(HoverReason::FocusOut, window, cx);
            }),
            cx.observe_keystrokes(move |this, event, window, cx| {
                if window.window_handle() == window_handle && event.keystroke.key == "escape" {
                    this.escape(window, cx);
                }
            }),
        ];
        Self {
            kind: std::marker::PhantomData,
            options,
            is_tooltip: description.is_some(),
            group: Some(TooltipGroup::for_window(
                window_handle,
                description.is_some(),
                cx,
            )),
            group_id: cx.entity_id(),
            trigger_payload: None,
            payload: None,
            payload_equality: None,
            payload_guard: None,
            open_guard: None,
            anchor: None,
            last_trigger: None,
            external_trigger: None,
            description,
            trigger,
            content,
            focus,
            panel_focus,
            bounds: Default::default(),
            trigger_hovered: false,
            suppress_hover: false,
            panel_hovered: false,
            focused: false,
            restoring_focus: None,
            opened_by_hover: false,
            open: false,
            timer: None,
            _subscriptions: subscriptions,
        }
    }

    /// Reports whether the overlay is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Supplies the payload used when the built-in trigger opens the overlay.
    #[must_use]
    pub fn with_trigger_payload(mut self, payload: P) -> Self {
        self.trigger_payload = Some(payload);
        self
    }

    /// Uses value equality to suppress repeated payload events.
    #[must_use]
    pub fn deduplicate_payloads(mut self) -> Self
    where
        P: PartialEq,
    {
        self.payload_equality = Some(Box::new(P::eq));
        self
    }

    /// Returning false rejects the new payload while allowing the trigger to take over.
    #[must_use]
    pub fn with_payload_guard(
        mut self,
        guard: impl Fn(Option<&P>, HoverReason) -> bool + 'static,
    ) -> Self {
        self.payload_guard = Some(Box::new(guard));
        self
    }

    /// Returning false vetoes an open or close request.
    #[must_use]
    pub fn with_open_guard(mut self, guard: impl Fn(bool, HoverReason) -> bool + 'static) -> Self {
        self.open_guard = Some(Box::new(guard));
        self
    }

    /// Returns a controller for this overlay entity.
    #[must_use]
    pub fn controller(entity: &gpui::Entity<Self>) -> HoverController<K, P> {
        HoverController(entity.downgrade())
    }

    /// Sets visibility directly and cancels any pending hover transition.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open && !self.open {
            self.show_trigger(HoverReason::Imperative, cx);
        } else {
            self.change(open, HoverReason::Imperative, cx);
        }
    }

    /// Enables or disables user-triggered opens without changing current visibility.
    pub fn set_disabled(&mut self, disabled: bool) {
        self.options.disabled = disabled;
        if disabled && self.timer.as_ref().is_some_and(|(open, _)| *open) {
            self.timer = None;
        }
    }

    fn consume_restored_focus(&mut self, focus: &FocusHandle) -> bool {
        if self.restoring_focus.as_ref() == Some(focus) {
            self.restoring_focus = None;
            true
        } else {
            false
        }
    }

    fn hover_delay(&self, cx: &App) -> Duration {
        if self.is_tooltip
            && self
                .group
                .as_ref()
                .is_some_and(|group| group.is_warm(cx.background_executor().now()))
        {
            Duration::ZERO
        } else {
            self.options.delay
        }
    }

    fn show_trigger(&mut self, reason: HoverReason, cx: &mut Context<Self>) {
        self.show(self.trigger_payload.clone(), None, None, reason, cx);
    }

    fn show(
        &mut self,
        payload: Option<P>,
        anchor: Option<Bounds<Pixels>>,
        focus: Option<FocusHandle>,
        reason: HoverReason,
        cx: &mut Context<Self>,
    ) -> bool {
        if (self.options.disabled && !(self.is_tooltip && reason == HoverReason::Imperative))
            || (self.suppress_hover && reason == HoverReason::TriggerHover)
        {
            return false;
        }
        if matches!(
            reason,
            HoverReason::TriggerHover | HoverReason::TriggerFocus
        ) && let Some(group) = &self.group
            && let Some(outer) = anchor.or_else(|| self.bounds.get())
            && group.0.borrow().stacks.iter().any(|stack| {
                stack.current.id != self.group_id
                    && stack
                        .current
                        .bounds
                        .is_some_and(|inner| strictly_encloses(outer, inner))
            })
        {
            self.timer = None;
            return false;
        }
        let previous =
            (!self.open).then(|| (self.anchor, self.last_trigger.clone(), self.payload.clone()));
        self.anchor = anchor;
        self.last_trigger = focus;
        if let Some(group) = &self.group
            && let Some(stack) = group
                .0
                .borrow_mut()
                .stacks
                .iter_mut()
                .find(|stack| stack.current.id == self.group_id)
        {
            stack.current.bounds = anchor.or_else(|| self.bounds.get());
        }
        self.opened_by_hover = reason == HoverReason::TriggerHover;
        let payload_changed = self.set_payload(payload, reason, cx);
        self.change(true, reason, cx);
        if let Some((anchor, trigger, payload)) = previous.filter(|_| !self.open) {
            self.anchor = anchor;
            self.last_trigger = trigger;
            self.external_trigger = None;
            self.opened_by_hover = false;
            if payload_changed && !self.set_payload(payload.clone(), reason, cx) {
                self.payload = payload;
            }
        }
        cx.notify();
        self.open
    }

    fn set_payload(
        &mut self,
        payload: Option<P>,
        reason: HoverReason,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = match (&self.payload, &payload) {
            (None, None) => false,
            (Some(old), Some(new)) => !self
                .payload_equality
                .as_ref()
                .is_some_and(|eq| eq(old, new)),
            _ => true,
        };
        if !changed {
            return false;
        }
        if self
            .payload_guard
            .as_ref()
            .is_some_and(|guard| !guard(payload.as_ref(), reason))
        {
            return false;
        }
        self.payload = payload;
        cx.emit(HoverPayloadChanged {
            payload: self.payload.clone(),
            reason,
        });
        true
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.open {
            return false;
        }
        let restore = self.panel_focus.contains_focused(window, cx);
        if self
            .open_guard
            .as_ref()
            .is_some_and(|guard| !guard(false, HoverReason::Escape))
        {
            return false;
        }
        let covered = self.group.as_ref().and_then(|group| {
            group
                .0
                .borrow_mut()
                .stacks
                .iter_mut()
                .find(|stack| stack.current.id == self.group_id)
                .map(|stack| std::mem::take(&mut stack.covered))
        });
        self.commit_open(false, HoverReason::Escape, cx);
        for hover in covered.into_iter().flatten() {
            (hover.suppress_hover)(cx);
        }
        if restore {
            let focus = self.last_trigger.as_ref().unwrap_or(&self.focus);
            self.restoring_focus = Some(focus.clone());
            focus.focus(window, cx);
        }
        true
    }

    fn change(&mut self, open: bool, reason: HoverReason, cx: &mut Context<Self>) {
        self.timer = None;
        if self.open != open
            && !self
                .open_guard
                .as_ref()
                .is_some_and(|guard| !guard(open, reason))
        {
            self.commit_open(open, reason, cx);
        }
    }

    fn commit_open(&mut self, open: bool, reason: HoverReason, cx: &mut Context<Self>) {
        self.timer = None;
        self.open = open;
        self.opened_by_hover = open && reason == HoverReason::TriggerHover;
        if !open {
            self.panel_hovered = false;
            self.external_trigger = None;
            self.leave_group(Some(cx.background_executor().now()));
        } else if let Some(group) = &self.group {
            let weak = cx.weak_entity();
            let resume = weak.clone();
            let suppress = weak.clone();
            let active = HoverEntry {
                id: cx.entity_id(),
                bounds: self.anchor.or_else(|| self.bounds.get()),
                close: Box::new(move |reason, cx| {
                    let _ = weak.update(cx, |view, cx| view.change(false, reason, cx));
                }),
                suppress_hover: Box::new(move |cx| {
                    let _ = suppress.update(cx, |view, cx| {
                        view.suppress_hover = true;
                        view.timer = None;
                        cx.notify();
                    });
                }),
                resume: Box::new(move |window, cx| {
                    resume
                        .update(cx, |view, cx| {
                            let pointer_inside = view
                                .anchor
                                .or_else(|| view.bounds.get())
                                .is_some_and(|bounds| bounds.contains(&window.mouse_position()));
                            if !view.focus.is_rendered(window)
                                || view.options.disabled
                                || !(pointer_inside || view.focused)
                            {
                                return false;
                            }
                            view.change(true, HoverReason::PointerLeave, cx);
                            view.opened_by_hover = view.open && pointer_inside;
                            view.open
                        })
                        .unwrap_or(false)
                }),
            };
            let mut state = group.0.borrow_mut();
            let previous = state
                .stacks
                .iter()
                .rposition(|stack| self.is_tooltip || stack.current.surrounds(&active))
                .map(|index| state.stacks.remove(index));
            let nested = previous
                .as_ref()
                .is_some_and(|stack| stack.current.surrounds(&active));
            state.stacks.push(HoverStack {
                current: active,
                covered: Vec::new(),
            });
            drop(state);
            if let Some(mut previous) = previous {
                let close_reason = match reason {
                    HoverReason::TriggerFocus => HoverReason::FocusOut,
                    HoverReason::TriggerHover => HoverReason::PointerLeave,
                    _ => HoverReason::Imperative,
                };
                (previous.current.close)(close_reason, cx);
                if nested && let Some(stack) = group.0.borrow_mut().stacks.last_mut() {
                    previous.covered.push(previous.current);
                    stack.covered = previous.covered;
                }
            }
        }
        cx.emit(HoverChanged { open, reason });
        cx.notify();
    }

    fn leave_group(&self, now: Option<Instant>) {
        if let Some(group) = &self.group {
            let mut state = group.0.borrow_mut();
            if let Some(index) = state
                .stacks
                .iter()
                .position(|stack| stack.current.id == self.group_id)
            {
                state.stacks.remove(index);
                state.closed_at = now;
            }
        }
    }

    fn schedule(
        &mut self,
        open: bool,
        delay: Duration,
        reason: HoverReason,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.open == open || (open && self.options.disabled) {
            self.timer = None;
            return;
        }
        if self
            .timer
            .as_ref()
            .is_some_and(|(target, _)| *target == open)
            && !delay.is_zero()
        {
            return;
        }
        self.transition(delay, open, window, cx, move |view, window, cx| {
            if open {
                view.show_trigger(reason, cx);
            } else {
                view.timer = None;
                if view
                    .open_guard
                    .as_ref()
                    .is_some_and(|guard| !guard(false, reason))
                {
                    return;
                }
                let covered = view.group.as_ref().and_then(|group| {
                    if !matches!(reason, HoverReason::PointerLeave | HoverReason::FocusOut) {
                        return None;
                    }
                    let mut group = group.0.borrow_mut();
                    group
                        .stacks
                        .iter_mut()
                        .find(|stack| stack.current.id == view.group_id)
                        .map(|stack| std::mem::take(&mut stack.covered))
                });
                view.commit_open(false, reason, cx);
                if let Some(mut covered) = covered {
                    while let Some(tip) = covered.pop() {
                        if (tip.resume)(window, cx) {
                            if let Some(group) = &view.group
                                && let Some(stack) = group
                                    .0
                                    .borrow_mut()
                                    .stacks
                                    .iter_mut()
                                    .find(|stack| stack.current.id == tip.id)
                            {
                                stack.covered = covered;
                            }
                            break;
                        }
                    }
                }
            }
        });
    }

    fn transition(
        &mut self,
        delay: Duration,
        open: bool,
        window: &Window,
        cx: &mut Context<Self>,
        complete: impl FnOnce(&mut Self, &Window, &mut Context<Self>) + 'static,
    ) {
        if delay.is_zero() && open {
            complete(self, window, cx);
            return;
        }
        let timer = cx.background_executor().timer(delay);
        self.timer = Some((
            open,
            cx.spawn_in(window, async move |this, cx| {
                timer.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if open && !this.focus.is_rendered(window) {
                        this.timer = None;
                        this.external_trigger = None;
                        return;
                    }
                    complete(this, window, cx);
                });
            }),
        ));
    }

    fn leave(&mut self, reason: HoverReason, window: &Window, cx: &mut Context<Self>) {
        if !self.trigger_hovered
            && !self.panel_hovered
            && !self.focused
            && self.external_trigger.is_none()
            && !self.panel_focus.contains_focused(window, cx)
        {
            self.schedule(false, self.options.close_delay, reason, window, cx);
        }
    }
}

impl<K, P: Clone + 'static> Drop for HoverOverlay<K, P>
where
    K: 'static,
{
    fn drop(&mut self) {
        self.leave_group(None);
    }
}

impl<K: 'static, P: Clone + 'static> Render for HoverOverlay<K, P> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let bounds = self.bounds.clone();
        let open = self.open;
        let id = cx.entity_id();
        let tooltip = self.is_tooltip;
        let trigger_bounds = self.anchor.or_else(|| bounds.get());
        div()
            .relative()
            .on_children_prepainted(move |children, _, cx| {
                let next = children.first().copied();
                if bounds.replace(next) != next && open {
                    cx.defer(move |cx| cx.notify(id));
                }
            })
            .child(
                div()
                    .id("hover-trigger")
                    .debug_selector(|| "hover-trigger".into())
                    .track_focus(&self.focus)
                    .when_some(self.description.clone(), |d, text| d.aria_description(text))
                    .when(self.options.toggleable, |d| {
                        d.role(Role::Button).aria_expanded(open)
                    })
                    .on_hover(cx.listener(|this, over: &bool, window, cx| {
                        this.trigger_hovered = *over && !window.last_input_was_touch();
                        if this.trigger_hovered {
                            if this.suppress_hover {
                                return;
                            }
                            let external = this.external_trigger.take().is_some();
                            if external {
                                this.timer = None;
                            }
                            if this.open && (external || this.anchor.is_some()) {
                                this.show_trigger(HoverReason::TriggerHover, cx);
                                return;
                            }
                            this.schedule(
                                true,
                                this.hover_delay(cx),
                                HoverReason::TriggerHover,
                                window,
                                cx,
                            );
                        } else {
                            this.leave(HoverReason::PointerLeave, window, cx);
                        }
                    }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.options.toggleable {
                            if this.opened_by_hover {
                                this.opened_by_hover = false;
                            } else if this.open {
                                this.change(false, HoverReason::TriggerPress, cx);
                            } else {
                                this.show_trigger(HoverReason::TriggerPress, cx);
                            }
                        } else if this.options.close_on_press {
                            this.change(false, HoverReason::TriggerPress, cx);
                        }
                    }))
                    .child((self.trigger)(window, cx)),
            )
            .when(self.suppress_hover, |d| {
                let weak = cx.weak_entity();
                d.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            window.on_mouse_event(
                                move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                                    if phase.capture() {
                                        let _ = weak.update(cx, |view, cx| {
                                            if view.suppress_hover
                                                && !view
                                                    .anchor
                                                    .or_else(|| view.bounds.get())
                                                    .is_some_and(|bounds| {
                                                        bounds.contains(&event.position)
                                                    })
                                            {
                                                view.suppress_hover = false;
                                                cx.notify();
                                            }
                                        });
                                    }
                                },
                            );
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            })
            .when_some(trigger_bounds.filter(|_| open), |d, bounds| {
                let (panel, target) = if tooltip {
                    (Anchor::BottomLeft, Anchor::TopLeft)
                } else {
                    (Anchor::TopLeft, Anchor::BottomLeft)
                };
                let weak = cx.weak_entity();
                d.child(deferred(
                    anchored()
                        .attach(bounds, target)
                        .anchor(panel)
                        .snap_to_window_with_margin(px(4.))
                        .child(
                            div()
                                .on_children_prepainted(move |children, window, cx| {
                                    if let Some(panel) = children.first() {
                                        let weak = weak.clone();
                                        crate::overlays::register_panel(
                                            bounds,
                                            panel.dilate(px(8.)),
                                            Some(Box::new(move |window, cx| {
                                                weak.update(cx, |view, cx| view.escape(window, cx))
                                                    .unwrap_or(false)
                                            })),
                                            window,
                                            cx,
                                        );
                                    }
                                })
                                .id("hover-content")
                                .debug_selector(|| "hover-content".into())
                                .role(if tooltip { Role::Tooltip } else { Role::Group })
                                .when(!tooltip, |d| d.track_focus(&self.panel_focus))
                                .on_hover(cx.listener(|this, over: &bool, window, cx| {
                                    this.panel_hovered = *over && !window.last_input_was_touch();
                                    if this.panel_hovered {
                                        this.timer = None;
                                    } else {
                                        this.leave(HoverReason::PointerLeave, window, cx);
                                    }
                                }))
                                .occlude()
                                .rounded_md()
                                .p_2()
                                .bg(rgb(if tooltip {
                                    palette.text
                                } else {
                                    palette.surface
                                }))
                                .text_color(rgb(if tooltip {
                                    palette.surface
                                } else {
                                    palette.text
                                }))
                                .shadow_md()
                                .child((self.content)(self.payload.as_ref(), window, cx)),
                        ),
                ))
            })
    }
}

/// Whether a progress reading is unknown, in range, or complete.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProgressStatus {
    /// No reading is available.
    Indeterminate,
    /// The reading has not reached the maximum.
    Progressing,
    /// The reading has reached the maximum.
    Complete,
}

/// Progress values exposed to the view and its label formatter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressState {
    /// The reported value, or none if indeterminate.
    pub value: Option<f64>,
    /// The clamped percentage of the range, or none if indeterminate.
    pub percent: Option<f64>,
    /// Whether the reading is indeterminate, in progress, or complete.
    pub status: ProgressStatus,
}

type ProgressLabel = Box<dyn Fn(ProgressState) -> SharedString>;

/// A labeled, accessible progress bar supporting determinate and indeterminate readings.
pub struct Progress {
    label: SharedString,
    range: (f64, f64),
    value: Option<f64>,
    formatter: ProgressLabel,
    started: Instant,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("label", &self.label)
            .field("range", &self.range)
            .field("value", &self.value)
            .field("started", &self.started)
            .finish_non_exhaustive()
    }
}

impl Progress {
    /// Creates an indeterminate progress bar with a 0 to 100 range.
    pub fn new(label: impl Into<SharedString>, cx: &App) -> Self {
        Self {
            label: label.into(),
            range: (0., 100.),
            value: None,
            formatter: Box::new(|state| {
                state
                    .percent
                    .map(|value| format!("{value:.0}%").into())
                    .unwrap_or_default()
            }),
            started: cx.background_executor().now(),
        }
    }

    /// Formats the displayed and accessible text for determinate readings.
    #[must_use]
    pub fn with_value_label(
        mut self,
        format: impl Fn(ProgressState) -> SharedString + 'static,
    ) -> Self {
        self.formatter = Box::new(format);
        self
    }

    /// Updates the reported value. Use none when the amount of progress is unknown.
    pub fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) {
        let value = value.map(|value| finite(value, 0.));
        if self.value != value {
            if value.is_none() {
                self.started = cx.background_executor().now();
            }
            self.value = value;
            cx.notify();
        }
    }

    /// Updates the range. The maximum is raised to the minimum when necessary.
    pub fn set_range(&mut self, min: f64, max: f64, cx: &mut Context<Self>) {
        let min = finite(min, 0.);
        self.range = (min, finite(max, 100.).max(min));
        cx.notify();
    }

    /// Gets the current reading, percentage and status.
    #[must_use]
    pub fn state(&self) -> ProgressState {
        let (min, max) = self.range;
        let percent = self.value.map(|value| {
            if value >= max {
                100.
            } else if value <= min {
                0.
            } else if (max - min).is_infinite() {
                100. * ((value * 0.5 - min * 0.5) / (max * 0.5 - min * 0.5))
            } else {
                100. * ((value - min) / (max - min))
            }
        });
        let status = match self.value {
            None => ProgressStatus::Indeterminate,
            Some(value) if value >= max => ProgressStatus::Complete,
            Some(_) => ProgressStatus::Progressing,
        };
        ProgressState {
            value: self.value,
            percent,
            status,
        }
    }
}

impl Render for Progress {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let state = self.state();
        let value_label = state.value.map(|_| (self.formatter)(state));
        let (offset, width) = if let Some(percent) = state.percent {
            (0., percent as f32 / 100.)
        } else if cx.reduce_motion() {
            (0.35, 0.3)
        } else {
            window.request_animation_frame();
            let elapsed = cx
                .background_executor()
                .now()
                .saturating_duration_since(self.started);
            let phase = (elapsed.as_secs_f32() / 1.4).fract();
            (0.7 * (1. - (2. * phase - 1.).abs()), 0.3)
        };
        div()
            .id("progress")
            .role(Role::ProgressIndicator)
            .aria_label(self.label.clone())
            .aria_min_numeric_value(self.range.0)
            .aria_max_numeric_value(self.range.1)
            .when_some(state.value, |d, value| {
                d.aria_numeric_value(value.clamp(self.range.0, self.range.1))
            })
            .when_some(value_label.clone(), |d, value| d.aria_value(value))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.label.clone())
                    .children(value_label),
            )
            .child(progress_track(palette, offset, width))
    }
}

fn finite(value: f64, fallback: f64) -> f64 {
    if value.is_finite() { value } else { fallback }
}

fn progress_track(palette: crate::theme::Palette, offset: f32, width: f32) -> impl IntoElement {
    div()
        .relative()
        .w_full()
        .h(px(4.))
        .rounded_md()
        .overflow_hidden()
        .bg(rgb(palette.track))
        .child(
            div()
                .id("progress-indicator")
                .debug_selector(|| "progress-indicator".into())
                .absolute()
                .left(gpui::relative(offset))
                .w(gpui::relative(width))
                .h_full()
                .bg(rgb(palette.accent)),
        )
}

/// A direction a toast may be swiped toward to dismiss it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastSwipeDirection {
    /// Toward the top edge.
    Up,
    /// Toward the bottom edge.
    Down,
    /// Toward the left edge.
    Left,
    /// Toward the right edge.
    Right,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum SwipeAxis {
    Horizontal,
    Vertical,
}

impl SwipeAxis {
    fn coordinate(self, point: gpui::Point<Pixels>) -> f32 {
        match self {
            Self::Horizontal => point.x.into(),
            Self::Vertical => point.y.into(),
        }
    }
}

impl ToastSwipeDirection {
    fn axis(self) -> SwipeAxis {
        match self {
            Self::Up | Self::Down => SwipeAxis::Vertical,
            Self::Left | Self::Right => SwipeAxis::Horizontal,
        }
    }

    fn along(self, value: f32) -> f32 {
        match self {
            Self::Up | Self::Left => -value,
            Self::Down | Self::Right => value,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum ToastSwipeInput {
    Mouse,
    Touch(Option<(ToastButton, Bounds<Pixels>)>),
}

#[derive(Debug)]
struct ToastSwipe {
    id: SharedString,
    input: ToastSwipeInput,
    origin: Point<Pixels>,
    started_at: Instant,
    velocity_x: VelocityTracker,
    velocity_y: VelocityTracker,
    axis: Option<SwipeAxis>,
    offset: f32,
}

impl ToastSwipe {
    const SLOP: f32 = 8.;

    fn sample(&mut self, position: Point<Pixels>, now: Instant) {
        let time = now.saturating_duration_since(self.started_at).as_secs_f64() * 1000.;
        self.velocity_x.add(time, f32::from(position.x).into());
        self.velocity_y.add(time, f32::from(position.y).into());
    }

    fn velocity(&self, axis: SwipeAxis, now: Instant) -> f32 {
        let time = now.saturating_duration_since(self.started_at).as_secs_f64() * 1000.;
        let tracker = match axis {
            SwipeAxis::Horizontal => &self.velocity_x,
            SwipeAxis::Vertical => &self.velocity_y,
        };
        tracker.velocity(time) as f32
    }
}

/// A toast's presentation and default lifetime.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastKind {
    /// A general notification.
    #[default]
    Default,
    /// A successful operation.
    Success,
    /// An assertive error announcement.
    Error,
    /// An informational notification.
    Info,
    /// A warning.
    Warning,
    /// An in-progress operation that stays visible by default.
    Loading,
}

/// Controls whether the toast uses an alert or a status role.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastPriority {
    /// A regular status update.
    Polite,
    /// An urgent alert.
    Assertive,
}

/// A toast's lifetime while it is visible and unpaused.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastDuration {
    /// Five seconds, or persistent for loading toasts.
    #[default]
    Default,
    /// An explicit visible duration.
    Timed(Duration),
    /// Remains until dismissed or updated.
    Persistent,
}

/// Why a toast was dismissed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastDismissReason {
    /// The remaining time elapsed.
    Timeout,
    /// The close or cancel button was pressed.
    ClosePress,
    /// Escape was pressed within the toast.
    Escape,
    /// It was swiped past the dismissal threshold.
    Swipe,
    /// Its action completed successfully.
    Action,
    /// The application requested dismissal.
    Imperative,
}

/// An event emitted after a toast leaves the queue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToastDismissed {
    /// The toast's identity.
    pub id: SharedString,
    /// What caused the dismissal.
    pub reason: ToastDismissReason,
}

/// Input used to activate a toast button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastActivation {
    /// A pointing device clicked the button.
    Pointer,
    /// A touchscreen gesture tapped the button.
    Touch,
    /// The keyboard activated the focused button.
    Keyboard,
    /// The agent pressed the button by label.
    Agent,
}

impl From<&gpui::ClickEvent> for ToastActivation {
    fn from(event: &gpui::ClickEvent) -> Self {
        match event {
            gpui::ClickEvent::Mouse(_) => Self::Pointer,
            gpui::ClickEvent::Touch(_) => Self::Touch,
            gpui::ClickEvent::Keyboard(_) => Self::Keyboard,
        }
    }
}

/// A dismissal triggered by a toast button, with the original activation source.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToastButtonDismissed {
    /// The notification and dismissal reason.
    pub dismissal: ToastDismissed,
    /// Activation that initiated the dismissal, including across an asynchronous action.
    pub source: ToastActivation,
}

type ToastCallback =
    Box<dyn Fn(ToastActivation, &mut Window, &mut App) -> Task<Result<(), SharedString>>>;

/// An action shown alongside a toast.
pub struct ToastAction {
    /// Text shown on the button.
    pub label: SharedString,
    /// Dismisses the toast when the action succeeds.
    pub dismiss: bool,
    run: ToastCallback,
}

impl std::fmt::Debug for ToastAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToastAction")
            .field("label", &self.label)
            .field("dismiss", &self.dismiss)
            .finish_non_exhaustive()
    }
}

impl ToastAction {
    /// Creates an action that dismisses on success. An error is displayed in the toast.
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) -> Task<Result<(), SharedString>> + 'static,
    ) -> Self {
        Self::with_source(label, move |_, window, cx| run(window, cx))
    }

    /// Creates an action that receives the original input source.
    pub fn with_source(
        label: impl Into<SharedString>,
        run: impl Fn(ToastActivation, &mut Window, &mut App) -> Task<Result<(), SharedString>> + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            dismiss: true,
            run: Box::new(run),
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum ToastButton {
    Action,
    Close,
}

/// A notification and its behavior.
#[derive(Default)]
pub struct Toast {
    /// Supplying an existing ID updates that toast and restarts its timer.
    pub id: Option<SharedString>,
    /// The main message.
    pub title: SharedString,
    /// Additional detail.
    pub description: Option<SharedString>,
    /// The notification's visual and timing defaults.
    pub kind: ToastKind,
    /// Overrides the default announcement priority for this kind.
    pub priority: Option<ToastPriority>,
    /// The duration override.
    pub duration: ToastDuration,
    /// An optional action, such as Undo.
    pub action: Option<ToastAction>,
    /// A label for the close button. Defaults to Dismiss.
    pub close_label: Option<SharedString>,
    /// Shows the time remaining as a bar for timed notifications.
    pub show_progress: bool,
    /// Hides the close button and disables closing with Escape or a swipe.
    pub prevent_user_dismiss: bool,
    /// Returning false vetoes the dismissal.
    pub on_dismiss: Option<Box<dyn Fn(ToastDismissReason) -> bool>>,
}

impl std::fmt::Debug for Toast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toast")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("description", &self.description)
            .field("kind", &self.kind)
            .field("priority", &self.priority)
            .field("duration", &self.duration)
            .field("action", &self.action)
            .field("close_label", &self.close_label)
            .field("show_progress", &self.show_progress)
            .field("prevent_user_dismiss", &self.prevent_user_dismiss)
            .finish_non_exhaustive()
    }
}

impl Toast {
    /// Creates a timed notification with a title and a dismiss button.
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    fn lifetime(&self, default_duration: Duration) -> Option<Duration> {
        match self.duration {
            ToastDuration::Default if self.kind == ToastKind::Loading => None,
            ToastDuration::Default => Some(default_duration),
            ToastDuration::Timed(duration) => Some(duration),
            ToastDuration::Persistent => None,
        }
    }
}

const TOAST_EXIT_DURATION: Duration = Duration::from_millis(160);

#[derive(Debug)]
struct ToastExit {
    start: Instant,
    under_pointer: bool,
    top: Pixels,
    swipe_offset: Option<(SwipeAxis, f32)>,
    _task: Task<()>,
}

#[derive(Debug)]
struct ToastItem {
    id: SharedString,
    toast: Toast,
    remaining: Option<Duration>,
    lifetime: Option<Duration>,
    countdown: Option<(web_time::Instant, Task<()>)>,
    action: Option<Task<()>>,
    close_action: Option<ToastAction>,
    resolution: Option<Rc<()>>,
    error: Option<SharedString>,
    focus: FocusHandle,
    visible: bool,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    layout_top: Rc<Cell<Pixels>>,
    dismissed: bool,
    exit: Option<ToastExit>,
}

impl ToastItem {
    fn close_label(&self) -> SharedString {
        self.close_action
            .as_ref()
            .map(|action| action.label.clone())
            .or_else(|| self.toast.close_label.clone())
            .unwrap_or_else(|| "Dismiss".into())
    }
}

/// An independent GPUI notification region and queue.
#[derive(Debug)]
pub struct Toaster {
    items: Vec<ToastItem>,
    serial: u64,
    default_duration: Duration,
    window: gpui::AnyWindowHandle,
    max_visible: usize,
    focus: FocusHandle,
    previous_focus: Option<gpui::WeakFocusHandle>,
    hovered: bool,
    pointer: gpui::Point<Pixels>,
    region_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    focused: bool,
    inactive: bool,
    hidden: bool,
    paused: bool,
    pause_reasons: std::collections::HashSet<SharedString>,
    swipe_directions: Vec<ToastSwipeDirection>,
    swipe: Option<ToastSwipe>,
    watching_swipe_mount: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ToastDismissed> for Toaster {}
impl EventEmitter<ToastButtonDismissed> for Toaster {}

impl Focusable for Toaster {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Toaster {
    /// Creates a region with room for three visible toasts and a five-second timeout.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let window_handle = window.window_handle();
        let subscriptions = vec![
            cx.on_focus_in(&focus, window, |this, window, cx| {
                this.focused |= is_focus_from_keyboard(window);
                this.sync_timers(cx);
                cx.notify();
            }),
            cx.on_focus_out(&focus, window, |this, _, _, cx| {
                this.focused = false;
                this.sync_timers(cx);
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                this.inactive = !window.is_window_active();
                if this.inactive {
                    this.cancel_swipe(cx);
                }
                this.sync_timers(cx);
            }),
            cx.observe_window_visibility(window, |this, visibility, _, cx| {
                this.hidden = !visibility.is_visible();
                if this.hidden {
                    this.cancel_swipe(cx);
                }
                this.sync_timers(cx);
            }),
            cx.observe_keystrokes(move |this, event, window, cx| {
                if window.window_handle() != window_handle {
                    return;
                }
                if event.keystroke.key == "f6"
                    && event.keystroke.modifiers == gpui::Modifiers::default()
                {
                    this.toggle_focus(window, cx);
                } else if event.keystroke.key == "tab" && this.focus.contains_focused(window, cx) {
                    this.focused = true;
                    this.sync_timers(cx);
                    cx.notify();
                }
            }),
        ];
        Self {
            items: Vec::new(),
            serial: 0,
            default_duration: Duration::from_secs(5),
            window: window_handle,
            max_visible: 3,
            focus,
            previous_focus: None,
            hovered: false,
            pointer: window.mouse_position(),
            region_bounds: Default::default(),
            focused: false,
            inactive: !window.is_window_active(),
            hidden: !window.visibility().is_visible(),
            paused: false,
            pause_reasons: Default::default(),
            swipe_directions: vec![ToastSwipeDirection::Down, ToastSwipeDirection::Right],
            swipe: None,
            watching_swipe_mount: false,
            _subscriptions: subscriptions,
        }
    }

    /// Sets the timeout used by subsequently added or updated notifications.
    pub fn set_default_duration(&mut self, duration: Duration) {
        self.default_duration = duration;
    }

    /// Changes the number of visible notifications. Queued timers keep their remaining time.
    pub fn set_max_visible(&mut self, max_visible: usize, cx: &mut Context<Self>) {
        self.max_visible = max_visible;
        self.sync_timers(cx);
        cx.notify();
    }

    /// Adds a notification or replaces an existing notification with the same ID.
    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) -> SharedString {
        let id = toast.id.clone().unwrap_or_else(|| {
            loop {
                self.serial += 1;
                let id = SharedString::from(format!("toast-{}", self.serial));
                if !self.items.iter().any(|item| item.id == id) {
                    break id;
                }
            }
        });
        if self.swipe.as_ref().is_some_and(|swipe| swipe.id == id) {
            self.cancel_swipe(cx);
        }
        let remaining = toast.lifetime(self.default_duration);
        if let Some(index) = self.items.iter().position(|item| item.id == id) {
            let item = &mut self.items[index];
            item.toast = toast;
            item.resolution = None;
            item.remaining = remaining;
            item.lifetime = remaining;
            item.countdown = None;
            if item.dismissed {
                item.error = None;
                item.close_action = None;
                item.dismissed = false;
                self.items[..=index].rotate_right(1);
            }
        } else {
            self.items.insert(
                0,
                ToastItem {
                    id: id.clone(),
                    toast,
                    remaining,
                    lifetime: remaining,
                    countdown: None,
                    action: None,
                    close_action: None,
                    resolution: None,
                    error: None,
                    focus: cx.focus_handle(),
                    visible: false,
                    bounds: Default::default(),
                    layout_top: Default::default(),
                    dismissed: false,
                    exit: None,
                },
            );
        }
        self.sync_timers(cx);
        cx.notify();
        id
    }

    /// Shows a loading notification, then replaces it with the task's result.
    ///
    /// Dismissing or replacing the toast stops updates while the underlying operation continues.
    pub fn track_task<T: 'static, E: 'static>(
        &mut self,
        mut loading: Toast,
        task: Task<Result<T, E>>,
        success: impl FnOnce(T) -> Toast + 'static,
        failure: impl FnOnce(E) -> Toast + 'static,
        cx: &mut Context<Self>,
    ) -> SharedString {
        loading.kind = ToastKind::Loading;
        loading.duration = ToastDuration::Persistent;
        let id = self.push(loading, cx);
        let pending_id = id.clone();
        let resolution = Rc::new(());
        let watching = Rc::downgrade(&resolution);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            if watching.upgrade().is_none() {
                return;
            }
            let (mut toast, kind) = match result {
                Ok(value) => (success(value), ToastKind::Success),
                Err(error) => (failure(error), ToastKind::Error),
            };
            toast.kind = kind;
            let _ = view.update(cx, |view, cx| view.update(&pending_id, toast, cx));
        })
        .detach();
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.resolution = Some(resolution);
        }
        id
    }

    /// Reports whether a notification is still in the region, including queued items.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.items
            .iter()
            .any(|item| !item.dismissed && item.id.as_ref() == id)
    }

    /// Pauses or resumes the countdowns independently of pointer and keyboard focus.
    pub fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        self.paused = paused;
        self.sync_timers(cx);
    }

    /// Holds countdowns until this reason is cleared. Other reasons stay independent.
    pub fn pause_for(&mut self, reason: impl Into<SharedString>, cx: &mut Context<Self>) {
        if self.pause_reasons.insert(reason.into()) {
            self.sync_timers(cx);
        }
    }

    /// Releases one named hold on countdowns.
    pub fn resume_for(&mut self, reason: &str, cx: &mut Context<Self>) {
        if self.pause_reasons.remove(reason) {
            self.sync_timers(cx);
        }
    }

    /// Replaces a toast that is still in the queue and restarts its countdown.
    pub fn update(&mut self, id: &str, mut toast: Toast, cx: &mut Context<Self>) -> bool {
        if !self.contains(id) {
            return false;
        }
        toast.id = Some(id.to_owned().into());
        self.push(toast, cx);
        true
    }

    /// Dismisses every toast that accepts an imperative dismissal.
    pub fn dismiss_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<_> = self
            .items
            .iter()
            .filter(|item| !item.dismissed)
            .map(|item| item.id.clone())
            .collect();
        for id in ids {
            self.dismiss(&id, window, cx);
        }
    }

    /// Configures the close button to run an action before dismissing its toast.
    ///
    /// A failed action keeps the toast visible and shows the error.
    pub fn set_close_action(
        &mut self,
        id: &str,
        action: ToastAction,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| !item.dismissed && item.id.as_ref() == id)
        else {
            return false;
        };
        item.close_action = Some(action);
        cx.notify();
        true
    }

    /// Dismisses a toast by ID. Returns whether the toast was removed.
    pub fn dismiss(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.close(id, ToastDismissReason::Imperative, Some(window), cx)
    }

    fn close_from_button(
        &mut self,
        id: &str,
        reason: ToastDismissReason,
        source: ToastActivation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.close(id, reason, Some(window), cx) {
            return false;
        }
        cx.emit(ToastButtonDismissed {
            dismissal: ToastDismissed {
                id: id.to_owned().into(),
                reason,
            },
            source,
        });
        true
    }

    fn close(
        &mut self,
        id: &str,
        reason: ToastDismissReason,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self
            .items
            .iter()
            .position(|item| !item.dismissed && item.id.as_ref() == id)
        else {
            return false;
        };
        let item = &self.items[index];
        if ((item.toast.prevent_user_dismiss || item.action.is_some())
            && matches!(
                reason,
                ToastDismissReason::ClosePress
                    | ToastDismissReason::Escape
                    | ToastDismissReason::Swipe
            ))
            || item
                .toast
                .on_dismiss
                .as_ref()
                .is_some_and(|check| !check(reason))
        {
            return false;
        }
        if let Some(window) = window.as_ref() {
            self.pointer = window.mouse_position();
            if source_of(None, window) == ChangeSource::Touch {
                self.hovered = false;
            }
        }
        let active_index = self.items[..index]
            .iter()
            .filter(|item| !item.dismissed)
            .count();
        let item = &mut self.items[index];
        let id = item.id.clone();
        let focus = item.focus.clone();
        item.dismissed = true;
        item.action = None;
        item.resolution = None;
        if self.swipe.as_ref().is_some_and(|swipe| swipe.id == id) {
            self.swipe = None;
        }
        self.sync_timers(cx);
        if let Some(window) = window
            && focus.contains_focused(window, cx)
        {
            let visible = self
                .items
                .iter()
                .filter(|item| !item.dismissed)
                .take(self.max_visible);
            if let Some(next) = visible.clone().nth(active_index).or_else(|| visible.last()) {
                next.focus.focus(window, cx);
            } else {
                self.restore_focus(window, cx);
            }
        }
        cx.emit(ToastDismissed { id, reason });
        cx.notify();
        true
    }

    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let mut visible = 0;
        for item in &mut self.items {
            let shown = !item.dismissed && visible < self.max_visible;
            if !item.dismissed {
                visible += 1;
            }
            item.visible = shown;
            if shown {
                item.exit = None;
            } else if let Some(bounds) = item.bounds.get()
                && item.exit.is_none()
            {
                let id = item.id.clone();
                let under_pointer = self.hovered && bounds.contains(&self.pointer);
                let timer = cx.background_executor().timer(TOAST_EXIT_DURATION);
                item.exit = Some(ToastExit {
                    start: now,
                    under_pointer,
                    top: item.layout_top.get(),
                    swipe_offset: None,
                    _task: cx.spawn(async move |this, cx| {
                        timer.await;
                        let _ = this.update(cx, |this, cx| {
                            if let Some(item) = this.items.iter_mut().find(|item| item.id == id) {
                                item.bounds.set(None);
                                item.exit = None;
                            }
                            this.sync_timers(cx);
                            cx.notify();
                        });
                    }),
                });
                cx.notify();
            }
        }
        self.items
            .retain(|item| !item.dismissed || item.exit.is_some());
        if self.swipe.as_ref().is_some_and(|swipe| {
            !self.items.iter().any(|item| {
                item.id == swipe.id
                    && item.visible
                    && !item.toast.prevent_user_dismiss
                    && item.action.is_none()
            })
        }) {
            self.swipe = None;
            cx.notify();
        }
        let swiping = self
            .swipe
            .as_ref()
            .is_some_and(|swipe| swipe.axis.is_some());
        let paused = self.paused
            || !self.pause_reasons.is_empty()
            || self.expanded()
            || self.inactive
            || self.hidden
            || swiping;
        for item in &mut self.items {
            let Some(remaining) = item.remaining else {
                continue;
            };
            if paused || !item.visible || item.action.is_some() {
                if let Some((start, _)) = item.countdown.take() {
                    item.remaining =
                        Some(remaining.saturating_sub(now.saturating_duration_since(start)));
                    if item.toast.show_progress {
                        cx.notify();
                    }
                }
            } else if item.countdown.is_none() {
                if item.toast.show_progress {
                    cx.notify();
                }
                let id = item.id.clone();
                let timer = cx.background_executor().timer(remaining);
                let window = self.window;
                item.countdown = Some((
                    now,
                    cx.spawn(async move |this, cx| {
                        timer.await;
                        let _ = window.update(cx, |_, window, cx| {
                            let _ = this.update(cx, |this, cx| {
                                if !this.close(&id, ToastDismissReason::Timeout, Some(window), cx)
                                    && let Some(item) =
                                        this.items.iter_mut().find(|item| item.id == id)
                                {
                                    item.countdown = None;
                                    item.remaining = item.lifetime;
                                    this.sync_timers(cx);
                                }
                            });
                        });
                    }),
                ));
            }
        }
    }

    fn pointer_attention(&self) -> bool {
        self.hovered
            || self
                .items
                .iter()
                .any(|item| item.exit.as_ref().is_some_and(|exit| exit.under_pointer))
    }

    fn expanded(&self) -> bool {
        self.pointer_attention() || self.focused
    }

    /// Sets the directions matching the notification region's placement.
    /// Use an empty list to disable swipe gestures.
    pub fn set_swipe_directions(
        &mut self,
        directions: impl IntoIterator<Item = ToastSwipeDirection>,
        cx: &mut Context<Self>,
    ) {
        self.swipe_directions = directions.into_iter().collect();
        self.cancel_swipe(cx);
    }

    fn begin_swipe(
        &mut self,
        id: &SharedString,
        position: Point<Pixels>,
        input: ToastSwipeInput,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.swipe.is_some()
            || self.swipe_directions.is_empty()
            || !self.items.iter().any(|item| {
                item.visible
                    && &item.id == id
                    && !item.toast.prevent_user_dismiss
                    && item.action.is_none()
            })
        {
            return false;
        }
        let now = cx.background_executor().now();
        let mut swipe = ToastSwipe {
            id: id.clone(),
            input,
            origin: position,
            started_at: now,
            velocity_x: create_velocity_tracker(Default::default()),
            velocity_y: create_velocity_tracker(Default::default()),
            axis: None,
            offset: 0.,
        };
        swipe.sample(position, now);
        self.swipe = Some(swipe);
        if matches!(input, ToastSwipeInput::Touch(_)) && self.hovered {
            self.hovered = false;
            self.sync_timers(cx);
            cx.notify();
        }
        self.watch_swipe_mount(window, cx);
        true
    }

    fn watch_swipe_mount(&mut self, window: &Window, cx: &Context<Self>) {
        if self.watching_swipe_mount {
            return;
        }
        self.watching_swipe_mount = true;
        let entity = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = entity.update(cx, |this, cx| {
                this.watching_swipe_mount = false;
                if let Some(swipe) = &this.swipe {
                    if this
                        .items
                        .iter()
                        .any(|item| item.id == swipe.id && item.focus.is_rendered(window))
                    {
                        this.watch_swipe_mount(window, cx);
                    } else {
                        this.cancel_swipe(cx);
                    }
                }
            });
        });
    }

    fn move_swipe(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(swipe) = self.swipe.as_mut() else {
            return;
        };
        let delta = position - swipe.origin;
        let x = f32::from(delta.x);
        let y = f32::from(delta.y);
        if swipe.axis.is_none() && x.hypot(y) >= ToastSwipe::SLOP {
            let axis = if x.abs() > y.abs() {
                SwipeAxis::Horizontal
            } else {
                SwipeAxis::Vertical
            };
            if !self
                .swipe_directions
                .iter()
                .any(|direction| direction.axis() == axis)
            {
                self.cancel_swipe(cx);
                return;
            }
            swipe.axis = Some(axis);
        }
        if let Some(axis) = swipe.axis {
            let distance = axis.coordinate(delta);
            swipe.offset = if self
                .swipe_directions
                .iter()
                .any(|direction| direction.axis() == axis && direction.along(distance) > 0.)
            {
                distance
            } else {
                distance.signum() * 4. * (distance.abs() / 4.).ln_1p()
            };
            swipe.sample(position, cx.background_executor().now());
            self.sync_timers(cx);
            cx.notify();
        }
    }

    fn end_swipe(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(swipe) = self.swipe.take() else {
            return;
        };
        let Some(axis) = swipe.axis else {
            let delta = position - swipe.origin;
            if let ToastSwipeInput::Touch(Some((button, bounds))) = swipe.input
                && bounds.contains(&position)
                && f32::from(delta.x).hypot(delta.y.into()) < ToastSwipe::SLOP
            {
                let _ = self.press_button(&swipe.id, button, ToastActivation::Touch, window, cx);
            }
            return;
        };
        window.prevent_default();
        cx.stop_propagation();
        let distance = axis.coordinate(position - swipe.origin);
        let velocity = swipe.velocity(axis, cx.background_executor().now());
        if self.swipe_directions.iter().any(|direction| {
            let travel = direction.along(distance);
            direction.axis() == axis
                && (travel >= 40.
                    || (travel > ToastSwipe::SLOP && direction.along(velocity) >= 0.3))
        }) && self.close(&swipe.id, ToastDismissReason::Swipe, Some(window), cx)
            && let Some(exit) = self
                .items
                .iter_mut()
                .find(|item| item.id == swipe.id)
                .and_then(|item| item.exit.as_mut())
        {
            exit.swipe_offset = Some((axis, swipe.offset));
        }
        self.sync_timers(cx);
        cx.notify();
    }

    fn cancel_swipe(&mut self, cx: &mut Context<Self>) {
        if self.swipe.take().is_some_and(|swipe| swipe.axis.is_some()) {
            self.sync_timers(cx);
            cx.notify();
        }
    }

    fn restore_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(previous) = self.previous_focus.take().and_then(|focus| focus.upgrade()) {
            previous.focus(window, cx);
        } else {
            window.blur(cx);
        }
    }

    /// Moves focus to the newest toast or back to the previously focused control.
    pub fn toggle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.contains_focused(window, cx) {
            if self.focused {
                self.restore_focus(window, cx);
            } else {
                self.focused = true;
                self.sync_timers(cx);
                cx.notify();
            }
        } else if let Some(item) = self
            .items
            .iter()
            .find(|item| !item.dismissed)
            .filter(|_| self.max_visible > 0)
        {
            self.previous_focus = window.focused(cx).map(|focus| focus.downgrade());
            item.focus.focus(window, cx);
            self.focused = true;
            self.sync_timers(cx);
            cx.notify();
        }
    }

    fn press_button(
        &mut self,
        id: &SharedString,
        button: ToastButton,
        source: ToastActivation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let item = self
            .items
            .iter_mut()
            .find(|item| {
                &item.id == id && item.visible && item.exit.is_none() && item.action.is_none()
            })
            .ok_or("Toast button is unavailable")?;
        let (action, reason) = match button {
            ToastButton::Action => (
                Some(
                    item.toast
                        .action
                        .as_ref()
                        .ok_or("Toast has no action button")?,
                ),
                ToastDismissReason::Action,
            ),
            ToastButton::Close => {
                if item.toast.prevent_user_dismiss {
                    return Err("Toast close button is unavailable".into());
                }
                (item.close_action.as_ref(), ToastDismissReason::ClosePress)
            }
        };
        let Some(action) = action else {
            return self
                .close_from_button(id, reason, source, window, cx)
                .then_some(None)
                .ok_or_else(|| "Toast dismissal was rejected".into());
        };
        let task = (action.run)(source, window, cx);
        let dismiss = action.dismiss;
        let id = id.clone();
        let (send, receive) = futures_channel::oneshot::channel();
        item.error = None;
        item.action = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = task.await;
            let response = outcome.as_ref().map(|_| ()).map_err(ToString::to_string);
            let applied = this.update_in(cx, |this, window, cx| {
                if let Some(item) = this.items.iter_mut().find(|item| item.id == id) {
                    item.action = None;
                    item.error = outcome.err();
                    if item.error.is_none() && dismiss {
                        this.close_from_button(&id, reason, source, window, cx);
                    }
                    this.sync_timers(cx);
                    cx.notify();
                }
            });
            let _ = send.send(applied.map_err(|err| err.to_string()).and(response));
        }));
        self.sync_timers(cx);
        cx.notify();
        if source == ToastActivation::Agent {
            Ok(Some(cx.spawn(async move |_, _| {
                receive
                    .await
                    .map_err(|_| "Toast action was cancelled".to_owned())?
            })))
        } else {
            Ok(None)
        }
    }
}

fn toast_touch_target(
    id: SharedString,
    button: Option<ToastButton>,
    cx: &Context<Toaster>,
) -> impl IntoElement {
    let start = cx.listener(
        move |this, (position, bounds): &(Point<Pixels>, Bounds<Pixels>), window, cx| {
            if this.begin_swipe(
                &id,
                *position,
                ToastSwipeInput::Touch(button.map(|button| (button, *bounds))),
                window,
                cx,
            ) {
                window.prevent_default();
                cx.stop_propagation();
            }
        },
    );
    gpui::canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                if phase.bubble()
                    && event.phase == TouchPhase::Started
                    && !window.default_prevented()
                    && hitbox.is_hovered_at(event.start_position, window)
                {
                    start(&(event.start_position, hitbox.bounds), window, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

impl Render for Toaster {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let now = cx.background_executor().now();
        let listener = cx.weak_entity();
        let expanded = self.expanded();
        let region_bounds = self.region_bounds.clone();
        let region = cx.weak_entity();
        let hovered = self.hovered;
        let count = self.items.iter().filter(|item| item.visible).count();
        let has_toasts = count > 0 || self.items.iter().any(|item| item.exit.is_some());
        let layers = if expanded { 0 } else { count.saturating_sub(1) };
        let peek = px(8.);
        let front = self
            .items
            .iter()
            .find(|item| item.visible)
            .map(|item| item.id.clone());
        if !expanded {
            for item in &self.items {
                if item.visible && Some(&item.id) != front.as_ref() {
                    item.bounds.set(None);
                }
            }
        }
        div()
            .relative()
            .child(
                deferred(
                    div()
                        .id("toast-region")
                        .debug_selector(|| "toast-region".into())
                        .w(px(320.))
                        .max_w_full()
                        .track_focus(&self.focus)
                        .when(has_toasts, |d| {
                            d.role(Role::Region)
                                .aria_label("Notifications")
                                .aria_keyshortcuts("F6")
                        })
                        .flex()
                        .flex_col()
                        .gap_2()
                        .pb(peek * layers as f32)
                        .child(gpui::canvas(
                            |_, _, _| (),
                            move |area, _, window, cx| {
                                let next = has_toasts.then_some(area);
                                if region_bounds.replace(next) != next && hovered {
                                    window.defer(cx, move |_, cx| {
                                        _ = region.update(cx, |view, cx| {
                                            if view.hovered && !view.region_bounds.get().is_some_and(|bounds| bounds.contains(&view.pointer)) {
                                                view.hovered = false;
                                                view.sync_timers(cx);
                                                cx.notify();
                                            }
                                        });
                                    });
                                }
                            },
                        ).absolute().inset_0())
                        .children((1..=layers).rev().map(|depth| {
                            let inset = peek * depth as f32;
                            div()
                                .absolute()
                                .top(inset)
                                .bottom(peek * (layers - depth) as f32)
                                .left(inset)
                                .right(inset)
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(palette.border))
                                .bg(rgb(palette.surface))
                                .shadow_md()
                        }))
                        .children(
                            self.items
                                .iter_mut()
                                .filter(|item| {
                                    item.exit.is_some() || item.visible
                                })
                                .map(|item| {
                                    let bounds = item.bounds.clone();
                                    let exit = item.exit.as_ref();
                                    let exit_top = exit.map(|exit| exit.top);
                                    let item_top = item.layout_top.clone();
                                    let region_bounds = self.region_bounds.clone();
                                    let interactive = exit.is_none();
                                    let collapsed = interactive
                                        && !expanded
                                        && Some(&item.id) != front.as_ref()
                                        && !self.swipe.as_ref().is_some_and(|swipe| swipe.id == item.id);
                                    let opacity = exit
                                        .map(|exit| {
                                            window.request_animation_frame();
                                            TOAST_EXIT_DURATION
                                                .saturating_sub(
                                                    now.saturating_duration_since(exit.start),
                                                )
                                                .div_duration_f32(TOAST_EXIT_DURATION)
                                        })
                                        .unwrap_or(1.);
                                    let id = item.id.clone();
                                    let close_id = id.clone();
                                    let action_id = id.clone();
                                    let swipe_id = id.clone();
                                    let offset = self
                                        .swipe
                                        .as_ref()
                                        .filter(|swipe| swipe.id == id)
                                        .and_then(|swipe| {
                                            swipe.axis.map(|axis| (axis, swipe.offset))
                                        })
                                        .or_else(|| exit.and_then(|exit| exit.swipe_offset));
                                    let (x, y) = match offset {
                                        Some((SwipeAxis::Horizontal, offset)) => (px(offset), px(0.)),
                                        Some((SwipeAxis::Vertical, offset)) => (px(0.), px(offset)),
                                        None => (px(0.), px(0.)),
                                    };
                                    let progress = item
                                        .lifetime
                                        .filter(|_| item.toast.show_progress)
                                        .map(|total| {
                                            let mut remaining = item.remaining.unwrap_or_default();
                                            if let Some((start, _)) = &item.countdown {
                                                remaining = remaining.saturating_sub(
                                                    now.saturating_duration_since(*start),
                                                );
                                                if !remaining.is_zero() {
                                                    window.request_animation_frame();
                                                }
                                            }
                                            if total.is_zero() {
                                                0.
                                            } else {
                                                remaining.div_duration_f32(total).clamp(0., 1.)
                                            }
                                        });
                                    let pending = item.action.is_some();
                                    let priority = item.toast.priority.unwrap_or(
                                        if item.toast.kind == ToastKind::Error {
                                            ToastPriority::Assertive
                                        } else {
                                            ToastPriority::Polite
                                        },
                                    );
                                    div()
                                        .id(id.clone())
                                        .when(!collapsed, |d| d.debug_selector(|| "toast-item".into()))
                                        .relative()
                                        .when(collapsed, |d| {
                                            d.absolute().top_0().left_0().right_0()
                                                .h_0().p_0().overflow_hidden()
                                        })
                                        .when_some(exit_top.filter(|_| count > 0), |d, top| {
                                            d.absolute().top(top + y).w_full()
                                        })
                                        .when(exit_top.is_none() || count == 0, |d| d.top(y))
                                        .left(x)
                                        .opacity(if collapsed { 0. } else { opacity })
                                        .when(
                                            !collapsed && interactive
                                                && !item.toast.prevent_user_dismiss
                                                && !pending,
                                            |d| {
                                                d.child(toast_touch_target(swipe_id.clone(), None, cx))
                                                    .on_mouse_down(
                                                        gpui::MouseButton::Left,
                                                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                                            if !window.last_input_was_touch() {
                                                                this.begin_swipe(
                                                                    &swipe_id, event.position,
                                                                    ToastSwipeInput::Mouse, window, cx,
                                                                );
                                                            }
                                                        }),
                                                    )
                                            },
                                        )
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .when(!collapsed, |d| d.p_3())
                                        .rounded_md()
                                        .bg(rgb(palette.surface))
                                        .text_color(rgb(palette.text))
                                        .shadow_md()
                                        .when(interactive, |d| {
                                            d.track_focus(&item.focus)
                                        .role(if priority == ToastPriority::Assertive {
                                            Role::Alert
                                        } else {
                                            Role::Status
                                        })
                                        .occlude()
                                        .on_key_down(cx.listener(
                                            move |this, event: &KeyDownEvent, window, cx| {
                                                if event.keystroke.key == "escape"
                                                    && this.close(
                                                        &id,
                                                        ToastDismissReason::Escape,
                                                        Some(window),
                                                        cx,
                                                    )
                                                {
                                                    cx.stop_propagation();
                                                }
                                            },
                                        ))
                                        })
                                        .when(!collapsed, |d| d.child(
                                            gpui::canvas(
                                                |_, _, _| (),
                                                move |area, _, _, _| {
                                                    bounds.set(Some(area));
                                                    if interactive && let Some(region) = region_bounds.get() {
                                                        item_top.set(area.top() - region.top() - y);
                                                    }
                                                },
                                            )
                                            .absolute()
                                            .inset_0(),
                                        ))
                                        .child(item.toast.title.clone())
                                        .children(item.toast.description.clone())
                                        .when_some(progress.filter(|_| !collapsed), |d, progress| {
                                            d.child(progress_track(palette, 0., progress))
                                        })
                                        .when(pending, |d| {
                                            d.child(
                                                div()
                                                    .id("toast-pending")
                                                    .role(Role::Status)
                                                    .child("Loading"),
                                            )
                                        })
                                        .when_some(item.error.clone(), |d, error| {
                                            d.child(
                                                div()
                                                    .id("toast-error")
                                                    .when(!collapsed, |d| d.debug_selector(|| "toast-error".into()))
                                                    .when(interactive, |d| d.role(Role::Alert))
                                                    .child(error),
                                            )
                                        })
                                        .when_some(item.toast.action.as_ref(), |d, action| {
                                            d.child(
                                                div()
                                                    .id("toast-action")
                                                    .when(!collapsed, |d| d.debug_selector(|| "toast-action".into()))
                                                    .child(action.label.clone())
                                                    .when(interactive, |d| {
                                                        d.tab_index(0)
                                                            .role(Role::Button)
                                                            .cursor_pointer()
                                                            .child(toast_touch_target(action_id.clone(), Some(ToastButton::Action), cx))
                                                            .on_click(cx.listener(
                                                                move |this, event: &gpui::ClickEvent, window, cx| {
                                                                    let _ = this.press_button(
                                                                        &action_id, ToastButton::Action, event.into(),
                                                                        window, cx,
                                                                    );
                                                                },
                                                            ))
                                                    }),
                                            )
                                        })
                                        .when(!item.toast.prevent_user_dismiss, |d| {
                                            d.child(
                                                div()
                                                    .id("toast-close")
                                                    .child(
                                                        item.close_label(),
                                                    )
                                                    .when(interactive, |d| {
                                                        d.when(!collapsed, |d| d.debug_selector(|| "toast-close".into()))
                                                            .tab_index(0)
                                                            .role(Role::Button)
                                                            .cursor_pointer()
                                                            .child(toast_touch_target(close_id.clone(), Some(ToastButton::Close), cx))
                                                            .on_click(cx.listener(
                                                                move |this, event: &gpui::ClickEvent, window, cx| {
                                                                    let _ = this.press_button(
                                                                        &close_id,
                                                                        ToastButton::Close,
                                                                        event.into(),
                                                                        window,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                    }),
                                            )
                                        })
                                }),
                        ),
                )
                .with_priority(if has_toasts { usize::MAX } else { 0 }),
            )
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let moving = listener.clone();
                        window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                            if phase.capture() && !window.last_input_was_touch() {
                                let _ = moving.update(cx, |view, cx| {
                                    view.pointer = event.position;
                                    let hovered = view.region_bounds.get()
                                        .is_some_and(|bounds| bounds.contains(&event.position));
                                    if view.hovered != hovered {
                                        view.hovered = hovered;
                                        view.sync_timers(cx);
                                        cx.notify();
                                    }
                                    if view.swipe.as_ref().is_some_and(|swipe| matches!(swipe.input, ToastSwipeInput::Mouse)) {
                                        if event.pressed_button == Some(gpui::MouseButton::Left) {
                                            view.move_swipe(event.position, cx);
                                        } else {
                                            view.cancel_swipe(cx);
                                        }
                                    }
                                });
                            }
                        });
                        let touch = listener.clone();
                        window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                            if phase.capture() && event.phase != TouchPhase::Started {
                                let _ = touch.update(cx, |view, cx| {
                                    if view.swipe.as_ref().is_some_and(|swipe| {
                                        matches!(swipe.input, ToastSwipeInput::Touch(_)) && swipe.origin == event.start_position
                                    }) {
                                        match event.phase {
                                            TouchPhase::Moved => view.move_swipe(event.position, cx),
                                            TouchPhase::Ended => view.end_swipe(event.position, window, cx),
                                            TouchPhase::Cancelled => view.cancel_swipe(cx),
                                            TouchPhase::Started => {}
                                        }
                                    }
                                });
                            }
                        });
                        window.on_mouse_event(
                            move |event: &gpui::MouseUpEvent, phase, window, cx| {
                                if phase.capture()
                                    && event.button == gpui::MouseButton::Left
                                    && !window.last_input_was_touch()
                                {
                                    let _ = listener
                                        .update(cx, |view, cx| {
                                            if view.swipe.as_ref().is_some_and(|swipe| matches!(swipe.input, ToastSwipeInput::Mouse)) {
                                                view.end_swipe(event.position, window, cx);
                                            }
                                        });
                                }
                            },
                        );
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "feedback")))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};

    #[gpui::test]
    fn tooltip_opens_on_keyboard_focus_and_escape_dismisses(cx: &mut TestAppContext) {
        let (tooltip, cx) = cx.add_window_view(|window, cx| {
            Tooltip::new(
                "Saves the document",
                |_, _| div().child("Save").into_any_element(),
                HoverOptions::default(),
                window,
                cx,
            )
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| {
            tooltip.read(cx).focus_handle(cx).focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        assert!(tooltip.read_with(cx, |tip, _| tip.is_open()));
        cx.simulate_keystrokes("escape");
        assert!(!tooltip.read_with(cx, |tip, _| tip.is_open()));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn hover_card_opens_after_delay_and_stays_open_in_content(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (card, cx) = cx.add_window_view(|window, cx| {
            HoverCard::new(
                |_, _| div().px_3().child("Profile").into_any_element(),
                |_, _| {
                    div()
                        .id("link")
                        .tab_index(0)
                        .child("Visit profile")
                        .into_any_element()
                },
                HoverOptions::hover_card(),
                window,
                cx,
            )
        });
        let trigger = cx.debug_bounds("hover-trigger").unwrap();
        let pointer = gpui::point(trigger.left() + px(10.), trigger.top() + px(6.));
        cx.simulate_mouse_move(pointer, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(599));
        cx.run_until_parked();
        assert!(!card.read_with(cx, |card, _| card.is_open()));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(card.read_with(cx, |card, _| card.is_open()));
        let panel = cx.debug_bounds("hover-content").unwrap();
        cx.simulate_mouse_move(panel.center(), None, Modifiers::default());
        clock.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(card.read_with(cx, |card, _| card.is_open()));
        cx.simulate_keystrokes("escape");
        assert!(!card.read_with(cx, |card, _| card.is_open()));
    }

    #[gpui::test]
    fn keyboard_can_tab_into_hover_card_and_escape_back_to_trigger(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (card, cx) = cx.add_window_view(|window, cx| {
            HoverCard::new(
                |_, _| div().child("Profile").into_any_element(),
                |_, _| {
                    div()
                        .id("profile-link")
                        .role(Role::Link)
                        .tab_index(0)
                        .child("Visit profile")
                        .into_any_element()
                },
                HoverOptions::hover_card(),
                window,
                cx,
            )
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| {
            card.read(cx).focus_handle(cx).focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        assert!(card.read_with(cx, |view, _| view.is_open()));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
            window.draw(cx).clear(cx);
            assert!(card.read(cx).panel_focus.contains_focused(window, cx));
        });
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            assert!(!card.read(cx).is_open());
            assert!(card.read(cx).focus_handle(cx).is_focused(window));
        });
        clock.advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        assert!(!card.read_with(cx, |view, _| view.is_open()));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn tooltips_take_over_and_cool_down(cx: &mut TestAppContext) {
        struct Pair(gpui::Entity<Tooltip>, gpui::Entity<Tooltip>);

        impl Render for Pair {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .child(self.0.clone())
                    .child(self.1.clone())
            }
        }

        let clock = cx.background_executor.clone();
        let (pair, cx) = cx.add_window_view(|window, cx| {
            let left = cx.new(|cx| {
                Tooltip::new(
                    "Left tip",
                    |_, _| {
                        div()
                            .id("left-tip")
                            .debug_selector(|| "left-tip".into())
                            .w(px(80.))
                            .h(px(24.))
                            .into_any_element()
                    },
                    HoverOptions::default(),
                    window,
                    cx,
                )
            });
            let right = cx.new(|cx| {
                Tooltip::new(
                    "Right tip",
                    |_, _| {
                        div()
                            .id("right-tip")
                            .debug_selector(|| "right-tip".into())
                            .w(px(80.))
                            .h(px(24.))
                            .into_any_element()
                    },
                    HoverOptions::default(),
                    window,
                    cx,
                )
            });
            Pair(left, right)
        });
        let (left, right) = pair.read_with(cx, |pair, _| {
            (Tooltip::controller(&pair.0), Tooltip::controller(&pair.1))
        });
        let left_point = cx.debug_bounds("left-tip").unwrap().center();
        let right_point = cx.debug_bounds("right-tip").unwrap().center();
        cx.simulate_mouse_move(left_point, None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(599));
        cx.run_until_parked();
        assert!(!cx.update(|_, cx| left.is_open(cx)));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(cx.update(|_, cx| left.is_open(cx)));
        cx.simulate_mouse_move(right_point, None, Modifiers::default());
        assert!(cx.update(|_, cx| right.is_open(cx)));
        assert!(!cx.update(|_, cx| left.is_open(cx)));
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_move(left_point, None, Modifiers::default());
        assert!(cx.update(|_, cx| left.is_open(cx)));
        cx.simulate_keystrokes("escape");
        clock.advance_clock(Duration::from_millis(400));
        cx.simulate_mouse_move(right_point, None, Modifiers::default());
        assert!(!cx.update(|_, cx| right.is_open(cx)));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn nested_tooltip_restores_outer_on_leave_but_not_escape(cx: &mut TestAppContext) {
        let (outer, cx) = cx.add_window_view(|window, cx| {
            let inner = cx.new(|cx| {
                Tooltip::new(
                    "Inner",
                    |_, _| {
                        div()
                            .id("inner")
                            .debug_selector(|| "inner".into())
                            .w(px(30.))
                            .h(px(20.))
                            .into_any_element()
                    },
                    HoverOptions::default(),
                    window,
                    cx,
                )
            });
            Tooltip::new(
                "Outer",
                move |_, _| {
                    div()
                        .id("outer")
                        .debug_selector(|| "outer".into())
                        .w(px(140.))
                        .h(px(60.))
                        .p_2()
                        .child(inner.clone())
                        .into_any_element()
                },
                HoverOptions {
                    delay: Duration::ZERO,
                    ..HoverOptions::default()
                },
                window,
                cx,
            )
        });
        let outer_bounds = cx.debug_bounds("outer").unwrap();
        let outer_point = gpui::point(
            outer_bounds.right() - px(8.),
            outer_bounds.bottom() - px(8.),
        );
        let inner_point = cx.debug_bounds("inner").unwrap().center();
        let outside = gpui::point(px(300.), px(160.));

        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        assert!(outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(inner_point, None, Modifiers::default());
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        cx.run_until_parked();
        assert!(outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(inner_point, None, Modifiers::default());
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        cx.run_until_parked();
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        assert!(outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(inner_point, None, Modifiers::default());
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        cx.run_until_parked();
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn nested_hover_card_restores_outer_after_inner_close_delay(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (outer, cx) = cx.add_window_view(|window, cx| {
            let options = HoverOptions {
                delay: Duration::ZERO,
                ..HoverOptions::hover_card()
            };
            let inner = cx.new(|cx| {
                HoverCard::new(
                    |_, _| {
                        div()
                            .id("inner")
                            .debug_selector(|| "inner".into())
                            .w(px(30.))
                            .h(px(20.))
                            .into_any_element()
                    },
                    |_, _| div().child("Inner preview").into_any_element(),
                    options,
                    window,
                    cx,
                )
            });
            HoverCard::new(
                move |_, _| {
                    div()
                        .id("outer")
                        .debug_selector(|| "outer".into())
                        .w(px(260.))
                        .h(px(60.))
                        .p_2()
                        .child(inner.clone())
                        .into_any_element()
                },
                |_, _| div().child("Outer preview").into_any_element(),
                options,
                window,
                cx,
            )
        });
        let outer_bounds = cx.debug_bounds("outer").unwrap();
        let outer_point = gpui::point(
            outer_bounds.right() - px(8.),
            outer_bounds.bottom() - px(8.),
        );
        let inner_point = cx.debug_bounds("inner").unwrap().center();

        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        assert!(outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(inner_point, None, Modifiers::default());
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
        cx.simulate_mouse_move(outer_point, None, Modifiers::default());
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(299));
        cx.run_until_parked();
        assert!(!outer.read_with(cx, |view, _| view.is_open()));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(outer.read_with(cx, |view, _| view.is_open()));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn unmounted_hover_card_drops_its_pending_open(cx: &mut TestAppContext) {
        struct Page(Option<gpui::Entity<HoverCard>>);

        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.clone())
            }
        }

        let clock = cx.background_executor.clone();
        let (page, cx) = cx.add_window_view(|window, cx| {
            Page(Some(cx.new(|cx| {
                HoverCard::new(
                    |_, _| div().w(px(80.)).h(px(20.)).into_any_element(),
                    |_, _| div().child("Preview").into_any_element(),
                    HoverOptions::hover_card(),
                    window,
                    cx,
                )
            })))
        });
        let pointer = cx.debug_bounds("hover-trigger").unwrap().center();
        cx.simulate_mouse_move(pointer, None, Modifiers::default());
        let card = page.update(cx, |page, cx| {
            let card = page.0.take().unwrap();
            assert!(card.read(cx).timer.is_some());
            cx.notify();
            card
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        clock.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(card.read_with(cx, |card, _| !card.is_open() && card.timer.is_none()));
    }

    #[gpui::test]
    fn disabled_tooltip_can_open_by_controller(cx: &mut TestAppContext) {
        let (tip, cx) = cx.add_window_view(|window, cx| {
            Tooltip::new(
                "Details",
                |_, _| div().child("Trigger").into_any_element(),
                HoverOptions {
                    disabled: true,
                    delay: Duration::ZERO,
                    ..HoverOptions::default()
                },
                window,
                cx,
            )
        });
        let controller = Tooltip::controller(&tip);
        cx.update(|window, cx| {
            let focus = tip.read(cx).focus.clone();
            let bounds = Bounds::new(gpui::point(px(20.), px(20.)), gpui::size(px(30.), px(10.)));
            controller.enter(
                None,
                bounds,
                focus.clone(),
                HoverReason::TriggerHover,
                window,
                cx,
            );
            controller.enter(None, bounds, focus, HoverReason::TriggerFocus, window, cx);
            assert!(!controller.is_open(cx));
            assert!(controller.open(None, Some(bounds), cx));
            assert!(controller.is_open(cx));
            assert!(controller.close(cx));
        });
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn a_later_persistent_popup_stays_under_visible_toasts(cx: &mut TestAppContext) {
        use crate::overlays::{OverlayHost, Placement, Popup};

        let toaster_ref = Rc::new(RefCell::new(None));
        let (host, cx) = cx.add_window_view(|window, cx| {
            let toaster = cx.new(|cx| Toaster::new(window, cx));
            *toaster_ref.borrow_mut() = Some(toaster.clone());
            OverlayHost::new(toaster, window, cx)
        });
        let toaster = toaster_ref.borrow_mut().take().unwrap();
        let id = toaster.update(cx, |view, cx| {
            let mut toast = Toast::new("Saved");
            toast.duration = ToastDuration::Persistent;
            view.push(toast, cx)
        });
        let popup = Popup::new(
            "Persistent",
            Placement::new(Bounds::new(
                gpui::point(px(0.), px(0.)),
                gpui::size(px(320.), px(1.)),
            )),
            |_, _| {
                div()
                    .id("persistent-body")
                    .debug_selector(|| "persistent-body".into())
                    .w(px(320.))
                    .h(px(120.))
                    .into_any_element()
            },
        )
        .dismissible(false)
        .auto_focus(false);
        let layer = host.update_in(cx, |host, window, cx| host.open(popup, window, cx).0);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let close = cx.debug_bounds("toast-close").unwrap().center();
        assert!(cx.debug_bounds("persistent-body").unwrap().contains(&close));
        cx.simulate_click(close, Modifiers::default());
        assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(layer));
    }

    #[gpui::test]
    fn toast_dismiss_focus_uses_adjacent_item_before_returning(cx: &mut TestAppContext) {
        struct Page {
            focus: FocusHandle,
            toaster: gpui::Entity<Toaster>,
        }

        impl Render for Page {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(div().id("page-focus").track_focus(&self.focus))
                    .child(self.toaster.clone())
            }
        }

        let (page, cx) = cx.add_window_view(|window, cx| Page {
            focus: cx.focus_handle(),
            toaster: cx.new(|cx| Toaster::new(window, cx)),
        });
        let (page_focus, toaster) =
            page.read_with(cx, |page, _| (page.focus.clone(), page.toaster.clone()));
        let (c, b, a) = toaster.update(cx, |view, cx| {
            let c = view.push(Toast::new("C"), cx);
            let b = view.push(Toast::new("B"), cx);
            let a = view.push(Toast::new("A"), cx);
            (c, b, a)
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            page_focus.focus(window, cx);
            window.draw(cx).clear(cx);
        });
        cx.simulate_keystrokes("f6");
        toaster.update_in(cx, |view, window, cx| {
            let focus = |toaster: &Toaster, id: &SharedString| {
                toaster
                    .items
                    .iter()
                    .find(|item| &item.id == id)
                    .unwrap()
                    .focus
                    .clone()
            };
            focus(view, &b).focus(window, cx);
            assert!(view.dismiss(&b, window, cx));
            assert!(focus(view, &c).is_focused(window));
            assert!(view.dismiss(&c, window, cx));
            assert!(focus(view, &a).is_focused(window));
            assert!(view.dismiss(&a, window, cx));
            assert!(page_focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn tooltip_trigger_payload_arrives_before_the_open_event(cx: &mut TestAppContext) {
        let (tip, cx) = cx.add_window_view(|window, cx| {
            Tooltip::with_payload(
                "Day",
                |_, _| div().child("Trigger").into_any_element(),
                |payload: Option<&&str>, _, _| {
                    div()
                        .child(payload.copied().unwrap_or(""))
                        .into_any_element()
                },
                HoverOptions {
                    delay: Duration::ZERO,
                    ..HoverOptions::default()
                },
                window,
                cx,
            )
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let controller = Tooltip::controller(&tip);
        cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
        cx.update(|_, cx| {
            controller.close(cx);
            assert!(!controller.is_open(cx));
        });
        let observed_payload = changes.clone();
        let observed_open = changes.clone();
        let subscriptions = cx.update(|_, cx| {
            (
                cx.subscribe(&tip, move |_, event: &HoverPayloadChanged<&str>, _| {
                    observed_payload
                        .borrow_mut()
                        .push(("payload", event.payload));
                    assert_eq!(event.reason, HoverReason::TriggerHover);
                }),
                cx.subscribe(&tip, move |entity, event: &HoverChanged, cx| {
                    let label = if event.open { "open" } else { "close" };
                    observed_open
                        .borrow_mut()
                        .push((label, entity.read(cx).payload));
                }),
            )
        });
        for (payload, x) in [("Mon", 10.), ("Tue", 50.)] {
            cx.update(|window, cx| {
                let anchor = Bounds::new(gpui::point(px(x), px(20.)), gpui::size(px(30.), px(10.)));
                controller.enter(
                    Some(payload),
                    anchor,
                    cx.focus_handle(),
                    HoverReason::TriggerHover,
                    window,
                    cx,
                );
                assert_eq!(controller.payload(cx), Some(payload));
            });
        }
        cx.update(|_, cx| assert!(controller.close(cx)));
        assert_eq!(
            *changes.borrow(),
            [
                ("payload", Some("Mon")),
                ("open", Some("Mon")),
                ("payload", Some("Tue")),
                ("close", Some("Tue")),
            ]
        );
        drop(subscriptions);
    }

    #[gpui::test]
    fn tooltip_reopening_with_equal_payload_emits_once(cx: &mut TestAppContext) {
        let (tip, cx) = cx.add_window_view(|window, cx| {
            Tooltip::with_payload(
                "Day",
                |_, _| div().child("Day").into_any_element(),
                |_: Option<&&str>, _, _| div().into_any_element(),
                HoverOptions {
                    delay: Duration::ZERO,
                    ..HoverOptions::default()
                },
                window,
                cx,
            )
            .deduplicate_payloads()
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let controller = Tooltip::controller(&tip);
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&tip, move |_, event: &HoverPayloadChanged<&str>, _| {
                observed.borrow_mut().push((event.payload, event.reason));
            })
        });
        for _ in 0..2 {
            cx.update(|_, cx| assert!(controller.open(Some("Mon"), None, cx)));
            cx.update(|_, cx| assert!(controller.close(cx)));
        }
        assert_eq!(*events.borrow(), [(Some("Mon"), HoverReason::Imperative)]);
    }

    #[gpui::test]
    fn tooltip_payload_veto_keeps_value_but_changes_trigger(cx: &mut TestAppContext) {
        let (tip, cx) = cx.add_window_view(|window, cx| {
            Tooltip::with_payload(
                "Day",
                |_, _| div().child("Day").into_any_element(),
                |_: Option<&&str>, _, _| div().into_any_element(),
                HoverOptions {
                    delay: Duration::ZERO,
                    ..HoverOptions::default()
                },
                window,
                cx,
            )
            .with_payload_guard(|payload, _| payload != Some(&"Tue"))
        });
        let controller = Tooltip::controller(&tip);
        cx.update(|window, cx| {
            for (payload, x) in [("Mon", 20.), ("Tue", 80.)] {
                let bounds = Bounds::new(gpui::point(px(x), px(20.)), gpui::size(px(30.), px(10.)));
                let focus = cx.focus_handle();
                controller.enter(
                    Some(payload),
                    bounds,
                    focus.clone(),
                    HoverReason::TriggerHover,
                    window,
                    cx,
                );
                assert!(controller.is_open(cx));
                assert_eq!(controller.payload(cx), Some("Mon"));
                assert!(tip.read(cx).last_trigger.as_ref() == Some(&focus));
            }
        });
    }

    #[gpui::test]
    fn hover_card_open_veto_leaves_content_unmounted(cx: &mut TestAppContext) {
        let (card, cx) = cx.add_window_view(|window, cx| {
            HoverCard::new(
                |_, _| div().child("Trigger").into_any_element(),
                |_, _| div().child("Content").into_any_element(),
                HoverOptions::hover_card(),
                window,
                cx,
            )
            .with_open_guard(|_, _| false)
        });
        let controller = HoverCard::controller(&card);
        cx.update(|window, cx| {
            assert!(!controller.open(Some(()), None, cx));
            assert!(!controller.is_open(cx));
            assert_eq!(controller.payload(cx), None);
            window.draw(cx).clear(cx);
        });
        assert!(cx.debug_bounds("hover-content").is_none());
    }

    #[gpui::test]
    fn toast_timeout_veto_restarts_original_duration(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
        let attempts = Rc::new(RefCell::new(Vec::new()));
        let observed = attempts.clone();
        let id = toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            view.set_default_duration(Duration::from_millis(100));
            let mut toast = Toast::new("Timed");
            toast.on_dismiss = Some(Box::new(move |reason| {
                let mut attempts = observed.borrow_mut();
                attempts.push(reason);
                attempts.len() > 1
            }));
            let id = view.push(toast, cx);
            view.set_default_duration(Duration::from_secs(5));
            id
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(*attempts.borrow(), [ToastDismissReason::Timeout]);
        assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
        clock.advance_clock(Duration::from_millis(99));
        cx.run_until_parked();
        assert_eq!(attempts.borrow().len(), 1);
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert_eq!(*attempts.borrow(), [ToastDismissReason::Timeout; 2]);
        assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
    }

    #[gpui::test]
    fn hover_controller_replaces_and_retains_payload(cx: &mut TestAppContext) {
        let rendered = Rc::new(Cell::new(None));
        let observed = rendered.clone();
        let (card, cx) = cx.add_window_view(|window, cx| {
            HoverCard::with_payload(
                |_, _| div().child("Trigger").into_any_element(),
                move |payload: Option<&u32>, _, _| {
                    observed.set(payload.copied());
                    div().into_any_element()
                },
                HoverOptions::hover_card(),
                window,
                cx,
            )
            .with_trigger_payload(1)
        });
        let controller = HoverCard::controller(&card);
        cx.update(|window, cx| {
            assert!(controller.set_open(true, cx));
            assert_eq!(controller.payload(cx), Some(1));
            let anchor = Bounds::new(gpui::point(px(20.), px(20.)), gpui::size(px(30.), px(10.)));
            assert!(controller.open(Some(2), Some(anchor), cx));
            window.draw(cx).clear(cx);
        });
        assert_eq!(rendered.get(), Some(2));
        cx.simulate_keystrokes("escape");
        cx.update(|_, cx| {
            assert!(!controller.is_open(cx));
            assert_eq!(controller.payload(cx), Some(2));
        });
    }

    #[gpui::test]
    fn progress_handles_unknown_and_clamped_readings(cx: &mut TestAppContext) {
        let (progress, cx) = cx.add_window_view(|_, cx| Progress::new("Upload", cx));
        assert_eq!(
            progress.read_with(cx, |view, _| view.state().status),
            ProgressStatus::Indeterminate
        );
        progress.update(cx, |view, cx| {
            view.set_range(20., 60., cx);
            view.set_value(Some(40.), cx);
        });
        assert_eq!(
            progress.read_with(cx, |view, _| view.state()),
            ProgressState {
                value: Some(40.),
                percent: Some(50.),
                status: ProgressStatus::Progressing
            }
        );
        progress.update(cx, |view, cx| view.set_value(Some(80.), cx));
        assert_eq!(
            progress.read_with(cx, |view, _| view.state().percent),
            Some(100.)
        );
        assert_eq!(
            progress.read_with(cx, |view, _| view.state().status),
            ProgressStatus::Complete
        );
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn toast_swipe_resists_wrong_direction_and_reports_discard(cx: &mut TestAppContext) {
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let dismissed = Rc::new(Cell::new(None));
        let seen = dismissed.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&toaster, move |_, event: &ToastDismissed, _| {
                seen.set(Some(event.reason));
            })
        });
        let id = toaster.update(cx, |view, cx| {
            let mut toast = Toast::new("Swipe me");
            toast.duration = ToastDuration::Persistent;
            view.push(toast, cx)
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        let bounds = cx.debug_bounds("toast-item").unwrap();
        let start = gpui::point(bounds.left() + px(20.), bounds.top() + px(16.));
        let wrong = start - gpui::point(px(70.), px(0.));
        let right = start + gpui::point(px(320.), px(0.));
        let left_button = gpui::MouseButton::Left;
        let modifiers = Modifiers::default();
        cx.simulate_mouse_move(start, None, modifiers);
        cx.simulate_mouse_down(start, left_button, modifiers);
        cx.simulate_mouse_move(wrong, left_button, modifiers);
        let resisted = -4. * (70_f32 / 4.).ln_1p();
        assert_eq!(
            toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
            resisted
        );
        cx.simulate_mouse_up(wrong, left_button, modifiers);
        assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
        assert_eq!(dismissed.get(), None);
        cx.simulate_mouse_move(start, None, modifiers);
        cx.simulate_mouse_down(start, left_button, modifiers);
        cx.simulate_mouse_move(right, left_button, modifiers);
        assert_eq!(
            toaster.read_with(cx, |view, _| view.swipe.as_ref().unwrap().offset),
            320.
        );
        cx.simulate_mouse_up(right, left_button, modifiers);
        assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
        assert_eq!(dismissed.get(), Some(ToastDismissReason::Swipe));

        let id = toaster.update(cx, |view, cx| view.push(Toast::new("Still clickable"), cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let close = cx.debug_bounds("toast-close").unwrap().center();
        let upward = close - gpui::point(px(0.), px(20.));
        cx.simulate_mouse_move(close, None, modifiers);
        cx.simulate_mouse_down(close, left_button, modifiers);
        cx.simulate_mouse_move(upward, left_button, modifiers);
        cx.simulate_mouse_move(close, left_button, modifiers);
        cx.simulate_mouse_up(close, left_button, modifiers);
        assert!(toaster.read_with(cx, |view, _| view.contains(&id)));
        cx.simulate_click(close, modifiers);
        assert_eq!(dismissed.get(), Some(ToastDismissReason::ClosePress));
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn toast_progress_freezes_while_paused_and_resumes(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            let mut toast = Toast::new("Timed");
            toast.duration = ToastDuration::Timed(Duration::from_secs(4));
            toast.show_progress = true;
            view.push(toast, cx);
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let full = cx.debug_bounds("progress-indicator").unwrap().size.width;
        clock.advance_clock(Duration::from_secs(1));
        toaster.update(cx, |view, cx| view.set_paused(true, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let paused = cx.debug_bounds("progress-indicator").unwrap().size.width;
        assert!(paused < full);
        clock.advance_clock(Duration::from_secs(2));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            cx.debug_bounds("progress-indicator").unwrap().size.width,
            paused
        );
        toaster.update(cx, |view, cx| view.set_paused(false, cx));
        clock.advance_clock(Duration::from_secs(1));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("progress-indicator").unwrap().size.width < paused);
    }

    #[gpui::test]
    fn toast_queue_resumes_remaining_time_after_focus_leaves(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let duration = Duration::from_millis(100);
        let (old, new) = toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            view.set_max_visible(1, cx);
            view.set_default_duration(duration);
            let old = view.push(Toast::new("Old"), cx);
            let new = view.push(Toast::new("New"), cx);
            (old, new)
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        cx.simulate_mouse_move(gpui::point(px(350.), px(120.)), None, Modifiers::default());
        clock.advance_clock(Duration::from_millis(40));
        cx.simulate_keystrokes("f6");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        clock.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(toaster.read_with(cx, |view, _| view.contains(&new)));
        cx.simulate_keystrokes("f6");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        assert!(!toaster.read_with(cx, |view, _| view.contains(&new)));
        assert!(toaster.read_with(cx, |view, _| view.contains(&old)));
        clock.advance_clock(duration);
        cx.run_until_parked();
        assert!(!toaster.read_with(cx, |view, _| view.contains(&old)));
    }

    #[gpui::test]
    fn toast_exit_freezes_progress_and_holds_timers_under_pointer(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let outside = gpui::point(px(350.), px(120.));
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        let (other, closing) = toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            view.set_default_duration(Duration::from_millis(100));
            let other = view.push(Toast::new("Saved"), cx);
            let mut toast = Toast::new("Deleted");
            toast.show_progress = true;
            (other, view.push(toast, cx))
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(40));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let pointer = cx.debug_bounds("progress-indicator").unwrap().center();
        cx.simulate_mouse_move(pointer, None, Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let frozen = cx.debug_bounds("progress-indicator").unwrap().size.width;
        toaster.update_in(cx, |view, window, cx| {
            assert!(view.dismiss(&closing, window, cx))
        });
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        clock.advance_clock(TOAST_EXIT_DURATION - Duration::from_millis(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            cx.debug_bounds("progress-indicator").unwrap().size.width,
            frozen
        );
        assert!(toaster.read_with(cx, |view, _| view.contains(&other)));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("progress-indicator").is_none());
        clock.advance_clock(Duration::from_millis(60));
        cx.run_until_parked();
        assert!(!toaster.read_with(cx, |view, _| view.contains(&other)));
    }

    #[gpui::test]
    fn pending_toast_action_holds_only_its_own_countdown(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let outside = gpui::point(px(350.), px(120.));
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        let (other, acted) = toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            view.set_default_duration(Duration::from_millis(100));
            let other = view.push(Toast::new("Saved"), cx);
            let mut toast = Toast::new("Deleted");
            let mut action = ToastAction::new("Undo", |_, cx| {
                let timer = cx.background_executor().timer(Duration::from_millis(200));
                cx.background_executor().spawn(async move {
                    timer.await;
                    Ok(())
                })
            });
            action.dismiss = false;
            toast.action = Some(action);
            (other, view.push(toast, cx))
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let action = cx.debug_bounds("toast-action").unwrap().center();
        cx.simulate_click(action, Modifiers::default());
        cx.simulate_mouse_move(outside, None, Modifiers::default());
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!toaster.read_with(cx, |view, _| view.contains(&other)));
        assert!(toaster.read_with(cx, |view, _| view.contains(&acted)));
        clock.advance_clock(Duration::from_millis(199));
        cx.run_until_parked();
        assert!(toaster.read_with(cx, |view, _| view.contains(&acted)));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        assert!(!toaster.read_with(cx, |view, _| view.contains(&acted)));
    }

    #[gpui::test]
    fn toast_action_failure_follows_the_queued_toast(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let acted = toaster.update_in(cx, |view, window, cx| {
            window.activate_window();
            view.set_max_visible(1, cx);
            let mut toast = Toast::new("Saved");
            toast.duration = ToastDuration::Persistent;
            toast.action = Some(ToastAction::new("Undo", |_, cx| {
                let timer = cx.background_executor().timer(Duration::from_millis(200));
                cx.background_executor().spawn(async move {
                    timer.await;
                    Err("offline".into())
                })
            }));
            view.push(toast, cx)
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let action = cx.debug_bounds("toast-action").unwrap().center();
        cx.simulate_click(action, Modifiers::default());
        let newer = toaster.update(cx, |view, cx| {
            let mut toast = Toast::new("Newer");
            toast.duration = ToastDuration::Persistent;
            view.push(toast, cx)
        });
        clock.advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("toast-error").is_none());
        toaster.update_in(cx, |view, window, cx| {
            assert!(view.dismiss(&newer, window, cx))
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("toast-error").is_some());
        toaster.read_with(cx, |view, _| {
            let item = view.items.iter().find(|item| item.id == acted).unwrap();
            assert_eq!(item.error.as_deref(), Some("offline"));
            assert!(item.action.is_none());
        });
        toaster.update_in(cx, |view, window, cx| {
            assert!(view.dismiss(&acted, window, cx))
        });
        clock.advance_clock(TOAST_EXIT_DURATION);
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("toast-error").is_none());
    }

    #[gpui::test]
    fn keyboard_action_runs_and_dismisses_toast(cx: &mut TestAppContext) {
        let (toaster, cx) = cx.add_window_view(Toaster::new);
        let called = Rc::new(Cell::new(false));
        let seen = called.clone();
        let dismissal = Rc::new(Cell::new(None));
        let dismissed = dismissal.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&toaster, move |_, event: &ToastButtonDismissed, _| {
                dismissed.set(Some((event.dismissal.reason, event.source)));
            })
        });
        let id = toaster.update(cx, |view, cx| {
            let mut toast = Toast::new("Deleted");
            toast.action = Some(ToastAction::with_source("Undo", move |source, _, _| {
                assert_eq!(source, ToastActivation::Keyboard);
                seen.set(true);
                Task::ready(Ok(()))
            }));
            view.push(toast, cx)
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_keystrokes("f6");
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
            window.draw(cx).clear(cx);
        });
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert!(called.get());
        assert_eq!(
            dismissal.get(),
            Some((ToastDismissReason::Action, ToastActivation::Keyboard))
        );
        assert!(!toaster.read_with(cx, |view, _| view.contains(&id)));
    }
}
