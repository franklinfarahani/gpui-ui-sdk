//! Window-local overlay hosting, focus, dismissal and positioning.

mod agent;
mod drawer_touch;

pub use agent::{PopupAgentButton, PopupControl};

use crate::kernel::{
    ActionResult, CanceledAction, ChangeReason, DismissAttemptDetails, DismissAttemptReason,
    InputEvent, Pending, is_dismissal, is_focus_from_keyboard,
};
use crate::motion::{Presence, PresenceMotion, animate_in, animate_out};
use drawer_touch::DrawerTouch;
use futures_channel::oneshot;
use gpui::{
    Anchor, AnyElement, App, Bounds, ClickEvent, Context, DispatchPhase, Element, ElementId,
    Entity, EventEmitter, FocusHandle, Focusable, GlobalElementId, InspectorElementId,
    KeyDownEvent, LayoutId, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Role, ScrollEvent, SharedString, Subscription, Task, WeakEntity,
    Window, accesskit, anchored, canvas, deferred, div, point, prelude::*, px, rgb, rgba,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::Duration,
};

/// Interaction permitted outside a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modality {
    /// The page remains interactive and focus may leave.
    #[default]
    NonModal,
    /// The page remains interactive, but keyboard focus stays in the layer.
    TrapFocus,
    /// Outside pointer presses are consumed, but focus may leave.
    Pointer,
    /// Outside pointer presses and scrolling are consumed, and focus stays inside.
    Modal,
}

impl Modality {
    fn traps(self) -> bool {
        matches!(self, Self::TrapFocus | Self::Modal)
    }

    fn blocks(self) -> bool {
        matches!(self, Self::Pointer | Self::Modal)
    }
}

/// What initiated a popup opening or supplied its payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenReason {
    /// The surface was already open when the host mounted it.
    Initial,
    /// An application controller requested the change.
    #[default]
    Programmatic,
    /// An agent activated the popup.
    Agent,
    /// A native trigger was activated.
    TriggerPress,
    /// The pointer rested over a trigger.
    TriggerHover,
    /// Keyboard navigation focused a trigger.
    TriggerFocus,
}

/// Native input used at the popup's current trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerModality {
    /// A mouse or another non-touch pointer.
    Pointer,
    /// A keyboard or accessibility activation.
    Keyboard,
    /// A touch tap.
    Touch,
}

// A popup can outlive the action that opened it. Its result never holds
// the triggering control pending (upstream `popupResult`).
impl crate::kernel::PromiseLike for oneshot::Receiver<OverlayResult> {}

impl ActionResult for oneshot::Receiver<OverlayResult> {
    fn into_pending(self) -> Result<Option<Pending>, CanceledAction> {
        Ok(None)
    }
}

/// A layer in one window's overlay stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(u64);

/// Emitted by the host after a layer opens or closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverlayEvent {
    /// The layer has been added to the host.
    Opened(LayerId),
    /// The layer has closed and optionally supplied a return value.
    Closed {
        /// The closed layer.
        id: LayerId,
        /// The reason it closed.
        reason: ChangeReason,
        /// A value submitted by a close control or controller.
        value: Option<SharedString>,
    },
}

/// The outcome delivered once to an awaiting popup controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlayResult {
    /// Why the popup closed.
    pub reason: ChangeReason,
    /// The value supplied by the close control or controller, if any.
    pub value: Option<SharedString>,
}

/// Window edge used by a drawer or an anchored popup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// Top edge.
    Top,
    /// Right edge.
    Right,
    /// Bottom edge.
    #[default]
    Bottom,
    /// Left edge.
    Left,
}

/// Alignment along the edge of an anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    /// Left for horizontal edges and top for vertical edges.
    Start,
    /// Center along the edge.
    #[default]
    Center,
    /// Right for horizontal edges and bottom for vertical edges.
    End,
}

/// Anchoring options in window coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    /// Trigger bounds. Presses on the trigger count as inside.
    pub anchor: Bounds<Pixels>,
    /// Preferred side of the trigger.
    pub side: Side,
    /// Alignment along that side.
    pub alignment: Alignment,
    /// Distance from the anchor.
    pub gap: Pixels,
    /// Distance to try to preserve at the viewport edges.
    pub margin: Pixels,
}

impl Placement {
    /// Center on the bottom edge of the anchor with a four-pixel gap.
    #[must_use]
    pub fn new(anchor: Bounds<Pixels>) -> Self {
        Self {
            anchor,
            side: Side::Bottom,
            alignment: Alignment::Center,
            gap: px(4.),
            margin: px(8.),
        }
    }

    fn anchors(self) -> (Anchor, Anchor, Point<Pixels>) {
        use Alignment::*;
        use Anchor::*;
        let (target, panel, offset) = match self.side {
            Side::Top => (
                [TopLeft, TopCenter, TopRight],
                [BottomLeft, BottomCenter, BottomRight],
                point(px(0.), -self.gap),
            ),
            Side::Bottom => (
                [BottomLeft, BottomCenter, BottomRight],
                [TopLeft, TopCenter, TopRight],
                point(px(0.), self.gap),
            ),
            Side::Left => (
                [TopLeft, LeftCenter, BottomLeft],
                [TopRight, RightCenter, BottomRight],
                point(-self.gap, px(0.)),
            ),
            Side::Right => (
                [TopRight, RightCenter, BottomRight],
                [TopLeft, LeftCenter, BottomLeft],
                point(self.gap, px(0.)),
            ),
        };
        let index = match self.alignment {
            Start => 0,
            Center => 1,
            End => 2,
        };
        (target[index], panel[index], offset)
    }
}

/// Places a surface next to its anchor, flipping and shifting to stay within the window.
pub fn popup(placement: Placement, content: impl IntoElement) -> impl IntoElement {
    deferred(anchored_popup(placement, content))
}

fn anchored_popup(placement: Placement, content: impl IntoElement) -> impl IntoElement {
    let (target, panel, offset) = placement.anchors();
    anchored()
        .anchor(panel)
        .attach(placement.anchor, target)
        .offset(offset)
        .snap_to_window_with_margin(placement.margin)
        .child(content)
}

#[derive(Debug, Clone, Copy)]
enum Presentation {
    Center,
    Anchored(Placement),
    Drawer(Side),
    Custom(Option<Point<Pixels>>),
}

type Content = Rc<dyn Fn(Option<&SharedString>, &mut Window, &mut Context<Popup>) -> AnyElement>;
type Contains = Rc<dyn Fn(Point<Pixels>) -> bool>;
type ExitPaint = Rc<dyn Fn(Bounds<Pixels>, f32, &mut Window, &mut App)>;

type CloseRequest = Rc<dyn Fn(ChangeReason, Option<&str>) -> bool>;

#[derive(Debug)]
struct DrawerState {
    points: Vec<Pixels>,
    default_point: Pixels,
    index: usize,
    modal_above: Option<usize>,
    gesture_start: Option<Point<Pixels>>,
    travel: Pixels,
    touch: Option<DrawerTouch>,
}

impl Side {
    fn drawer_travel(self, start: Point<Pixels>, end: Point<Pixels>) -> Pixels {
        match self {
            Self::Top => end.y - start.y,
            Self::Bottom => start.y - end.y,
            Self::Left => end.x - start.x,
            Self::Right => start.x - end.x,
        }
    }
}

type PayloadChanged = Rc<dyn Fn(Option<&str>, OpenReason)>;
type OpenRequest = Rc<dyn Fn(Option<&str>) -> bool>;
type PayloadFilter = Rc<dyn Fn(&str) -> bool>;

/// A configurable native overlay surface shared by dialogs, drawers, popovers and custom layers.
pub struct Popup {
    title: SharedString,
    description: Option<SharedString>,
    payload: Option<SharedString>,
    allow_payload: Option<PayloadFilter>,
    allow_open: Option<OpenRequest>,
    payload_changed: Option<PayloadChanged>,
    open_reason: OpenReason,
    active_trigger: Option<ElementId>,
    trigger_modality: Option<TriggerModality>,
    shared_trigger_group: Option<ElementId>,
    shared_trigger_bounds: Vec<Bounds<Pixels>>,
    preserve_opening_focus: bool,
    action: Option<Task<()>>,
    action_error: Option<SharedString>,
    role: Role,
    content: Content,
    presentation: Presentation,
    modality: Modality,
    outside: Option<bool>,
    outside_release: bool,
    escape: bool,
    blur: bool,
    focus_out: bool,
    dismissible: bool,
    auto_focus: bool,
    initial_focus: Option<FocusHandle>,
    final_focus: Option<FocusHandle>,
    allow_close: Option<CloseRequest>,
    controlled: bool,
    on_refused: Option<Rc<dyn Fn(DismissAttemptDetails)>>,
    contains: Option<Contains>,
    drawer: Option<DrawerState>,
    mounted: Option<Mounted>,
    agent_binding: Option<agent::PopupBinding>,
    agent_buttons: Vec<PopupAgentButton>,
    motion: Option<PresenceMotion>,
    exit_paint: Option<ExitPaint>,
}

impl std::fmt::Debug for Popup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Popup")
            .field("title", &self.title)
            .field("description", &self.description)
            .field("payload", &self.payload)
            .field("open_reason", &self.open_reason)
            .field("active_trigger", &self.active_trigger)
            .field("trigger_modality", &self.trigger_modality)
            .field("shared_trigger_group", &self.shared_trigger_group)
            .field("shared_trigger_bounds", &self.shared_trigger_bounds)
            .field("preserve_opening_focus", &self.preserve_opening_focus)
            .field("action", &self.action)
            .field("action_error", &self.action_error)
            .field("role", &self.role)
            .field("presentation", &self.presentation)
            .field("modality", &self.modality)
            .field("outside", &self.outside)
            .field("outside_release", &self.outside_release)
            .field("escape", &self.escape)
            .field("blur", &self.blur)
            .field("focus_out", &self.focus_out)
            .field("dismissible", &self.dismissible)
            .field("auto_focus", &self.auto_focus)
            .field("initial_focus", &self.initial_focus)
            .field("final_focus", &self.final_focus)
            .field("controlled", &self.controlled)
            .field("drawer", &self.drawer)
            .field("mounted", &self.mounted)
            .field("agent_binding", &self.agent_binding)
            .field("agent_buttons", &self.agent_buttons)
            .field("motion", &self.motion)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct Mounted {
    host: WeakEntity<OverlayHost>,
    active: bool,
    id: LayerId,
    focus: FocusHandle,
    start: FocusHandle,
    end: FocusHandle,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    presence: Option<Entity<Presence>>,
}

impl Popup {
    /// Builds a non-modal, anchored popup.
    pub fn new(
        title: impl Into<SharedString>,
        placement: Placement,
        content: impl Fn(&mut Window, &mut Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        Self::surface(title, Presentation::Anchored(placement), content)
    }

    /// Centers a modal surface in the overlay host. Alert dialogs reject outside presses.
    pub fn centered(
        title: impl Into<SharedString>,
        role: Role,
        content: impl Fn(&mut Window, &mut Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        let mut popup = Self::surface(title, Presentation::Center, content);
        popup.role = role;
        popup.modality = Modality::Modal;
        popup.outside_release = true;
        if role == Role::AlertDialog {
            popup.outside = Some(false);
        }
        popup
    }

    fn surface(
        title: impl Into<SharedString>,
        presentation: Presentation,
        content: impl Fn(&mut Window, &mut Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            description: None,
            payload: None,
            allow_payload: None,
            allow_open: None,
            payload_changed: None,
            open_reason: OpenReason::Programmatic,
            active_trigger: None,
            trigger_modality: None,
            shared_trigger_group: None,
            shared_trigger_bounds: Vec::new(),
            preserve_opening_focus: false,
            action: None,
            action_error: None,
            role: Role::Dialog,
            content: Rc::new(move |_, window, cx| content(window, cx)),
            presentation,
            modality: Modality::NonModal,
            outside: None,
            outside_release: false,
            escape: true,
            blur: false,
            focus_out: false,
            dismissible: true,
            auto_focus: true,
            initial_focus: None,
            final_focus: None,
            allow_close: None,
            controlled: false,
            on_refused: None,
            contains: None,
            drawer: None,
            mounted: None,
            agent_binding: None,
            agent_buttons: Vec::new(),
            motion: None,
            exit_paint: None,
        }
    }

    /// Sets the payload available to the content on its first render.
    #[must_use]
    pub fn with_payload(mut self, payload: impl Into<SharedString>) -> Self {
        self.payload = Some(payload.into());
        self
    }

    /// Renders content with the current payload.
    #[must_use]
    pub fn payload_content(
        mut self,
        content: impl Fn(Option<&SharedString>, &mut Window, &mut Context<Self>) -> AnyElement + 'static,
    ) -> Self {
        self.content = Rc::new(content);
        self
    }

    /// Returns the current content payload.
    #[must_use]
    pub fn payload(&self) -> Option<&SharedString> {
        self.payload.as_ref()
    }

    /// Updates the content without reopening the popup or moving focus.
    pub fn set_payload(&mut self, payload: Option<SharedString>, cx: &mut Context<Self>) {
        if self.payload != payload {
            self.payload = payload;
            cx.notify();
        }
    }

    /// Allows a live payload handover to be refused before its payload or anchor changes.
    #[must_use]
    pub fn on_payload_request(mut self, allow: impl Fn(&str) -> bool + 'static) -> Self {
        self.allow_payload = Some(Rc::new(allow));
        self
    }

    /// Shares one mounted surface between triggers that build this popup with the same group.
    #[must_use]
    pub fn shared_trigger_group(mut self, group: impl Into<ElementId>) -> Self {
        self.shared_trigger_group = Some(group.into());
        self
    }

    /// Includes sibling trigger bounds in the popup's pointer region so a press can take it over.
    #[must_use]
    pub fn shared_trigger_bounds(
        mut self,
        bounds: impl IntoIterator<Item = Bounds<Pixels>>,
    ) -> Self {
        self.shared_trigger_bounds = bounds.into_iter().collect();
        self
    }

    /// Lets a trigger or controller refuse an opening request after inspecting its proposed payload.
    #[must_use]
    pub fn on_open_request(mut self, allow: impl Fn(Option<&str>) -> bool + 'static) -> Self {
        self.allow_open = Some(Rc::new(allow));
        self
    }

    /// Observes payload changes accepted from a trigger or a controller.
    #[must_use]
    pub fn on_payload_change(
        mut self,
        changed: impl Fn(Option<&str>, OpenReason) + 'static,
    ) -> Self {
        self.payload_changed = Some(Rc::new(changed));
        self
    }

    /// Reports the cause of the opening, including after a trigger handover.
    #[must_use]
    pub fn open_reason(&self) -> OpenReason {
        self.open_reason
    }

    /// Returns the identifier of the current trigger, when supplied.
    #[must_use]
    pub fn active_trigger(&self) -> Option<&ElementId> {
        self.active_trigger.as_ref()
    }

    /// Reports the input most recently used at the popup's current trigger.
    #[must_use]
    pub fn trigger_modality(&self) -> Option<TriggerModality> {
        self.trigger_modality
    }

    fn notify_payload(&self, reason: OpenReason) {
        if let Some(changed) = &self.payload_changed {
            changed(self.payload.as_deref(), reason);
        }
    }

    fn accepts_open(&mut self, previous: Option<SharedString>) -> bool {
        let changed = self.payload.is_some() && self.payload != previous;
        if changed {
            self.notify_payload(self.open_reason);
        }
        if self
            .allow_open
            .as_ref()
            .is_some_and(|allow| !allow(self.payload.as_deref()))
        {
            if changed {
                self.payload = previous;
                self.notify_payload(self.open_reason);
            }
            return false;
        }
        true
    }

    /// Reports whether a close control is waiting for its action to finish.
    #[must_use]
    pub fn action_pending(&self) -> bool {
        self.action.is_some()
    }

    /// Returns the last action error until another action or close control is pressed.
    #[must_use]
    pub fn action_error(&self) -> Option<&SharedString> {
        self.action_error.as_ref()
    }

    /// Runs a close control's action. Success requests closure with the supplied value.
    /// Failure leaves the popup open and available for another attempt.
    pub fn submit_action(
        &mut self,
        value: Option<SharedString>,
        action: impl FnOnce(&mut Window, &mut Context<Self>) -> Task<Result<(), SharedString>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mounted) = &self.mounted else {
            return false;
        };
        if !mounted.active || mounted.host.upgrade().is_none() || self.action_pending() {
            return false;
        }
        let (id, host) = (mounted.id, mounted.host.clone());
        self.action_error = None;
        let task = action(window, cx);
        self.action = Some(cx.spawn_in(window, async move |_, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let _ = host.update(cx, |host, cx| {
                    let Some(entry) = host.entry(id) else { return };
                    let succeeded = result.is_ok();
                    entry.popup.update(cx, |popup, cx| {
                        popup.action = None;
                        popup.action_error = result.err();
                        cx.notify();
                    });
                    if succeeded {
                        host.request_close(id, ChangeReason::Action, value, window, cx);
                    }
                });
            });
        }));
        cx.notify();
        true
    }

    /// Builds and opens a popup on activation of a native trigger.
    /// The factory runs on activation and may return `None` to leave it closed.
    pub fn press_trigger<T: StatefulInteractiveElement>(
        mut trigger: T,
        host: &Entity<OverlayHost>,
        popup: impl Fn() -> Option<Popup> + 'static,
    ) -> T {
        let key = trigger.interactivity().element_id.clone();
        let host = host.downgrade();
        let key_target = key.clone();
        let key_host = host.clone();
        trigger
            .on_key_down(move |_, _, cx| {
                let Some(key) = &key_target else { return };
                let _ = key_host.update(cx, |host, cx| {
                    if let Some(entry) = host
                        .entries
                        .iter()
                        .rev()
                        .find(|entry| entry.press_trigger.as_ref() == Some(key))
                    {
                        entry.popup.update(cx, |popup, cx| {
                            if popup.trigger_modality != Some(TriggerModality::Keyboard) {
                                popup.trigger_modality = Some(TriggerModality::Keyboard);
                                cx.notify();
                            }
                        });
                    }
                });
            })
            .on_click(move |event, window, cx| {
                let _ = host.update(cx, |host, cx| {
                    if let Some(key) = &key
                        && let Some(entry) = host.entries.iter().rev().find(|entry| {
                            entry.press_trigger.as_ref() == Some(key)
                                && match entry.popup.read(cx).presentation {
                                    Presentation::Anchored(placement) => {
                                        matches!(event, ClickEvent::Keyboard(_))
                                            || placement.anchor.contains(&event.position())
                                    }
                                    _ => true,
                                }
                        })
                    {
                        host.close(entry.id, None, window, cx);
                    } else if let Some(mut popup) = popup() {
                        popup.open_reason = OpenReason::TriggerPress;
                        popup.trigger_modality = Some(match event {
                            ClickEvent::Mouse(_) => TriggerModality::Pointer,
                            ClickEvent::Keyboard(_) => TriggerModality::Keyboard,
                            ClickEvent::Touch(_) => TriggerModality::Touch,
                        });
                        popup.active_trigger = key.clone();
                        let id = if let Some(id) = host.shared_layer(&popup, cx) {
                            host.take_over(id, popup, cx);
                            id
                        } else if let Some((id, _)) = host.request_open(popup, window, cx) {
                            id
                        } else {
                            return;
                        };
                        if let Some(entry) = host.entries.iter_mut().find(|entry| entry.id == id) {
                            entry.press_trigger = key.clone();
                            entry.hover = None;
                            entry.focus_trigger = None;
                        }
                    }
                });
            })
    }

    /// Adds accessible descriptive text.
    #[must_use]
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Configures how the surface interacts with the rest of the window.
    /// Alert dialogs always retain full modality.
    #[must_use]
    pub fn modality(mut self, modality: Modality) -> Self {
        if self.role != Role::AlertDialog {
            self.modality = modality;
        }
        self
    }

    /// Updates how a mounted popup interacts with the window.
    pub fn set_modality(
        &mut self,
        modality: Modality,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.role != Role::AlertDialog && self.modality != modality {
            let previous = self.effective_modality();
            self.modality = modality;
            self.modality_changed(previous, window, cx);
        }
    }

    /// Sets whether normal dismissal gestures may close the surface.
    #[must_use]
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// Configures outside press dismissal. Alert dialogs always refuse it.
    #[must_use]
    pub fn close_on_outside_press(mut self, enabled: bool) -> Self {
        if self.role != Role::AlertDialog {
            self.outside = Some(enabled);
        }
        self
    }

    /// Configures dismissal via Escape.
    #[must_use]
    pub fn close_on_escape(mut self, enabled: bool) -> Self {
        self.escape = enabled;
        self
    }

    /// Configures dismissal when the window loses activation.
    #[must_use]
    pub fn close_on_blur(mut self, enabled: bool) -> Self {
        self.blur = enabled;
        self
    }

    /// Configures dismissal when focus moves outside a non-trapping surface.
    #[must_use]
    pub fn close_on_focus_out(mut self, enabled: bool) -> Self {
        self.focus_out = enabled;
        self
    }

    /// Sets whether opening the layer automatically moves keyboard focus.
    #[must_use]
    pub fn auto_focus(mut self, enabled: bool) -> Self {
        self.auto_focus = enabled;
        self
    }

    /// Sets the keyboard focus targets for opening and closing.
    #[must_use]
    pub fn focus_targets(
        mut self,
        initial: Option<FocusHandle>,
        final_focus: Option<FocusHandle>,
    ) -> Self {
        self.initial_focus = initial;
        self.final_focus = final_focus;
        self
    }

    /// Adds a predicate for extra regions treated as inside, such as another trigger.
    #[must_use]
    pub fn contains(mut self, contains: impl Fn(Point<Pixels>) -> bool + 'static) -> Self {
        self.contains = Some(Rc::new(contains));
        self
    }

    /// Vetoes any request to close. The second argument is the optional return value.
    #[must_use]
    pub fn on_close_request(
        mut self,
        allow: impl Fn(ChangeReason, Option<&str>) -> bool + 'static,
    ) -> Self {
        self.allow_close = Some(Rc::new(allow));
        self
    }

    /// Keeps the layer open after an accepted close request until its owner closes it
    /// with [`OverlayHost::apply_controlled_close`]. Use [`Self::on_close_request`] to
    /// observe or veto requests.
    #[must_use]
    pub fn controlled(mut self) -> Self {
        self.controlled = true;
        self
    }

    /// Called when a dismissal gesture is refused.
    #[must_use]
    pub fn on_dismiss_attempt(
        mut self,
        callback: impl Fn(DismissAttemptDetails) + 'static,
    ) -> Self {
        self.on_refused = Some(Rc::new(callback));
        self
    }

    /// Positions a custom layer at a point in window coordinates.
    #[must_use]
    pub fn at(mut self, origin: Point<Pixels>) -> Self {
        if matches!(self.presentation, Presentation::Custom(_)) {
            self.presentation = Presentation::Custom(Some(origin));
        }
        self
    }

    /// Fades in the surface and fades out its modal backdrop, respecting reduced motion.
    #[must_use]
    pub fn transition(mut self, motion: PresenceMotion) -> Self {
        self.motion = Some(motion);
        self
    }

    /// Supplies the surface's exit painting for an enabled transition.
    /// The painter receives the last panel bounds and its remaining opacity.
    #[must_use]
    pub fn paint_exit(
        mut self,
        paint: impl Fn(Bounds<Pixels>, f32, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.exit_paint = Some(Rc::new(paint));
        self
    }

    /// Updates the trigger bounds for a moving anchored surface.
    pub fn set_anchor(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if let Presentation::Anchored(placement) = &mut self.presentation {
            placement.anchor = bounds;
            cx.notify();
        }
    }

    /// Closes this layer from a content control, optionally returning a value.
    pub fn submit(&self, value: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mounted) = &self.mounted else { return };
        let id = mounted.id;
        let host = mounted.host.clone();
        // The host may read the surface to run the closing policy.
        window.defer(cx, move |window, cx| {
            let _ = host.update(cx, |host, cx| {
                host.request_close(id, ChangeReason::ClosePress, value, window, cx);
            });
        });
    }

    /// Returns the configured drawer snap index, if this surface is a drawer.
    #[must_use]
    pub fn snap_index(&self) -> Option<usize> {
        self.drawer.as_ref().map(|state| state.index)
    }

    /// Moves a drawer to an existing snap index.
    pub fn snap_to(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let previous_modality = self.effective_modality();
        let Some(drawer) = &mut self.drawer else {
            return false;
        };
        if index >= drawer.points.len() {
            return false;
        }
        let changed = drawer.index != index;
        drawer.index = index;
        drawer.travel = px(0.);
        drawer.touch = None;
        self.modality_changed(previous_modality, window, cx);
        changed
    }

    /// Replaces the available extents of a live drawer.
    /// Keeps its current extent when available, then prefers the configured default.
    pub fn set_snap_points(
        &mut self,
        points: impl IntoIterator<Item = Pixels>,
        modal_above: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous_modality = self.effective_modality();
        let points: Vec<_> = points.into_iter().collect();
        let Some(drawer) = &mut self.drawer else {
            return false;
        };
        if !Self::valid_snap_points(&points)
            || (drawer.points == points && drawer.modal_above == modal_above)
        {
            return false;
        }
        let current = drawer.points[drawer.index];
        drawer.index = points
            .iter()
            .position(|point| *point == current)
            .or_else(|| {
                points
                    .iter()
                    .position(|point| *point == drawer.default_point)
            })
            .unwrap_or(0);
        drawer.points = points;
        drawer.modal_above = modal_above;
        drawer.gesture_start = None;
        drawer.travel = px(0.);
        drawer.touch = None;
        self.modality_changed(previous_modality, window, cx);
        true
    }

    fn modality_changed(
        &self,
        previous_modality: Modality,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if previous_modality != self.effective_modality()
            && let Some(mounted) = &self.mounted
        {
            let host = mounted.host.clone();
            cx.defer_in(window, {
                let host = host.clone();
                move |_, _, cx| {
                    let _ = host.update(cx, |_, cx| cx.notify());
                }
            });
            window.on_next_frame(move |window, cx| {
                let _ = host.update(cx, |host, cx| host.keep_focus_in_trap(window, cx));
            });
        }
        cx.notify();
    }

    fn effective_modality(&self) -> Modality {
        if self
            .drawer
            .as_ref()
            .is_some_and(|drawer| drawer.modal_above.is_some_and(|max| drawer.index <= max))
        {
            Modality::NonModal
        } else {
            self.modality
        }
    }

    fn is_inside(&self, position: Point<Pixels>) -> bool {
        self.mounted
            .as_ref()
            .and_then(|mounted| mounted.bounds.get())
            .is_some_and(|bounds| bounds.contains(&position))
            || matches!(self.presentation, Presentation::Anchored(placement) if placement.anchor.contains(&position))
            || self.contains.as_ref().is_some_and(|test| test(position))
    }

    fn shield(&self) -> bool {
        matches!(
            self.presentation,
            Presentation::Center | Presentation::Drawer(_)
        )
    }

    fn outside_enabled(&self) -> bool {
        self.outside
            .unwrap_or_else(|| !self.shield() || self.effective_modality() != Modality::NonModal)
    }
}

/// An edge-aligned modal drawer configuration.
#[derive(Debug)]
pub struct Drawer;

impl Drawer {
    /// Builds a drawer with a single default snap point.
    pub fn build(
        title: impl Into<SharedString>,
        side: Side,
        content: impl Fn(&mut Window, &mut Context<Popup>) -> AnyElement + 'static,
    ) -> Popup {
        let mut popup = Popup::surface(title, Presentation::Drawer(side), content);
        popup.modality = Modality::Modal;
        popup.outside_release = true;
        popup.drawer = Some(DrawerState {
            points: vec![px(320.)],
            default_point: px(320.),
            index: 0,
            modal_above: None,
            gesture_start: None,
            travel: px(0.),
            touch: None,
        });
        popup
    }
}

impl Popup {
    /// Sets drawer snap extents in ascending order, an initial index, and the largest
    /// index at which the drawer leaves the page interactive.
    #[must_use]
    pub fn snap_points(
        mut self,
        points: impl IntoIterator<Item = Pixels>,
        initial: usize,
        modal_above: Option<usize>,
    ) -> Self {
        let points: Vec<_> = points.into_iter().collect();
        if let Some(drawer) = &mut self.drawer
            && Self::valid_snap_points(&points)
        {
            drawer.index = initial.min(points.len() - 1);
            drawer.default_point = points[drawer.index];
            drawer.modal_above = modal_above;
            drawer.points = points;
        }
        self
    }

    /// Configures the preferred extent, which can become available in a later update.
    #[must_use]
    pub fn default_snap_point(mut self, extent: Pixels) -> Self {
        if let Some(drawer) = &mut self.drawer {
            drawer.default_point = extent;
            if let Some(index) = drawer.points.iter().position(|point| *point == extent) {
                drawer.index = index;
            }
        }
        self
    }

    fn valid_snap_points(points: &[Pixels]) -> bool {
        !points.is_empty()
            && points.iter().all(|point| *point > px(0.))
            && points.windows(2).all(|pair| pair[0] < pair[1])
    }
}

/// An anchored non-modal overlay that closes when focus leaves.
#[derive(Debug)]
pub struct Popover;

impl Popover {
    /// Builds a popover surface ready for the overlay host.
    pub fn build(
        title: impl Into<SharedString>,
        placement: Placement,
        content: impl Fn(&mut Window, &mut Context<Popup>) -> AnyElement + 'static,
    ) -> Popup {
        Popup::new(title, placement, content).close_on_focus_out(true)
    }

    /// Binds a focused native trigger to a preview. Keep the returned subscriptions
    /// for as long as the trigger is available.
    ///
    /// # Panics
    ///
    /// The focus listener panics only on a broken internal invariant: a layer it
    /// just opened or reused is mounted.
    pub fn focus_trigger(
        trigger: &FocusHandle,
        id: impl Into<ElementId>,
        host: &Entity<OverlayHost>,
        window: &mut Window,
        cx: &mut App,
        popup: impl Fn(&App) -> Option<Popup> + 'static,
    ) -> [Subscription; 2] {
        let focus = trigger.clone();
        let id = id.into();
        let weak = host.downgrade();
        let enter = window.on_focus_in(trigger, cx, move |window, cx| {
            if !is_focus_from_keyboard(window) {
                return;
            }
            if weak
                .update(cx, |host, _| {
                    host.restoring_trigger.take().as_ref() == Some(&focus)
                })
                .unwrap_or(true)
            {
                return;
            }
            let Some(mut popup) = popup(cx) else { return };
            popup.preserve_opening_focus = true;
            popup.open_reason = OpenReason::TriggerFocus;
            popup.trigger_modality = Some(TriggerModality::Keyboard);
            popup.active_trigger = Some(id.clone());
            let focus = focus.clone();
            let _ = weak.update(cx, |host, cx| {
                let id = if let Some(id) = host.shared_layer(&popup, cx).or_else(|| {
                    host.entries.iter().rev().find_map(|entry| {
                        (entry.popup.read(cx).active_trigger == popup.active_trigger
                            && entry.focus_trigger.is_some())
                        .then_some(entry.id)
                    })
                }) {
                    host.take_over(id, popup, cx);
                    id
                } else if let Some((id, _)) = host.request_open(popup, window, cx) {
                    id
                } else {
                    return;
                };
                let entry = host
                    .entries
                    .iter_mut()
                    .find(|entry| entry.id == id)
                    .unwrap();
                entry.focus_trigger = Some(focus);
                entry.hover = None;
                entry.press_trigger = None;
            });
        });
        let focus = trigger.clone();
        let weak = host.downgrade();
        let leave = window.on_focus_out(trigger, cx, move |_, window, cx| {
            let focus = focus.clone();
            let _ = weak.update(cx, |_, cx| {
                cx.defer_in(window, move |host, window, cx| {
                    if let Some(id) = host.entries.iter().rev().find_map(|entry| {
                        (entry.focus_trigger.as_ref() == Some(&focus)).then_some(entry.id)
                    }) {
                        host.focus_left(id, window, cx);
                    }
                });
            });
        });
        [enter, leave]
    }

    /// Adds delayed hover activation to a native trigger with a stable ID.
    /// The factory supplies an anchored non-modal popup, or returns `None` for a disabled trigger.
    /// Hover opening preserves focus and hover closure reports a programmatic dismissal.
    pub fn hover_trigger<T: StatefulInteractiveElement>(
        trigger: T,
        id: impl Into<ElementId>,
        host: &Entity<OverlayHost>,
        open_delay: Duration,
        close_delay: Duration,
        popup: impl Fn() -> Option<Popup> + 'static,
    ) -> T {
        let id = id.into();
        let host = host.downgrade();
        trigger.on_hover(move |hovered, window, cx| {
            let _ = host.update(cx, |host, cx| {
                if *hovered {
                    host.schedule_hover(id.clone(), open_delay, close_delay, popup(), window, cx);
                } else if host
                    .pending_hover
                    .as_ref()
                    .is_some_and(|(key, _)| *key == id)
                {
                    host.pending_hover = None;
                }
            });
        })
    }
}

// A custom stack layer whose content positions itself inside a deferred,
// window-sized container.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "overlays")))]
fn custom_layer(
    label: impl Into<SharedString>,
    content: impl Fn(&mut Window, &mut Context<Popup>) -> AnyElement + 'static,
) -> Popup {
    let mut popup = Popup::surface(label, Presentation::Custom(None), content);
    popup.role = Role::Group;
    popup.auto_focus = false;
    popup
}

impl Focusable for Popup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.mounted
            .as_ref()
            .expect("overlay is mounted by its host")
            .focus
            .clone()
    }
}

// GPUI lays out children in order. Controls in the scrolling body enqueue
// anchored panels for its last sibling. This keeps the panels under the
// dialog in the accessibility tree but outside the body's content mask.
// Only that sibling owns the queue, so the host cannot retain frame elements.
pub(crate) struct DialogPanels {
    pub(crate) owner: LayerId,
    panels: RefCell<Vec<AnyElement>>,
}

impl DialogPanels {
    pub(crate) fn scoped() -> Rc<Self> {
        Rc::new(Self {
            owner: LayerId(0),
            panels: RefCell::default(),
        })
    }

    pub(crate) fn layer(self: &Rc<Self>) -> impl IntoElement {
        PanelLayer(self.clone())
    }

    pub(crate) fn current(window: &Window, cx: &App) -> Option<Rc<Self>> {
        if let Some(panels) = crate::kernel::Scope::current().find::<Self>() {
            return Some(panels);
        }
        let host = window.root::<OverlayHost>().flatten()?;
        host.read(cx).dialog_panels.borrow().upgrade()
    }

    /// Moves focus on from a trigger whose panel is closing, inside a dialog
    /// or on a plain page.
    pub(crate) fn tab_from_trigger(
        panel: &FocusHandle,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let host = window.root::<OverlayHost>().flatten();
        // The closing panel still occupies the rendered frame, so walk over its
        // controls.
        let mut first_skipped = None;
        loop {
            if let Some(host) = &host {
                host.update(cx, |host, cx| host.tab(event, window, cx));
            }
            if !window.default_prevented() {
                if event.keystroke.modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            }
            if !panel.contains_focused(window, cx) {
                break;
            }
            let focused = window.focused(cx);
            if focused == first_skipped {
                break;
            }
            first_skipped = first_skipped.or(focused);
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(crate) fn push(&self, panel: impl IntoElement) {
        self.panels.borrow_mut().push(panel.into_any_element());
    }
}

#[derive(IntoElement)]
struct PanelLayer(Rc<DialogPanels>);

impl RenderOnce for PanelLayer {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().absolute().inset_0().children(self.0.panels.take())
    }
}

impl Render for Popup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let mounted = self
            .mounted
            .as_ref()
            .expect("overlay is mounted by its host");
        let bounds = mounted.bounds.clone();
        let focus = mounted.focus.clone();
        let opacity = mounted
            .presence
            .as_ref()
            .map_or(1., |presence| presence.read(cx).progress(cx));
        let modality = self.effective_modality();
        let start = mounted
            .start
            .clone()
            .tab_index(isize::MIN)
            .tab_stop(modality.traps());
        let end = mounted
            .end
            .clone()
            .tab_index(isize::MAX)
            .tab_stop(modality.traps());
        let viewport = window.viewport_size();
        let content = (self.content.clone())(self.payload.as_ref(), window, cx);
        let panels = mounted
            .host
            .upgrade()
            .filter(|_| matches!(self.role, Role::Dialog | Role::AlertDialog))
            .map(|host| {
                let panels = Rc::new(DialogPanels {
                    owner: mounted.id,
                    panels: RefCell::default(),
                });
                host.read(cx).dialog_panels.replace(Rc::downgrade(&panels));
                PanelLayer(panels)
            });
        let panel = div()
            .id("popup-surface")
            .track_focus(&focus)
            // Equal GPUI group indices interleave the boundaries of nested traps.
            .when(modality.traps(), |panel| {
                panel.tab_index(mounted.id.0 as isize)
            })
            .tab_group()
            .tab_stop(false)
            .occlude()
            .role(self.role)
            .aria_label(self.title.clone())
            .a11y_synthetic_children({
                let busy = self.action_pending();
                move |tree| {
                    if modality == Modality::Modal {
                        tree.parent_node().set_modal();
                    }
                    if busy {
                        tree.parent_node().set_busy();
                    }
                }
            })
            .when_some(self.description.clone(), |panel, description| {
                panel.aria_description(description)
            })
            .relative()
            .max_w((viewport.width - px(16.)).max(px(0.)))
            .max_h((viewport.height - px(16.)).max(px(0.)))
            .flex()
            .flex_col()
            .when(
                matches!(
                    self.presentation,
                    Presentation::Anchored(_) | Presentation::Drawer(_)
                ),
                |panel| {
                    panel
                        .bg(rgb(palette.surface))
                        .text_color(rgb(palette.text))
                        .shadow_lg()
                },
            )
            .when(
                matches!(self.presentation, Presentation::Anchored(_)),
                |panel| panel.rounded_lg().p_4(),
            )
            .child(
                canvas(move |area, _, _| bounds.set(Some(area)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .track_focus(&start)
                    .tab_index(isize::MIN)
                    .tab_stop(modality.traps())
                    .size_0(),
            )
            .when(self.drawer.is_some(), |panel| {
                panel.child(
                    div()
                        .id("drawer-grip")
                        .relative()
                        .h(px(18.))
                        .w_full()
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(
                            div()
                                .w(px(32.))
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgb(palette.muted)),
                        )
                        .child(Self::drawer_touch_grip(cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, _| {
                                if let Some(drawer) = &mut this.drawer {
                                    drawer.touch = None;
                                    drawer.gesture_start = Some(event.position);
                                    window.prevent_default();
                                }
                            }),
                        ),
                )
            })
            .child(
                div()
                    .id("popup-content")
                    .tab_group()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(content),
            )
            .children(panels)
            .child(
                div()
                    .track_focus(&end)
                    .tab_index(isize::MAX)
                    .tab_stop(modality.traps())
                    .size_0(),
            );
        let surface = match self.presentation {
            Presentation::Anchored(placement) => {
                anchored_popup(placement, panel).into_any_element()
            }
            Presentation::Center => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(panel)
                .into_any_element(),
            Presentation::Drawer(side) => {
                let drawer = self
                    .drawer
                    .as_mut()
                    .expect("drawer state accompanies drawer presentation");
                let extent = drawer.extent(window, cx).max(px(16.));
                let panel = match side {
                    Side::Top | Side::Bottom => panel
                        .w_full()
                        .max_w(viewport.width)
                        .h(extent)
                        .max_h(viewport.height),
                    Side::Left | Side::Right => panel
                        .h_full()
                        .max_h(viewport.height)
                        .w(extent)
                        .max_w(viewport.width),
                };
                div()
                    .size_full()
                    .flex()
                    .when(side == Side::Left, |view| view.justify_start())
                    .when(side == Side::Right, |view| view.justify_end())
                    .when(side == Side::Top, |view| view.flex_col().justify_start())
                    .when(side == Side::Bottom, |view| view.flex_col().justify_end())
                    .child(panel)
                    .into_any_element()
            }
            Presentation::Custom(Some(origin)) => anchored()
                .position(origin)
                .snap_to_window()
                .child(panel)
                .into_any_element(),
            Presentation::Custom(None) => {
                div().flex().items_start().child(panel).into_any_element()
            }
        };
        div()
            .absolute()
            .inset_0()
            .opacity(opacity)
            .when(modality == Modality::Modal, |root| {
                root.child(
                    div()
                        .absolute()
                        .inset_0()
                        .when(!matches!(self.presentation, Presentation::Center), |el| {
                            el.bg(rgba(crate::theme::SCRIM))
                        })
                        .occlude(),
                )
            })
            .child(surface)
    }
}

#[derive(Debug)]
struct Entry {
    layer: crate::platform::NativeLayer,
    id: LayerId,
    popup: Entity<Popup>,
    parent: Option<LayerId>,
    restore: Option<FocusHandle>,
    _focus_out: Subscription,
    hover: Option<HoverLayer>,
    press_trigger: Option<ElementId>,
    focus_trigger: Option<FocusHandle>,
    pending_close: Option<(ChangeReason, Option<SharedString>)>,
    result: Option<oneshot::Sender<OverlayResult>>,
    _abort: Option<Task<()>>,
    _agent_mount: Option<agent::PopupRegistration>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        if let Some(result) = self.result.take() {
            let _ = result.send(OverlayResult {
                reason: ChangeReason::Unmount,
                value: None,
            });
        }
    }
}

#[derive(Debug)]
struct HoverLayer {
    trigger: ElementId,
    close_delay: Duration,
    close: Option<Task<()>>,
}

struct ExitLayer {
    id: LayerId,
    presence: Entity<Presence>,
    backdrop: bool,
    surface: Option<(Bounds<Pixels>, ExitPaint)>,
}

impl std::fmt::Debug for ExitLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExitLayer")
            .field("id", &self.id)
            .field("presence", &self.presence)
            .field("backdrop", &self.backdrop)
            .finish_non_exhaustive()
    }
}

struct AccessibleRegion {
    id: ElementId,
    hidden: bool,
    child: AnyElement,
}

impl Element for AccessibleRegion {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::GenericContainer)
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        if self.hidden {
            node.set_hidden();
        }
    }
}

// The convex hull of two rectangles is the set of rectangles interpolated between them.
fn hover_bridge(anchor: Bounds<Pixels>, panel: Bounds<Pixels>, pointer: Point<Pixels>) -> bool {
    let padding = px(4.);
    let mut first: f32 = 0.;
    let mut last: f32 = 1.;
    for (start, end, limit) in [
        (anchor.left(), panel.left(), pointer.x + padding),
        (-anchor.right(), -panel.right(), -pointer.x + padding),
        (anchor.top(), panel.top(), pointer.y + padding),
        (-anchor.bottom(), -panel.bottom(), -pointer.y + padding),
    ] {
        if end > start {
            last = last.min((limit - start) / (end - start));
        } else if end < start {
            first = first.max((limit - start) / (end - start));
        } else if start > limit {
            return false;
        }
    }
    first <= last
}

#[derive(Debug)]
struct Press {
    layers: Vec<LayerId>,
    sequence: u64,
}

/// A window root that renders page content and owns its overlay stack.
pub struct OverlayHost {
    page: Option<EntityPage>,
    entries: Vec<Entry>,
    descendants: Vec<Descendant>,
    dialog_panels: RefCell<Weak<DialogPanels>>,
    exiting: Vec<ExitLayer>,
    pending_hover: Option<(ElementId, Task<()>)>,
    restoring_trigger: Option<FocusHandle>,
    previous_payloads: HashMap<ElementId, SharedString>,
    sequence: u64,
    press: Option<Press>,
    consume_release: bool,
    _activation: Subscription,
}

impl std::fmt::Debug for OverlayHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverlayHost")
            .field("entries", &self.entries)
            .field("descendants", &self.descendants)
            .field("dialog_panels", &self.dialog_panels)
            .field("exiting", &self.exiting)
            .field("pending_hover", &self.pending_hover)
            .field("restoring_trigger", &self.restoring_trigger)
            .field("previous_payloads", &self.previous_payloads)
            .field("sequence", &self.sequence)
            .field("press", &self.press)
            .field("consume_release", &self.consume_release)
            .field("_activation", &self._activation)
            .finish_non_exhaustive()
    }
}

type EntityPage = Box<dyn Fn() -> AnyElement>;
type Escape = Box<dyn Fn(&mut Window, &mut App) -> bool>;
struct Descendant {
    owner: LayerId,
    bounds: Bounds<Pixels>,
    escape: Option<Escape>,
}

impl std::fmt::Debug for Descendant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Descendant")
            .field("owner", &self.owner)
            .field("bounds", &self.bounds)
            .finish_non_exhaustive()
    }
}

// A panel in the dialog layer knows its owner even when scrolling has
// moved its trigger outside the surface. Deferred panels only have an anchor.
#[derive(Clone, Copy)]
pub(crate) enum PanelOwner {
    Layer(LayerId),
    Anchor(Bounds<Pixels>),
}

impl From<Bounds<Pixels>> for PanelOwner {
    fn from(anchor: Bounds<Pixels>) -> Self {
        Self::Anchor(anchor)
    }
}

pub(crate) fn register_panel(
    owner: impl Into<PanelOwner>,
    bounds: Bounds<Pixels>,
    escape: Option<Escape>,
    window: &Window,
    cx: &mut App,
) {
    if let Some(host) = window.root::<OverlayHost>().flatten() {
        host.update(cx, |host, cx| {
            let owner =
                match owner.into() {
                    PanelOwner::Layer(id) => id,
                    PanelOwner::Anchor(anchor) => {
                        let point = anchor.center();
                        let Some(entry) = host.entries.iter().rev().find(|e| {
                            e.popup.read(cx).is_inside(point) || host.in_panel(e.id, point)
                        }) else {
                            return;
                        };
                        entry.id
                    }
                };
            host.descendants.push(Descendant {
                owner,
                bounds,
                escape,
            });
        });
    }
}

impl OverlayHost {
    /// Creates a host for any GPUI page view.
    pub fn new<R: Render>(page: Entity<R>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut host = Self::empty(window, cx);
        host.page = Some(Box::new(move || page.clone().into_any_element()));
        host
    }

    /// Creates a host without a background page.
    pub fn empty(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.pending_hover = None;
                let layers: Vec<_> = this
                    .entries
                    .iter()
                    .rev()
                    .filter(|entry| entry.popup.read(cx).blur)
                    .map(|entry| entry.id)
                    .collect();
                for id in layers {
                    this.request_close(id, ChangeReason::WindowBlur, None, window, cx);
                }
            }
        });
        Self {
            page: None,
            entries: Vec::new(),
            descendants: Vec::new(),
            dialog_panels: RefCell::default(),
            exiting: Vec::new(),
            pending_hover: None,
            restoring_trigger: None,
            previous_payloads: HashMap::new(),
            sequence: 0,
            press: None,
            consume_release: false,
            _activation: activation,
        }
    }

    /// Opens a surface, deriving nesting from the currently focused overlay.
    /// Returns its identifier and view for programmatic updates.
    pub fn open(
        &mut self,
        popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (LayerId, Entity<Popup>) {
        let parent = self
            .entries
            .iter()
            .rev()
            .find(|entry| {
                entry
                    .popup
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            })
            .map(|entry| entry.id);
        self.mount(parent, popup, window, cx)
    }

    /// Requests an opening. A refusal leaves the host and its focus unchanged.
    pub fn request_open(
        &mut self,
        mut popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(LayerId, Entity<Popup>)> {
        let previous = self.previous_payload(&popup);
        popup
            .accepts_open(previous)
            .then(|| self.open(popup, window, cx))
    }

    /// Mounts a surface that starts open, preserving the window's current focus.
    pub fn open_initial(
        &mut self,
        mut popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (LayerId, Entity<Popup>) {
        popup.preserve_opening_focus = true;
        popup.open_reason = OpenReason::Initial;
        self.open(popup, window, cx)
    }

    /// Opens a surface and supplies a future for its eventual close reason and value.
    /// Dropping the receiver leaves the popup open.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: opening always mounts a layer.
    pub fn open_with_result(
        &mut self,
        popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (LayerId, Entity<Popup>, oneshot::Receiver<OverlayResult>) {
        let (id, popup) = self.open(popup, window, cx);
        let (send, receive) = oneshot::channel();
        self.entries.last_mut().unwrap().result = Some(send);
        (id, popup, receive)
    }

    /// Opens a surface that requests programmatic closure when the caller sends an abort signal.
    /// An abort already sent returns its close outcome without opening the popup.
    ///
    /// # Errors
    ///
    /// Returns the programmatic close outcome, without opening, when `abort`
    /// already fired.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: opening always mounts a layer.
    pub fn open_with_abort(
        &mut self,
        popup: Popup,
        mut abort: oneshot::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(LayerId, Entity<Popup>, oneshot::Receiver<OverlayResult>), OverlayResult> {
        if matches!(abort.try_recv(), Ok(Some(()))) {
            return Err(OverlayResult {
                reason: ChangeReason::Imperative,
                value: None,
            });
        }
        let (id, popup, outcome) = self.open_with_result(popup, window, cx);
        self.entries.last_mut().unwrap()._abort =
            Some(cx.spawn_in(window, async move |host, cx| {
                if abort.await.is_ok() {
                    let _ = host.update_in(cx, |host, window, cx| {
                        host.close(id, None, window, cx);
                    });
                }
            }));
        Ok((id, popup, outcome))
    }

    /// Opens a surface belonging to a specific existing parent.
    pub fn open_child(
        &mut self,
        parent: LayerId,
        popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(LayerId, Entity<Popup>)> {
        self.entries
            .iter()
            .any(|entry| entry.id == parent)
            .then(|| self.mount(Some(parent), popup, window, cx))
    }

    fn mount(
        &mut self,
        parent: Option<LayerId>,
        mut popup: Popup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (LayerId, Entity<Popup>) {
        self.pending_hover = None;
        self.sequence += 1;
        let id = LayerId(self.sequence);
        let focus = cx.focus_handle().tab_stop(false);
        let start = cx.focus_handle();
        let end = cx.focus_handle();
        let restore = window.focused(cx);
        let touch = popup.trigger_modality == Some(TriggerModality::Touch);
        let initial = if touch {
            None
        } else {
            popup.initial_focus.clone()
        };
        let auto_focus = !popup.preserve_opening_focus
            && (popup.auto_focus || popup.effective_modality().traps());
        let presence = popup.motion.map(|motion| {
            let presence = cx.new(|_| Presence::new(false));
            animate_in(&presence, motion, None, window, cx);
            presence
        });
        popup.mounted = Some(Mounted {
            host: cx.weak_entity(),
            active: true,
            id,
            focus: focus.clone(),
            start,
            end,
            bounds: Rc::new(Cell::new(None)),
            presence,
        });
        let agent_mount = popup.register_agent_mount(id, cx);
        let popup = cx.new(|_| popup);
        let on_focus_out = cx.on_focus_out(&focus, window, move |_, _, window, cx| {
            // Focus changes from opening a sibling or child are checked after the frame.
            cx.defer_in(window, move |host, window, cx| {
                host.focus_left(id, window, cx)
            });
        });
        let surface = popup.downgrade();
        let layer = crate::platform::NativeLayer::push(window, cx, move |at, cx| {
            surface.upgrade().is_some_and(|popup| {
                let popup = popup.read(cx);
                popup.shield()
                    || popup.is_inside(at)
                    || popup
                        .shared_trigger_bounds
                        .iter()
                        .any(|bounds| bounds.contains(&at))
            })
        });
        self.entries.push(Entry {
            layer,
            id,
            popup: popup.clone(),
            parent,
            restore,
            _focus_out: on_focus_out,
            hover: None,
            press_trigger: None,
            focus_trigger: None,
            pending_close: None,
            result: None,
            _abort: None,
            _agent_mount: agent_mount,
        });
        if auto_focus {
            let target = initial.unwrap_or_else(|| focus.clone());
            target.focus(window, cx);
            let host = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = host.update(cx, |host, cx| {
                    if !touch
                        && host.top() == Some(id)
                        && (focus.is_focused(window)
                            || target.is_focused(window) && !target.is_rendered(window))
                    {
                        host.focus_edge(id, false, window, cx);
                    }
                    host.keep_focus_in_trap(window, cx);
                });
            });
        }
        cx.emit(OverlayEvent::Opened(id));
        cx.notify();
        (id, popup)
    }

    /// Applies a new payload to an open popup, optionally moving its anchor in the same update.
    /// A repeated, absent or refused payload leaves both the content and anchor intact.
    pub fn update_open_payload(
        &mut self,
        id: LayerId,
        payload: Option<SharedString>,
        anchor: Option<Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Some(entry), Some(payload)) = (self.entry(id), payload) else {
            return false;
        };
        entry.popup.update(cx, |popup, cx| {
            if popup.payload.as_ref() == Some(&payload)
                || popup
                    .allow_payload
                    .as_ref()
                    .is_some_and(|allow| !allow(&payload))
            {
                return false;
            }
            if let Some(anchor) = anchor {
                popup.set_anchor(anchor, cx);
            }
            popup.set_payload(Some(payload), cx);
            popup.notify_payload(OpenReason::Programmatic);
            true
        })
    }

    /// Replaces the background page while keeping the window's open overlays.
    pub fn set_page<R: Render>(&mut self, page: Entity<R>, cx: &mut Context<Self>) {
        self.page = Some(Box::new(move || page.clone().into_any_element()));
        cx.notify();
    }

    /// The topmost open layer, if any.
    pub fn top(&self) -> Option<LayerId> {
        self.entries.last().map(|entry| entry.id)
    }

    pub(crate) fn modal_layer(&self, cx: &App) -> Option<LayerId> {
        self.entries.iter().rev().find_map(|entry| {
            (entry.popup.read(cx).effective_modality() == Modality::Modal).then_some(entry.id)
        })
    }

    pub(crate) fn permits_interaction(&self, layer: Option<LayerId>, cx: &App) -> bool {
        for entry in self.entries.iter().rev() {
            if Some(entry.id) == layer {
                return true;
            }
            if entry.popup.read(cx).effective_modality() == Modality::Modal {
                return false;
            }
        }
        layer.is_none()
    }

    /// IDs of open layers in paint order.
    pub fn entries(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.entries.iter().map(|entry| entry.id)
    }

    /// Requests programmatic closure, including any descendants of this layer.
    pub fn close(
        &mut self,
        id: LayerId,
        value: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_close(id, ChangeReason::Imperative, value, window, cx)
    }

    /// Applies the owner's closed state without issuing another close request.
    /// Reports the latest accepted request, or a programmatic close if there was none.
    pub fn apply_controlled_close(
        &mut self,
        id: LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        if !entry.popup.read(cx).controlled {
            return false;
        }
        let (reason, value) = entry
            .pending_close
            .take()
            .unwrap_or((ChangeReason::Imperative, None));
        self.finish_close(id, reason, value, window, cx)
    }

    fn entry(&self, id: LayerId) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn request_close(
        &mut self,
        id: LayerId,
        reason: ChangeReason,
        value: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_close_from(id, reason, value, None, window, cx)
    }

    fn request_close_from(
        &mut self,
        id: LayerId,
        reason: ChangeReason,
        value: Option<SharedString>,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return false;
        };
        let popup = entry.popup.read(cx);
        let page_press = reason == ChangeReason::OutsidePress
            && matches!(popup.presentation, Presentation::Center)
            && popup.effective_modality() == Modality::NonModal;
        let refused = |popup: &Popup| {
            if !page_press
                && let Ok(reason) = DismissAttemptReason::try_from(reason)
                && let Some(callback) = &popup.on_refused
            {
                callback(DismissAttemptDetails { reason, event });
            }
        };
        if popup.action_pending() && reason != ChangeReason::Imperative {
            refused(popup);
            return false;
        }
        if reason == ChangeReason::ClosePress && popup.action_error.is_some() {
            entry.popup.update(cx, |popup, cx| {
                popup.action_error = None;
                cx.notify();
            });
        }
        let popup = entry.popup.read(cx);
        let gesture = is_dismissal(reason);
        let enabled = match reason {
            ChangeReason::EscapeKey => popup.escape,
            ChangeReason::OutsidePress => popup.outside_enabled(),
            _ => true,
        };
        let disabled = gesture && (!popup.dismissible || !enabled);
        let vetoed = !disabled
            && popup
                .allow_close
                .as_ref()
                .is_some_and(|allow| !allow(reason, value.as_deref()));
        if vetoed {
            entry.pending_close = None;
        }
        if disabled || vetoed {
            refused(popup);
            return false;
        }

        if popup.controlled {
            entry.pending_close = Some((reason, value));
            return true;
        }
        self.finish_close(id, reason, value, window, cx)
    }

    fn finish_close(
        &mut self,
        id: LayerId,
        reason: ChangeReason,
        value: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(entry) = self.entry(id) else {
            return false;
        };
        let popup = entry.popup.read(cx);
        let mut removed = vec![id];
        for entry in &self.entries {
            if entry.parent.is_some_and(|parent| removed.contains(&parent)) {
                removed.push(entry.id);
            }
        }
        let focus_in_removed = self.entries.iter().any(|entry| {
            removed.contains(&entry.id)
                && entry
                    .popup
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
        });
        let restore = popup
            .final_focus
            .as_ref()
            .filter(|handle| handle.is_rendered(window))
            .or(entry.restore.as_ref())
            .cloned();
        let exits: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| removed.contains(&entry.id))
            .filter_map(|entry| {
                let popup = entry.popup.read(cx);
                let mounted = popup.mounted.as_ref()?;
                let motion = popup.motion?;
                let backdrop = popup.effective_modality() == Modality::Modal;
                let surface = mounted.bounds.get().zip(popup.exit_paint.clone());
                if !backdrop && surface.is_none() {
                    return None;
                }
                Some((
                    ExitLayer {
                        id: entry.id,
                        presence: mounted.presence.clone()?,
                        backdrop: backdrop && !matches!(popup.presentation, Presentation::Center),
                        surface,
                    },
                    motion,
                ))
            })
            .collect();
        for (exit, motion) in exits {
            self.start_exit(exit, motion, window, cx);
        }
        let mut closed = Vec::new();
        self.entries.retain_mut(|entry| {
            if removed.contains(&entry.id) {
                let result = if entry.id == id {
                    OverlayResult {
                        reason,
                        value: value.clone(),
                    }
                } else {
                    OverlayResult {
                        reason: ChangeReason::Imperative,
                        value: None,
                    }
                };
                let popup = entry.popup.read(cx);
                if let Some(group) = &popup.shared_trigger_group {
                    if let Some(payload) = &popup.payload {
                        self.previous_payloads
                            .insert(group.clone(), payload.clone());
                    } else {
                        self.previous_payloads.remove(group);
                    }
                }
                closed.push((entry.id, entry.result.take(), result));
                entry.popup.update(cx, |popup, cx| {
                    if let Some(mounted) = &mut popup.mounted {
                        mounted.active = false;
                    }
                    popup.action = None;
                    popup.action_error = None;
                    cx.notify();
                });
                false
            } else {
                true
            }
        });
        if reason != ChangeReason::WindowBlur
            && reason != ChangeReason::FocusOut
            && (focus_in_removed || self.top().is_none() && window.focused(cx).is_none())
        {
            if let Some(handle) = restore {
                if !handle.is_focused(window) {
                    self.restoring_trigger = Some(handle.clone());
                    let host = cx.weak_entity();
                    window.on_next_frame(move |_, cx| {
                        let _ = host.update(cx, |host, _| host.restoring_trigger = None);
                    });
                }
                handle.focus(window, cx);
            } else {
                window.blur(cx);
            }
        }
        if reason != ChangeReason::WindowBlur {
            self.keep_focus_in_trap(window, cx);
        }

        for (id, send, result) in closed.into_iter().rev() {
            cx.emit(OverlayEvent::Closed {
                id,
                reason: result.reason,
                value: result.value.clone(),
            });
            if let Some(send) = send {
                let _ = send.send(result);
            }
        }
        cx.notify();
        true
    }

    fn start_exit(
        &mut self,
        exit: ExitLayer,
        motion: PresenceMotion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let progress = exit.presence.read(cx).progress(cx);
        if cx.reduce_motion() || motion.duration.mul_f32(progress).is_zero() {
            return;
        }
        let id = exit.id;
        let presence = exit.presence.clone();
        let host = cx.weak_entity();
        self.exiting.push(exit);
        animate_out(
            &presence,
            motion,
            Some(Box::new(move |_, cx| {
                let _ = host.update(cx, |host, cx| {
                    host.exiting.retain(|exit| exit.id != id);
                    cx.notify();
                });
            })),
            window,
            cx,
        );
    }

    fn previous_payload(&self, popup: &Popup) -> Option<SharedString> {
        popup
            .shared_trigger_group
            .as_ref()
            .and_then(|group| self.previous_payloads.get(group))
            .cloned()
    }

    fn shared_layer(&self, popup: &Popup, cx: &App) -> Option<LayerId> {
        let group = popup.shared_trigger_group.as_ref()?;
        self.entries.iter().rev().find_map(|entry| {
            (entry.popup.read(cx).shared_trigger_group.as_ref() == Some(group)).then_some(entry.id)
        })
    }

    fn take_over(&mut self, id: LayerId, candidate: Popup, cx: &mut Context<Self>) {
        let entity = self.entry(id).unwrap().popup.clone();
        entity.update(cx, |popup, cx| {
            popup.active_trigger = candidate.active_trigger;
            popup.trigger_modality = candidate.trigger_modality;
            if !candidate.shared_trigger_bounds.is_empty() {
                popup.shared_trigger_bounds = candidate.shared_trigger_bounds;
            }
            // Trigger identity and placement follow the new trigger even when it supplies no payload.
            if let Presentation::Anchored(placement) = candidate.presentation {
                popup.presentation = Presentation::Anchored(placement);
            }
            if let Some(payload) = candidate.payload
                && popup.payload.as_ref() != Some(&payload)
                && popup
                    .allow_payload
                    .as_ref()
                    .is_none_or(|allow| allow(&payload))
            {
                popup.set_payload(Some(payload), cx);
                popup.notify_payload(candidate.open_reason);
            }
            cx.notify();
        });
    }

    fn schedule_hover(
        &mut self,
        trigger: ElementId,
        open_delay: Duration,
        close_delay: Duration,
        popup: Option<Popup>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending_hover = None;
        let Some(mut popup) = popup else { return };
        let Presentation::Anchored(placement) = popup.presentation else {
            return;
        };
        if popup.effective_modality() != Modality::NonModal
            || self.entries.iter().any(|entry| {
                entry
                    .hover
                    .as_ref()
                    .is_some_and(|hover| hover.trigger == trigger)
            })
        {
            return;
        }
        popup.open_reason = OpenReason::TriggerHover;
        popup.trigger_modality = Some(TriggerModality::Pointer);
        popup.active_trigger = Some(trigger.clone());
        if let Some(id) = self.shared_layer(&popup, cx) {
            self.take_over(id, popup, cx);
            let entry = self
                .entries
                .iter_mut()
                .find(|entry| entry.id == id)
                .unwrap();
            entry.hover = Some(HoverLayer {
                trigger,
                close_delay,
                close: None,
            });
            entry.focus_trigger = None;
            entry.press_trigger = None;
            return;
        }
        popup.auto_focus = false;
        let delay = if self.entries.iter().any(|entry| entry.hover.is_some()) {
            Duration::ZERO
        } else {
            open_delay
        };
        let key = trigger.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn_in(window, async move |host, async_cx| {
            if !delay.is_zero() {
                executor.timer(delay).await;
            }
            let _ = async_cx.update(|window, cx| {
                let _ = host.update(cx, |host, cx| {
                    host.pending_hover = None;
                    if !placement.anchor.contains(&window.mouse_position())
                        || !popup.accepts_open(host.previous_payload(&popup))
                    {
                        return;
                    }
                    let previous: Vec<_> = host
                        .entries
                        .iter()
                        .rev()
                        .filter(|entry| {
                            entry.hover.is_some()
                                && !entry
                                    .popup
                                    .read(cx)
                                    .focus_handle(cx)
                                    .contains_focused(window, cx)
                        })
                        .filter(|entry| !entry.popup.read(cx).is_inside(window.mouse_position()))
                        .map(|entry| entry.id)
                        .collect();
                    for id in previous {
                        host.close_from_hover(id, window, cx);
                    }
                    host.open(popup, window, cx);
                    host.entries.last_mut().unwrap().hover = Some(HoverLayer {
                        trigger,
                        close_delay,
                        close: None,
                    });
                });
            });
        });
        self.pending_hover = Some((key, task));
    }

    fn close_from_hover(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entry(id) else { return };
        let popup = entry.popup.read(cx);
        if popup.dismissible
            && !popup.focus_handle(cx).contains_focused(window, cx)
            && !self.focus_is_in_descendant(id, window, cx)
        {
            self.request_close(id, ChangeReason::Imperative, None, window, cx);
        }
    }

    fn update_hover(
        &mut self,
        position: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let executor = cx.background_executor().clone();
        for index in 0..self.entries.len() {
            let entry = &self.entries[index];
            if entry.hover.is_none() {
                continue;
            }
            let id = entry.id;
            let inside = position.is_some_and(|position| {
                let popup = entry.popup.read(cx);
                popup.is_inside(position)
                    || matches!(popup.presentation, Presentation::Anchored(placement)
                        if popup.mounted.as_ref().and_then(|mounted| mounted.bounds.get())
                            .is_some_and(|panel| hover_bridge(placement.anchor, panel, position)))
                    || self.entries[index + 1..].iter().any(|child| {
                        self.is_descendant(child, id) && child.popup.read(cx).is_inside(position)
                    })
            });
            let hover = self.entries[index].hover.as_mut().unwrap();
            if inside {
                hover.close = None;
            } else if hover.close.is_none() {
                let delay = hover.close_delay;
                let executor = executor.clone();
                hover.close = Some(cx.spawn_in(window, async move |host, async_cx| {
                    if !delay.is_zero() {
                        executor.timer(delay).await;
                    }
                    let _ = async_cx.update(|window, cx| {
                        let _ = host.update(cx, |host, cx| host.close_from_hover(id, window, cx));
                    });
                }));
            }
        }
    }

    fn focus_left(&mut self, id: LayerId, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(entry) = self.entry(id) else { return };
            next = entry.parent;
            let popup = entry.popup.read(cx);
            if popup.focus_handle(cx).contains_focused(window, cx)
                || entry
                    .focus_trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.is_focused(window))
                || self.focus_is_in_descendant(id, window, cx)
            {
                return;
            }
            if popup.effective_modality().traps() {
                if !self
                    .entries
                    .iter()
                    .rev()
                    .take_while(|entry| entry.id != id)
                    .any(|entry| entry.popup.read(cx).effective_modality().traps())
                {
                    self.focus_edge(id, false, window, cx);
                }
                return;
            }
            if popup.focus_out && !self.request_close(id, ChangeReason::FocusOut, None, window, cx)
            {
                return;
            }
        }
    }

    fn keep_focus_in_trap(&self, window: &mut Window, cx: &mut App) {
        if let Some(entry) = self
            .entries
            .iter()
            .rev()
            .find(|entry| entry.popup.read(cx).effective_modality().traps())
            && !entry
                .popup
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
            && !self.focus_is_in_descendant(entry.id, window, cx)
        {
            self.focus_edge(entry.id, false, window, cx);
        }
    }

    fn escape_target(&self, window: &Window, cx: &App) -> Option<LayerId> {
        self.entries.iter().rev().find_map(|entry| {
            let popup = entry.popup.read(cx);
            let needs_focus = matches!(popup.presentation, Presentation::Center)
                && popup.effective_modality() == Modality::NonModal;
            (!needs_focus
                || popup.focus_handle(cx).contains_focused(window, cx)
                || self.focus_is_in_descendant(entry.id, window, cx))
            .then_some(entry.id)
        })
    }

    fn is_descendant(&self, entry: &Entry, ancestor: LayerId) -> bool {
        let mut next = entry.parent;
        while let Some(parent) = next {
            if parent == ancestor {
                return true;
            }
            next = self.entry(parent).and_then(|entry| entry.parent);
        }
        false
    }

    fn focus_is_in_descendant(&self, id: LayerId, window: &Window, cx: &App) -> bool {
        self.entries
            .iter()
            .rev()
            .find(|entry| {
                entry
                    .popup
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            })
            .is_some_and(|entry| self.is_descendant(entry, id))
    }

    fn focus_edge(&self, id: LayerId, backward: bool, window: &mut Window, cx: &mut App) {
        let Some(entry) = self.entry(id) else { return };
        let mounted = entry.popup.read(cx).mounted.as_ref().unwrap();
        let (from, boundary) = if backward {
            (&mounted.end, &mounted.start)
        } else {
            (&mounted.start, &mounted.end)
        };
        let (from, boundary, focus) = (from.clone(), boundary.clone(), mounted.focus.clone());
        from.focus(window, cx);
        if backward {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
        if boundary.is_focused(window)
            || from.is_focused(window)
            || !focus.contains_focused(window, cx)
        {
            focus.focus(window, cx);
        }
    }

    fn is_tab(event: &KeyDownEvent) -> bool {
        event.keystroke.key == "tab"
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.platform
            && !event.keystroke.modifiers.alt
    }

    fn tab(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !Self::is_tab(event) {
            return;
        }
        if !event.keystroke.modifiers.shift
            && let Some(entry) = self.entries.iter().rev().find(|entry| {
                entry
                    .focus_trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.is_focused(window))
            })
        {
            self.focus_edge(entry.id, false, window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let Some(entry) = self
            .entries
            .iter()
            .rev()
            .find(|entry| entry.popup.read(cx).effective_modality().traps())
        else {
            return;
        };
        // A non-modal child above a trapped surface can still receive its own Tab navigation.
        let allowed = self
            .entries
            .iter()
            .rev()
            .take_while(|candidate| candidate.id != entry.id)
            .find(|candidate| {
                self.is_descendant(candidate, entry.id)
                    && candidate
                        .popup
                        .read(cx)
                        .focus_handle(cx)
                        .contains_focused(window, cx)
            });
        let entry = allowed.unwrap_or(entry);
        let id = entry.id;
        let mounted = entry.popup.read(cx).mounted.as_ref().unwrap();
        let (focus, start, end) = (
            mounted.focus.clone(),
            mounted.start.clone(),
            mounted.end.clone(),
        );
        let backward = event.keystroke.modifiers.shift;
        if focus.is_focused(window) || !focus.contains_focused(window, cx) {
            self.focus_edge(id, backward, window, cx);
        } else {
            if backward {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if start.is_focused(window)
                || end.is_focused(window)
                || !focus.contains_focused(window, cx)
            {
                self.focus_edge(id, backward, window, cx);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn in_panel(&self, id: LayerId, point: Point<Pixels>) -> bool {
        self.descendants
            .iter()
            .any(|panel| panel.owner == id && panel.bounds.contains(&point))
    }

    fn pointer_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending_hover = None;
        self.press = None;
        self.consume_release = false;
        let mut layers = Vec::new();
        let mut consume = false;
        for entry in self.entries.iter().rev() {
            if entry.layer.covered(event.position, cx) {
                break;
            }
            let popup = entry.popup.read(cx);
            if popup.is_inside(event.position)
                || popup
                    .shared_trigger_bounds
                    .iter()
                    .any(|bounds| bounds.contains(&event.position))
                || self.in_panel(entry.id, event.position)
                || popup.shield() && consume
            {
                break;
            }
            layers.push(entry.id);
            consume |= popup.effective_modality().blocks();
            if popup.shield() {
                break;
            }
        }
        let Some(&first) = layers.first() else { return };
        if consume {
            window.prevent_default();
            cx.stop_propagation();
            self.consume_release = true;
        }
        if self
            .entry(first)
            .is_some_and(|entry| entry.popup.read(cx).outside_release)
        {
            if event.button == MouseButton::Left {
                self.press = Some(Press {
                    layers,
                    sequence: self.sequence,
                });
            }
        } else if event.button == MouseButton::Left {
            for id in layers {
                self.request_close_from(
                    id,
                    ChangeReason::OutsidePress,
                    None,
                    Some(InputEvent::MouseDown(event.clone())),
                    window,
                    cx,
                );
            }
        }
    }

    fn pointer_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        if let Some(press) = self.press.take()
            && press.sequence == self.sequence
        {
            for id in press.layers {
                if self.entries.iter().any(|entry| {
                    (entry.id == id || self.is_descendant(entry, id))
                        && (entry.popup.read(cx).is_inside(event.position)
                            || self.in_panel(entry.id, event.position))
                }) {
                    break;
                }
                self.request_close_from(
                    id,
                    ChangeReason::OutsidePress,
                    None,
                    Some(InputEvent::MouseUp(event.clone())),
                    window,
                    cx,
                );
            }
        }
        if self.consume_release {
            window.prevent_default();
            cx.stop_propagation();
            self.consume_release = false;
        }
        if let Some((id, popup)) = self.dragging_drawer(cx) {
            let dismiss = popup.update(cx, |popup, cx| {
                let drawer = popup.drawer.as_mut().unwrap();
                let start = drawer.gesture_start.take().unwrap();
                let Presentation::Drawer(side) = popup.presentation else {
                    unreachable!();
                };
                let extent =
                    drawer.points[drawer.index] + side.drawer_travel(start, event.position);
                drawer.travel = px(0.);
                let minimum = drawer.points[0];
                if extent < minimum * 0.65 {
                    cx.notify();
                    return true;
                }
                let mut nearest = drawer.index;
                for (index, point) in drawer.points.iter().enumerate() {
                    if (*point - extent).abs() < (drawer.points[nearest] - extent).abs() {
                        nearest = index;
                    }
                }
                popup.snap_to(nearest, window, cx);
                false
            });
            if dismiss {
                self.request_close_from(
                    id,
                    ChangeReason::Swipe,
                    None,
                    Some(InputEvent::MouseUp(event.clone())),
                    window,
                    cx,
                );
            }
        }
    }

    fn dragging_drawer(&self, cx: &App) -> Option<(LayerId, Entity<Popup>)> {
        self.entries
            .iter()
            .rev()
            .find(|entry| {
                entry
                    .popup
                    .read(cx)
                    .drawer
                    .as_ref()
                    .is_some_and(|drawer| drawer.gesture_start.is_some())
            })
            .map(|entry| (entry.id, entry.popup.clone()))
    }
}

impl EventEmitter<OverlayEvent> for OverlayHost {}

impl Render for OverlayHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.descendants.clear();
        let host = cx.weak_entity();
        let modal = self
            .entries
            .iter()
            .rposition(|entry| entry.popup.read(cx).effective_modality() == Modality::Modal);
        div()
            .id("overlay-host")
            .relative()
            .size_full()
            .children(self.page.iter().map(|page| AccessibleRegion {
                id: "overlay-page".into(),
                hidden: modal.is_some(),
                child: page(),
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let down = host.clone();
                        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = down
                                    .update(cx, |host, cx| host.pointer_down(event, window, cx));
                            }
                        });
                        let up = host.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ =
                                    up.update(cx, |host, cx| host.pointer_up(event, window, cx));
                            }
                        });
                        let motion = host.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = motion.update(cx, |host, cx| {
                                    host.update_hover(Some(event.position), window, cx);
                                    if event.pressed_button == Some(MouseButton::Left)
                                        && let Some((_, popup)) = host.dragging_drawer(cx)
                                    {
                                        popup.update(cx, |popup, cx| {
                                            let drawer = popup.drawer.as_mut().unwrap();
                                            let start = drawer.gesture_start.unwrap();
                                            let Presentation::Drawer(side) = popup.presentation
                                            else {
                                                unreachable!();
                                            };
                                            drawer.travel =
                                                side.drawer_travel(start, event.position);
                                            cx.notify();
                                        });
                                    }
                                });
                            }
                        });
                        let touch = host.clone();
                        window.on_mouse_event(
                            move |event: &gpui::TouchDragEvent, phase, window, cx| {
                                if phase == DispatchPhase::Capture
                                    && event.phase != gpui::TouchPhase::Started
                                {
                                    let _ = touch.update(cx, |host, cx| {
                                        host.continue_drawer_touch(event, window, cx)
                                    });
                                }
                            },
                        );
                        let leave = host.clone();
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = leave.update(cx, |host, cx| {
                                    host.pending_hover = None;
                                    host.update_hover(None, window, cx);
                                });
                            }
                        });
                        window.on_mouse_event(move |event: &ScrollEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = host.update(cx, |host, cx| {
                                    for entry in host.entries.iter().rev() {
                                        let popup = entry.popup.read(cx);
                                        if popup.is_inside(event.position)
                                            || host.in_panel(entry.id, event.position)
                                        {
                                            break;
                                        }
                                        if popup.effective_modality() == Modality::Modal {
                                            cx.stop_propagation();
                                            break;
                                        }
                                    }
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !window.default_prevented() {
                    this.tab(event, window, cx);
                }
                if event.keystroke.key == "escape"
                    && !window.default_prevented()
                    && this
                        .entries
                        .last()
                        .is_some_and(|entry| entry.layer.topmost(cx))
                    && let Some(id) = this.escape_target(window, cx)
                {
                    let handled = this
                        .descendants
                        .iter()
                        .rev()
                        .filter(|panel| panel.owner == id)
                        .any(|panel| {
                            panel
                                .escape
                                .as_ref()
                                .is_some_and(|escape| escape(window, cx))
                        });
                    if !handled {
                        this.request_close_from(
                            id,
                            ChangeReason::EscapeKey,
                            None,
                            Some(InputEvent::Key(event.clone())),
                            window,
                            cx,
                        );
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                } else if Self::is_tab(event)
                    && !window.default_prevented()
                    && let Some(id) = this
                        .entries
                        .iter()
                        .rev()
                        .find(|entry| {
                            entry
                                .popup
                                .read(cx)
                                .focus_handle(cx)
                                .contains_focused(window, cx)
                        })
                        .map(|entry| entry.id)
                {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    this.focus_left(id, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .children(self.exiting.iter().map(|exit| {
                let progress = exit.presence.read(cx).progress(cx);
                let backdrop = exit.backdrop;
                let surface = exit.surface.clone();
                deferred(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, cx| {
                            if backdrop {
                                window.paint_quad(gpui::fill(
                                    bounds,
                                    rgba(crate::theme::SCRIM).opacity(progress),
                                ));
                            }
                            if let Some((bounds, paint)) = &surface {
                                paint(*bounds, progress, window, cx);
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .with_priority(exit.id.0 as usize)
            }))
            .children(self.entries.iter().enumerate().map(|(index, entry)| {
                deferred(AccessibleRegion {
                    id: ("overlay", entry.id.0).into(),
                    hidden: modal.is_some_and(|modal| index < modal),
                    child: div()
                        .absolute()
                        .inset_0()
                        .child(entry.popup.clone())
                        .into_any_element(),
                })
                .with_priority(entry.id.0 as usize)
            }))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "overlays")))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, size};

    mod dialog_input_tests;
    mod drawer_touch_tests;
    mod lifecycle_tests;
    mod menu_tests;
    mod select_tests;

    fn settle_dialog(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }

    struct Page {
        focus: FocusHandle,
        presses: Rc<Cell<usize>>,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let presses = self.presses.clone();
            div()
                .id("page")
                .size_full()
                .track_focus(&self.focus)
                .tab_index(0)
                .on_click(move |_, _, _| presses.set(presses.get() + 1))
        }
    }

    fn body(_: &mut Window, _: &mut Context<Popup>) -> AnyElement {
        div()
            .w(px(160.))
            .h(px(90.))
            .child("Content")
            .into_any_element()
    }

    #[gpui::test]
    fn hover_opens_after_delay_without_stealing_focus_and_crosses_the_gap(cx: &mut TestAppContext) {
        struct TriggerPage {
            host: WeakEntity<OverlayHost>,
            focus: FocusHandle,
            placement: Placement,
        }

        impl Render for TriggerPage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let placement = self.placement;
                let trigger = div()
                    .id("trigger")
                    .track_focus(&self.focus)
                    .absolute()
                    .left(placement.anchor.left())
                    .top(placement.anchor.top())
                    .w(placement.anchor.size.width)
                    .h(placement.anchor.size.height);
                div()
                    .size_full()
                    .child(if let Some(host) = self.host.upgrade() {
                        Popover::hover_trigger(
                            trigger,
                            "trigger",
                            &host,
                            Duration::from_millis(100),
                            Duration::from_millis(50),
                            move || Some(Popover::build("Preview", placement, body)),
                        )
                    } else {
                        trigger
                    })
            }
        }

        let mut placement =
            Placement::new(Bounds::new(point(px(50.), px(50.)), size(px(40.), px(20.))));
        placement.gap = px(18.);
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let focus = cx.update(|window, cx| {
            let focus = cx.focus_handle();
            let weak = host.downgrade();
            let page = cx.new(|_| TriggerPage {
                host: weak,
                focus: focus.clone(),
                placement,
            });
            host.update(cx, |host, cx| host.set_page(page, cx));
            focus.focus(window, cx);
            focus
        });
        cx.run_until_parked();
        let executor = cx.cx.executor();
        let outside = point(px(5.), px(5.));
        cx.simulate_mouse_move(placement.anchor.center(), None, Modifiers::none());
        cx.run_until_parked();
        cx.simulate_mouse_move(outside, None, Modifiers::none());
        executor.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);

        cx.simulate_mouse_move(placement.anchor.center(), None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        executor.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        let panel = host.read_with(cx, |host, cx| {
            host.entries
                .last()
                .unwrap()
                .popup
                .read(cx)
                .mounted
                .as_ref()
                .unwrap()
                .bounds
                .get()
                .unwrap()
        });
        cx.update(|window, _| assert!(focus.is_focused(window)));

        let bridge = point(
            (placement.anchor.center().x + panel.center().x) / 2.,
            (placement.anchor.bottom() + panel.top()) / 2.,
        );
        cx.simulate_mouse_move(bridge, None, Modifiers::none());
        executor.advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert!(host.read_with(cx, |host, _| host.top()).is_some());
        cx.simulate_mouse_move(outside, None, Modifiers::none());
        cx.run_until_parked();
        executor.advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    }

    #[gpui::test]
    fn modal_exit_paints_after_focus_returns_and_expires(cx: &mut TestAppContext) {
        let painted = Rc::new(Cell::new(0));
        let (host, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| Page {
                focus: cx.focus_handle(),
                presses: Rc::new(Cell::new(0)),
            });
            page.read(cx).focus.clone().focus(window, cx);
            OverlayHost::new(page, window, cx)
        });
        let (id, original) = cx.update(|window, cx| {
            let original = window.focused(cx).unwrap();
            let painted = painted.clone();
            let popup = Popup::centered("Animated", gpui::Role::Dialog, body)
                .transition(PresenceMotion::default())
                .paint_exit(move |_, _, _, _| painted.set(painted.get() + 1));
            (
                host.update(cx, |host, cx| host.open(popup, window, cx).0),
                original,
            )
        });
        cx.run_until_parked();
        let executor = cx.cx.executor();
        executor.advance_clock(PresenceMotion::default().duration);
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(host.update(cx, |host, cx| host.close(id, None, window, cx)));
            assert!(original.is_focused(window));
        });
        cx.run_until_parked();
        assert!(painted.get() > 0);
        assert!(host.read_with(cx, |host, _| host.top()).is_none());
        executor.advance_clock(PresenceMotion::default().duration);
        cx.run_until_parked();
        assert!(host.read_with(cx, |host, _| host.exiting.is_empty()));
    }

    #[gpui::test]
    fn escape_closes_children_first_and_restores_focus(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| Page {
                focus: cx.focus_handle(),
                presses: Rc::new(Cell::new(0)),
            });
            page.read(cx).focus.clone().focus(window, cx);
            OverlayHost::new(page, window, cx)
        });
        let (parent_id, parent, child_id, original) = cx.update(|window, cx| {
            let original = window.focused(cx).unwrap();
            let (parent_id, parent) = host.update(cx, |host, cx| {
                host.open(
                    Popup::centered("Parent", gpui::Role::Dialog, body),
                    window,
                    cx,
                )
            });
            let child_id = host.update(cx, |host, cx| {
                host.open_child(
                    parent_id,
                    Popover::build(
                        "Child",
                        Placement::new(Bounds::new(
                            point(px(20.), px(20.)),
                            size(px(30.), px(18.)),
                        )),
                        body,
                    ),
                    window,
                    cx,
                )
                .unwrap()
                .0
            });
            (parent_id, parent, child_id, original)
        });
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(child_id));
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(parent_id));
        cx.update(|window, cx| {
            assert!(
                parent
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            )
        });
        cx.simulate_keystrokes("escape");
        assert!(host.read_with(cx, |host, _| host.top()).is_none());
        cx.update(|window, _| assert!(original.is_focused(window)));
    }

    #[gpui::test]
    fn modal_outside_requires_press_and_release_and_consumes_page_click(cx: &mut TestAppContext) {
        let presses = Rc::new(Cell::new(0));
        let (host, cx) = cx.add_window_view(|window, cx| {
            let page = cx.new(|cx| Page {
                focus: cx.focus_handle(),
                presses: presses.clone(),
            });
            OverlayHost::new(page, window, cx)
        });
        let (id, dialog) = cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                host.open(
                    Popup::centered("Dialog", gpui::Role::Dialog, body),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        let inside = dialog.read_with(cx, |dialog, _| {
            dialog
                .mounted
                .as_ref()
                .unwrap()
                .bounds
                .get()
                .unwrap()
                .center()
        });
        let outside = point(px(3.), px(3.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(inside, MouseButton::Left, mods);
        cx.simulate_mouse_up(outside, MouseButton::Left, mods);
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        cx.simulate_mouse_down(outside, MouseButton::Left, mods);
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        cx.simulate_mouse_up(outside, MouseButton::Left, mods);
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        assert_eq!(presses.get(), 0);
    }

    #[gpui::test]
    fn alert_dialog_refuses_backdrop_and_traps_tab_in_both_directions(cx: &mut TestAppContext) {
        let refused = Rc::new(Cell::new(None));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (id, first, last) = cx.update(|window, cx| {
            let first = cx.focus_handle().tab_index(0).tab_stop(true);
            let last = cx.focus_handle().tab_index(1).tab_stop(true);
            let first_for_content = first.clone();
            let last_for_content = last.clone();
            let refused = refused.clone();
            let dialog = Popup::centered("Confirm", gpui::Role::AlertDialog, move |_, _| {
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .id("cancel")
                            .track_focus(&first_for_content)
                            .tab_index(0)
                            .role(Role::Button)
                            .child("Cancel"),
                    )
                    .child(
                        div()
                            .id("confirm")
                            .track_focus(&last_for_content)
                            .tab_index(1)
                            .role(Role::Button)
                            .child("Confirm"),
                    )
                    .into_any_element()
            })
            .focus_targets(Some(first.clone()), None)
            .on_dismiss_attempt(move |details| refused.set(Some(details.reason)));
            let id = host.update(cx, |host, cx| host.open(dialog, window, cx).0);
            (id, first, last)
        });
        cx.run_until_parked();
        let outside = point(px(3.), px(3.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(outside, MouseButton::Left, mods);
        cx.simulate_mouse_up(outside, MouseButton::Left, mods);
        assert_eq!(refused.get(), Some(DismissAttemptReason::OutsidePress));
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        cx.update(|window, _| assert!(first.is_focused(window)));
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, _| assert!(last.is_focused(window)));
        cx.simulate_keystrokes("tab");
        cx.update(|window, _| assert!(first.is_focused(window)));
    }

    #[gpui::test]
    fn popover_flips_when_its_preferred_side_has_no_room(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (anchor, popup) = cx.update(|window, cx| {
            let viewport = window.viewport_size();
            let anchor = Bounds::new(
                point(px(30.), viewport.height - px(20.)),
                size(px(40.), px(20.)),
            );
            let (_, popup) = host.update(cx, |host, cx| {
                host.open(
                    Popover::build("Anchored", Placement::new(anchor), body),
                    window,
                    cx,
                )
            });
            (anchor, popup)
        });
        cx.run_until_parked();
        let bounds = popup.read_with(cx, |popup, _| {
            popup.mounted.as_ref().unwrap().bounds.get().unwrap()
        });
        assert!(bounds.bottom() < anchor.top());
        assert!(bounds.left() >= px(8.));
    }

    #[gpui::test]
    fn custom_layers_dismiss_in_order_and_close_request_can_veto(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        let log = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (outer, inner) = cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                let outer_log = log.clone();
                let outer = host
                    .open(
                        custom_layer("Outer", body)
                            .at(point(px(30.), px(30.)))
                            .on_close_request(move |reason, _| {
                                outer_log.borrow_mut().push(reason);
                                false
                            }),
                        window,
                        cx,
                    )
                    .0;
                let inner_log = log.clone();
                let inner = host
                    .open_child(
                        outer,
                        custom_layer("Inner", body)
                            .at(point(px(210.), px(30.)))
                            .on_close_request(move |reason, _| {
                                inner_log.borrow_mut().push(reason);
                                true
                            }),
                        window,
                        cx,
                    )
                    .unwrap()
                    .0;
                (outer, inner)
            })
        });
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(inner));
        let outside = point(px(3.), px(3.));
        cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(outer));
        assert_eq!(
            *log.borrow(),
            [ChangeReason::OutsidePress, ChangeReason::OutsidePress]
        );
    }

    #[gpui::test]
    fn default_focus_enters_first_control_and_popover_closes_when_focus_leaves(
        cx: &mut TestAppContext,
    ) {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (page_focus, first, _) = cx.update(|window, cx| {
            let page = cx.new(|cx| Page {
                focus: cx.focus_handle().tab_index(0).tab_stop(true),
                presses: Rc::new(Cell::new(0)),
            });
            let page_focus = page.read(cx).focus.clone();
            let first = cx.focus_handle().tab_index(0).tab_stop(true);
            let content_focus = first.clone();
            let popup = Popover::build(
                "Popover",
                Placement::new(Bounds::new(point(px(20.), px(20.)), size(px(30.), px(18.)))),
                move |_, _| {
                    div()
                        .id("control")
                        .track_focus(&content_focus)
                        .role(Role::Button)
                        .child("Control")
                        .into_any_element()
                },
            );
            let id = host.update(cx, |host, cx| {
                host.set_page(page, cx);
                let (id, popup) = host.open(popup, window, cx);
                assert_eq!(popup.read(cx).open_reason(), OpenReason::Programmatic);
                id
            });
            (page_focus, first, id)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
        cx.update(|window, _| assert!(first.is_focused(window)));
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        cx.update(|window, _| assert!(page_focus.is_focused(window)));
    }

    #[gpui::test]
    fn controlled_popup_reports_accepted_close_when_owner_applies_it(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        let events = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (id, _subscription) = cx.update(|window, cx| {
            let events = events.clone();
            let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
                events.borrow_mut().push(event.clone());
            });
            let id = host.update(cx, |host, cx| {
                host.open(
                    Popup::centered("Confirm", gpui::Role::Dialog, body).controlled(),
                    window,
                    cx,
                )
                .0
            });
            (id, subscription)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                assert!(host.request_close(
                    id,
                    ChangeReason::EscapeKey,
                    Some("kept".into()),
                    window,
                    cx,
                ));
                assert_eq!(host.top(), Some(id));
            });
        });
        cx.run_until_parked();
        assert_eq!(*events.borrow(), [OverlayEvent::Opened(id)]);
        cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                assert!(host.apply_controlled_close(id, window, cx));
                assert!(!host.apply_controlled_close(id, window, cx));
            });
        });
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        assert_eq!(
            *events.borrow(),
            [
                OverlayEvent::Opened(id),
                OverlayEvent::Closed {
                    id,
                    reason: ChangeReason::EscapeKey,
                    value: Some("kept".into()),
                },
            ],
        );
    }

    #[gpui::test]
    fn controlled_popup_veto_does_not_supply_owner_close_reason(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        let events = Rc::new(RefCell::new(Vec::new()));
        let attempts = Rc::new(Cell::new(0));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (id, _subscription) = cx.update(|window, cx| {
            let events = events.clone();
            let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
                events.borrow_mut().push(event.clone());
            });
            let attempts = attempts.clone();
            let id = host.update(cx, |host, cx| {
                host.open(
                    Popup::centered("Confirm", gpui::Role::Dialog, body)
                        .controlled()
                        .on_close_request(move |reason, value| {
                            if reason == ChangeReason::Imperative {
                                assert_eq!(value, Some("superseded"));
                                return true;
                            }
                            assert_eq!((reason, value), (ChangeReason::EscapeKey, None));
                            attempts.set(attempts.get() + 1);
                            false
                        }),
                    window,
                    cx,
                )
                .0
            });
            (id, subscription)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(host.update(cx, |host, cx| {
                host.close(id, Some("superseded".into()), window, cx)
            }));
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(attempts.get(), 1);
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        assert_eq!(*events.borrow(), [OverlayEvent::Opened(id)]);
        cx.update(|window, cx| {
            assert!(host.update(cx, |host, cx| host.apply_controlled_close(id, window, cx)));
        });
        assert_eq!(attempts.get(), 1);
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        assert_eq!(
            *events.borrow(),
            [
                OverlayEvent::Opened(id),
                OverlayEvent::Closed {
                    id,
                    reason: ChangeReason::Imperative,
                    value: None,
                },
            ],
        );
    }

    fn replace_open_drawer_snap_points(
        cx: &mut TestAppContext,
        default_point: Pixels,
        replacement: &[Pixels],
        expected: Pixels,
    ) {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (id, drawer) = cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                host.open(
                    Drawer::build("Drawer", Side::Bottom, body)
                        .snap_points([px(250.), px(500.)], 0, None)
                        .default_snap_point(default_point),
                    window,
                    cx,
                )
            })
        });
        cx.run_until_parked();
        assert_eq!(
            drawer.read_with(cx, |drawer, _| drawer.snap_index()),
            Some(0)
        );
        cx.update(|window, cx| {
            assert!(drawer.update(cx, |drawer, cx| {
                drawer.set_snap_points(replacement.iter().copied(), None, window, cx)
            }));
        });
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        drawer.read_with(cx, |drawer, _| {
            let state = drawer.drawer.as_ref().unwrap();
            assert_eq!(state.points[state.index], expected);
            let bounds = drawer.mounted.as_ref().unwrap().bounds.get().unwrap();
            assert_eq!(bounds.size.height, expected);
        });
    }

    #[gpui::test]
    fn open_drawer_uses_first_replacement_when_current_and_default_disappear(
        cx: &mut TestAppContext,
    ) {
        replace_open_drawer_snap_points(cx, px(250.), &[px(100.), px(300.)], px(100.));
    }

    #[gpui::test]
    fn open_drawer_uses_default_when_it_becomes_available(cx: &mut TestAppContext) {
        replace_open_drawer_snap_points(cx, px(300.), &[px(100.), px(300.), px(450.)], px(300.));
    }

    #[gpui::test]
    fn drawer_swipes_to_another_snap_then_dismisses(cx: &mut TestAppContext) {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let drawer = cx.update(|window, cx| {
            host.update(cx, |host, cx| {
                host.open(
                    Drawer::build("Drawer", Side::Bottom, body).snap_points(
                        [px(100.), px(220.)],
                        0,
                        Some(0),
                    ),
                    window,
                    cx,
                )
                .1
            })
        });
        cx.run_until_parked();
        let bounds = drawer.read_with(cx, |drawer, _| {
            drawer.mounted.as_ref().unwrap().bounds.get().unwrap()
        });
        let grip = point(bounds.center().x, bounds.top() + px(9.));
        let raised = point(grip.x, grip.y - px(113.));
        let mods = Modifiers::default();
        cx.simulate_mouse_down(grip, MouseButton::Left, mods);
        cx.simulate_mouse_move(raised, MouseButton::Left, mods);
        cx.simulate_mouse_up(raised, MouseButton::Left, mods);
        assert_eq!(
            drawer.read_with(cx, |drawer, _| drawer.snap_index()),
            Some(1)
        );
        let bounds = drawer.read_with(cx, |drawer, _| {
            drawer.mounted.as_ref().unwrap().bounds.get().unwrap()
        });
        let grip = point(bounds.center().x, bounds.top() + px(9.));
        let lowered = point(grip.x, grip.y + px(185.));
        cx.simulate_mouse_down(grip, MouseButton::Left, mods);
        cx.simulate_mouse_up(lowered, MouseButton::Left, mods);
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
    }

    #[gpui::test]
    fn escape_routed_to_focused_non_modal_dialog_or_page(cx: &mut TestAppContext) {
        struct ShortcutPage(FocusHandle, Rc<Cell<usize>>);

        impl Render for ShortcutPage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let presses = self.1.clone();
                div()
                    .size_full()
                    .track_focus(&self.0)
                    .on_key_down(move |event, _, _| {
                        if event.keystroke.key == "escape" {
                            presses.set(presses.get() + 1);
                        }
                    })
            }
        }

        let presses = Rc::new(Cell::new(0));
        let refused = Rc::new(Cell::new(0));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (page_focus, first, last) = cx.update(|window, cx| {
            let page_focus = cx.focus_handle();
            let page = cx.new(|_| ShortcutPage(page_focus.clone(), presses.clone()));
            host.update(cx, |host, cx| {
                host.set_page(page, cx);
                let first = host.open(
                    Popup::centered("First", gpui::Role::Dialog, body).modality(Modality::NonModal),
                    window,
                    cx,
                );
                page_focus.focus(window, cx);
                let last = host.open(
                    Popup::centered("Last", gpui::Role::Dialog, body)
                        .modality(Modality::NonModal)
                        .auto_focus(false)
                        .on_dismiss_attempt({
                            let refused = refused.clone();
                            move |_| refused.set(refused.get() + 1)
                        }),
                    window,
                    cx,
                );
                (page_focus, first, last.0)
            })
        });
        cx.run_until_parked();
        let outside = point(px(3.), px(3.));
        cx.simulate_mouse_down(outside, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(outside, MouseButton::Left, Modifiers::none());
        assert_eq!(refused.get(), 0);
        cx.update(|window, cx| page_focus.focus(window, cx));
        cx.simulate_keystrokes("escape");
        assert_eq!(presses.get(), 1);
        assert_eq!(
            host.read_with(cx, |host, _| host.entries().collect::<Vec<_>>()),
            [first.0, last]
        );

        cx.update(|window, cx| first.1.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("escape");
        assert_eq!(
            host.read_with(cx, |host, _| host.entries().collect::<Vec<_>>()),
            [last]
        );
        assert_eq!(presses.get(), 1);
    }

    #[gpui::test]
    fn submitted_return_value_is_vetoed_then_reported_once(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        let decisions = Rc::new(RefCell::new(Vec::new()));
        let allowed = Rc::new(Cell::new(false));
        let events = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        let (id, popup, _subscription) = cx.update(|window, cx| {
            let events = events.clone();
            let subscription = cx.subscribe(&host, move |_, event: &OverlayEvent, _| {
                events.borrow_mut().push(event.clone());
            });
            let allowed = allowed.clone();
            let decisions = decisions.clone();
            let (id, popup) = host.update(cx, |host, cx| {
                host.open(
                    Popup::centered("Confirm", gpui::Role::Dialog, body)
                        .dismissible(false)
                        .on_close_request(move |reason, value| {
                            decisions
                                .borrow_mut()
                                .push((reason, value.unwrap().to_owned()));
                            allowed.get()
                        }),
                    window,
                    cx,
                )
            });
            (id, popup, subscription)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            popup.update(cx, |popup, cx| {
                popup.submit(Some("vetoed".into()), window, cx)
            });
        });
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        assert_eq!(*events.borrow(), [OverlayEvent::Opened(id)]);
        allowed.set(true);
        cx.update(|window, cx| {
            popup.update(cx, |popup, cx| {
                popup.submit(Some("accepted".into()), window, cx);
                assert_eq!(decisions.borrow().len(), 1);
            });
        });
        assert_eq!(host.read_with(cx, |host, _| host.top()), None);
        assert_eq!(
            *decisions.borrow(),
            [
                (ChangeReason::ClosePress, "vetoed".to_owned()),
                (ChangeReason::ClosePress, "accepted".to_owned()),
            ]
        );
        assert_eq!(
            *events.borrow(),
            [
                OverlayEvent::Opened(id),
                OverlayEvent::Closed {
                    id,
                    reason: ChangeReason::ClosePress,
                    value: Some("accepted".into()),
                },
            ]
        );
    }

    #[gpui::test]
    fn press_trigger_wakes_popup_and_updates_payload_without_reopening(cx: &mut TestAppContext) {
        use std::cell::RefCell;

        struct TriggerPage {
            host: WeakEntity<OverlayHost>,
            focus: FocusHandle,
            wakes: Rc<Cell<usize>>,
            payloads: Rc<RefCell<Vec<SharedString>>>,
        }

        impl Render for TriggerPage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let wakes = self.wakes.clone();
                let payloads = self.payloads.clone();
                Popup::press_trigger(
                    div().id("open").size(px(40.)).track_focus(&self.focus),
                    &self.host.upgrade().unwrap(),
                    move || {
                        wakes.set(wakes.get() + 1);
                        let payloads = payloads.clone();
                        Some(
                            Popup::new(
                                "Details",
                                Placement::new(Bounds::new(
                                    point(px(0.), px(0.)),
                                    gpui::size(px(40.), px(40.)),
                                )),
                                body,
                            )
                            .auto_focus(false)
                            .with_payload("first")
                            .payload_content(
                                move |payload, window, cx| {
                                    payloads.borrow_mut().push(payload.unwrap().clone());
                                    body(window, cx)
                                },
                            ),
                        )
                    },
                )
            }
        }

        let wakes = Rc::new(Cell::new(0));
        let payloads = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        cx.update(|_, cx| {
            let page = cx.new(|cx| TriggerPage {
                host: host.downgrade(),
                focus: cx.focus_handle(),
                wakes: wakes.clone(),
                payloads: payloads.clone(),
            });
            host.update(cx, |host, cx| host.set_page(page, cx));
        });
        cx.run_until_parked();
        let trigger = point(px(15.), px(15.));
        cx.simulate_mouse_move(trigger, None, Modifiers::none());
        assert_eq!(wakes.get(), 0);
        assert!(payloads.borrow().is_empty());
        cx.simulate_mouse_down(trigger, MouseButton::Left, Modifiers::none());
        assert_eq!(wakes.get(), 0);
        cx.simulate_mouse_up(trigger, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(wakes.get(), 1);
        let (id, popup) = host.read_with(cx, |host, _| {
            let entry = host.entries.last().unwrap();
            (entry.id, entry.popup.clone())
        });
        assert_eq!(
            payloads.borrow().first().map(|value| value.as_str()),
            Some("first")
        );
        cx.update(|_, cx| popup.update(cx, |popup, cx| popup.set_payload(Some("next".into()), cx)));
        cx.run_until_parked();
        assert_eq!(host.read_with(cx, |host, _| host.top()), Some(id));
        assert_eq!(
            payloads.borrow().last().map(|value| value.as_str()),
            Some("next")
        );
        cx.simulate_click(trigger, Modifiers::none());
        assert!(host.read_with(cx, |host, _| host.top()).is_none());
        assert_eq!(wakes.get(), 1);
    }
}
