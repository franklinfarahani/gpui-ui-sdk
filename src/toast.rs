//! Upstream: `@ui-sdk/core/toast`, `packages/core/src/components/toast/toast.ts`.
//!
//! ```
//! use gpui_ui_sdk::toast::{create_toaster, ToasterOptions};
//! let toaster = create_toaster(ToasterOptions::default());
//! let saved = toaster.success("Saved");
//! toaster.dismiss(Some(&saved));
//! ```
//!
//! GPUI mounts native elements and exposes typed state to render functions.
//! Durations use Rust's `Duration` with a persistent variant. Actions return
//! the kernel's synchronous or pending result, and queue subscriptions wake
//! window entities through the GPUI executor. Mount
//! [`crate::platform::prepare_announcements`] once per window for spoken toasts.

use crate::drag_and_drop::DragBinding;
use crate::kernel::{ChangeSource, InputEvent, is_focus_from_keyboard, source_of};
use crate::motion::{VelocityTracker, create_velocity_tracker};
use gpui::{
    AnyElement, App, Bounds, Context, EventEmitter, FocusHandle, Focusable, HitboxBehavior,
    KeyDownEvent, Pixels, Point, Role, SharedString, Subscription, Task, TouchDragEvent,
    TouchPhase, Window, deferred, div, prelude::*, px,
};
use std::{
    cell::{Cell, RefCell},
    fmt,
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

mod agent;
mod announcements;
use announcements::toast_text;
mod parts;
mod queue;
pub use parts::*;
use queue::ActionOutcome;
pub use queue::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toast")))]
mod tests;

/// The vertical edge occupied by the region.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastSide {
    /// The top edge.
    Top,
    /// The bottom edge.
    #[default]
    Bottom,
}

/// Alignment along the region's edge.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastAlign {
    /// The writing direction's beginning.
    Start,
    /// The center of the edge.
    Center,
    /// The writing direction's end.
    #[default]
    End,
}

/// A reason for pausing region countdowns.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum ToastPauseReason {
    /// The pointer is in the region.
    ItemHover,
    /// Keyboard focus is in the region.
    FocusIn,
    /// The window is inactive.
    WindowBlur,
    /// The window is hidden.
    PageHide,
    /// A swipe is underway.
    Swipe,
    /// An application-defined reason.
    Custom(SharedString),
}

/// Options for an app-placed toast region.
#[derive(Clone, Debug)]
pub struct ToastRegionOptions {
    /// Its queue. Uses the shared toaster when omitted.
    pub toaster: Option<Toaster>,
    /// Its vertical edge.
    pub side: ToastSide,
    /// Its alignment along that edge.
    pub align: ToastAlign,
    /// The number of notifications that can be visible at once.
    #[doc(alias = "maxVisible")]
    pub max_visible: usize,
    /// Keeps the stack expanded.
    pub expanded: bool,
    /// The focus shortcut. An absent shortcut disables it.
    pub shortcut: Option<SharedString>,
    /// Text announced while a button has been pending for at least a second.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: SharedString,
    /// Enables diagnostic output.
    pub debug: bool,
}

impl Default for ToastRegionOptions {
    fn default() -> Self {
        Self {
            toaster: None,
            side: ToastSide::Bottom,
            align: ToastAlign::End,
            max_visible: 3,
            expanded: false,
            shortcut: Some("F6".into()),
            pending_announcement: crate::kernel::DEFAULT_PENDING_ANNOUNCEMENT.into(),
            debug: false,
        }
    }
}

/// Options the adapter resolves when placing or hosting a region.
#[derive(Clone, Debug)]
pub struct ToastRegionInternalOptions {
    /// The queue associated with this region.
    pub toaster: Toaster,
    /// The vertical edge.
    pub side: ToastSide,
    /// Alignment within that edge.
    pub align: ToastAlign,
    /// The number of active notifications to render.
    #[doc(alias = "maxVisible")]
    pub max_visible: usize,
    /// Keeps the stack expanded.
    pub expanded: bool,
    /// Focus shortcut.
    pub shortcut: Option<SharedString>,
    /// Pending action announcement.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: SharedString,
    /// Enables diagnostics.
    pub debug: bool,
    /// The region's accessible name.
    pub label: SharedString,
    /// Whether the application supplied this region directly.
    pub placed: bool,
}

impl ToastRegionInternalOptions {
    fn resolve(options: ToastRegionOptions, placed: bool) -> Self {
        Self {
            toaster: options.toaster.unwrap_or_else(shared_toaster),
            side: options.side,
            align: options.align,
            max_visible: options.max_visible,
            expanded: options.expanded,
            shortcut: options.shortcut,
            pending_announcement: options.pending_announcement,
            debug: options.debug,
            label: "Notifications".into(),
            placed,
        }
    }
}

/// A toast rendered in a region.
#[derive(Clone, Debug)]
pub struct ToastItem {
    /// Its data.
    pub toast: Toast,
    /// Its index in the visible stack, with the newest at zero.
    pub index: usize,
    /// Whether it is leaving the stack.
    pub leaving: bool,
}

/// State for drawing a region.
#[derive(Clone, Debug)]
pub struct ToastRegionState {
    /// The vertical edge.
    pub side: ToastSide,
    /// The alignment along the edge.
    pub align: ToastAlign,
    /// Whether the stack is expanded.
    pub expanded: bool,
    /// Visible and exiting items, newest first.
    pub toasts: Vec<ToastItem>,
}

/// State for drawing an individual toast.
#[derive(Clone, Copy, Debug)]
pub struct ToastState {
    /// Its purpose.
    pub r#type: ToastType,
    /// Its stack index.
    pub index: usize,
    /// Whether it occupies the front slot.
    pub front: bool,
    /// Whether the stack is expanded.
    pub expanded: bool,
    /// Whether the countdown is paused.
    pub paused: bool,
    /// Whether the toast is leaving.
    pub leaving: bool,
}

/// The region factory and its part names.
#[derive(Clone, Copy, Debug, Default)]
pub struct ToastRegionPrimitive;

impl ToastRegionPrimitive {
    /// The region's default options.
    #[must_use]
    pub fn options(self) -> crate::kernel::PropSchema {
        use crate::kernel::{PropKind, PropSchema};
        PropSchema::default()
            .with("toaster", PropKind::Value)
            .with("side", PropKind::String)
            .with("align", PropKind::String)
            .with("maxVisible", PropKind::Number)
            .with("expanded", PropKind::Boolean)
            .with("shortcut", PropKind::String)
            .with("pendingAnnouncement", PropKind::String)
            .with("label", PropKind::String)
            .with("placed", PropKind::Boolean)
            .with("debug", PropKind::Boolean)
    }

    /// The available toast slots.
    #[must_use]
    pub const fn slots(self) -> [&'static str; 8] {
        [
            "region",
            "list",
            "root",
            "title",
            "description",
            "progress",
            "action",
            "close",
        ]
    }
}

/// The Toast region primitive.
#[doc(alias = "toastRegion")]
pub const TOAST_REGION: ToastRegionPrimitive = ToastRegionPrimitive;

/// Imperative actions for a mounted region.
#[derive(Clone, Debug)]
pub struct ToastRegionApi(gpui::WeakEntity<ToastRegion>);

impl ToastRegionApi {
    /// Moves keyboard focus into the region, or restores it if already there.
    pub fn focus(&self, window: &mut Window, cx: &mut App) -> bool {
        self.0
            .update(cx, |region, cx| region.toggle_focus(window, cx))
            .unwrap_or(false)
    }

    /// Holds countdowns until the reason is cleared.
    pub fn pause(&self, reason: ToastPauseReason, cx: &mut App) {
        let _ = self.0.update(cx, |region, cx| {
            region.pause_reasons.insert(reason);
            region.sync_timers(cx);
            cx.notify();
        });
    }

    /// Releases a hold on countdowns.
    pub fn resume(&self, reason: &ToastPauseReason, cx: &mut App) {
        let _ = self.0.update(cx, |region, cx| {
            region.pause_reasons.remove(reason);
            region.sync_timers(cx);
            cx.notify();
        });
    }
}

/// A dismissal recorded by a region.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToastDismissed {
    /// The toast's identity.
    pub id: SharedString,
    /// What caused the dismissal.
    pub reason: ToastDismissReason,
}

/// A button dismissal and the initiating interaction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToastButtonDismissed {
    /// The dismissal.
    pub dismissal: ToastDismissed,
    /// The initiating interaction.
    pub source: ChangeSource,
}

type RegionRender = Rc<dyn Fn(&ToastRegionParts, &mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
struct Renderer(RegionRender);

impl fmt::Debug for Renderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Renderer").finish_non_exhaustive()
    }
}

type QueueSignal = Rc<RefCell<Option<futures_channel::oneshot::Sender<()>>>>;

fn listen(toaster: &Toaster, signal: QueueSignal) -> RemoveListener {
    RemoveListener(Box::new(toaster.subscribe(move || {
        if let Some(send) = signal.borrow_mut().take() {
            let _ = send.send(());
        }
    })))
}

struct RemoveListener(Box<dyn Fn()>);
impl fmt::Debug for RemoveListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoveListener").finish_non_exhaustive()
    }
}
impl Drop for RemoveListener {
    fn drop(&mut self) {
        (self.0)();
    }
}

const TOAST_EXIT_DURATION: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum ToastButton {
    Action,
    Close,
}

impl ToastButton {
    const fn index(self) -> usize {
        match self {
            Self::Action => 0,
            Self::Close => 1,
        }
    }
}
/// A direction a toast may be swiped toward to dismiss it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ToastSwipeDirection {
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
    mouse: Option<DragBinding>,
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

#[derive(Debug)]
struct ToastExit {
    under_pointer: bool,
    top: Pixels,
    swipe_offset: Option<(SwipeAxis, f32)>,
    _task: Task<()>,
}

#[derive(Debug, Default)]
struct ToastButtonRun {
    task: Option<Task<()>>,
    announcement: Option<Task<()>>,
    announced: bool,
    error: Option<SharedString>,
}

#[derive(Debug)]
struct RegionItem {
    id: SharedString,
    toast: Toast,
    remaining: Option<Duration>,
    lifetime: Option<Duration>,
    countdown: Option<(web_time::Instant, Task<()>)>,
    buttons: [ToastButtonRun; 2],
    close_action: Option<ToastActionHandler>,
    action_props: ToastActionProps,
    index: usize,
    focus: FocusHandle,
    button_focus: [FocusHandle; 2],
    visible: bool,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    layout_top: Rc<Cell<Pixels>>,
    button_bounds: Rc<Cell<[Option<Bounds<Pixels>>; 2]>>,
    announced_version: u64,
    needs_announcement: bool,
    dismissed: bool,
    exit: Option<ToastExit>,
}

/// Window-local behavior for a toast region. The app provides its composition.
#[derive(Debug)]
pub struct ToastRegion {
    items: Vec<RegionItem>,
    announcements: Option<(Instant, Task<()>)>,
    options: ToastRegionInternalOptions,
    window: gpui::AnyWindowHandle,
    focus: FocusHandle,
    previous_focus: Option<gpui::WeakFocusHandle>,
    entered_by_shortcut: bool,
    hovered: bool,
    pointer: Point<Pixels>,
    region_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    focused: bool,
    inactive: bool,
    hidden: bool,
    mounted: bool,
    rtl: bool,
    pause_reasons: std::collections::HashSet<ToastPauseReason>,
    swipe_directions: Vec<ToastSwipeDirection>,
    swipe: Option<ToastSwipe>,
    watching_swipe_mount: bool,
    renderer: Option<Renderer>,
    attachment: Option<ToastRegionAttachment>,
    signal: QueueSignal,
    _listener: RemoveListener,
    _queue_watcher: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ToastDismissed> for ToastRegion {}
impl EventEmitter<ToastButtonDismissed> for ToastRegion {}

impl Focusable for ToastRegion {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ToastRegion {
    /// Builds an app-placed region.
    pub fn new(options: ToastRegionOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_options(
            ToastRegionInternalOptions::resolve(options, true),
            window,
            cx,
        )
    }

    /// Builds a region for a toaster mounted by an overlay host.
    pub fn hosted(
        options: ToastRegionOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_options(
            ToastRegionInternalOptions::resolve(options, false),
            window,
            cx,
        )
    }

    /// Builds a region with adapter options such as its accessible label.
    pub fn with_options(
        options: ToastRegionInternalOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
                this.entered_by_shortcut = false;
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
                if window.window_handle() != window_handle
                    || !this.mounted
                    || window.default_prevented()
                {
                    return;
                }
                if this.options.shortcut.as_deref().is_some_and(|shortcut| {
                    crate::platform::matches_shortcut(
                        &event.keystroke,
                        shortcut,
                        Default::default(),
                    )
                }) {
                    this.toggle_focus(window, cx);
                } else if event.keystroke.key == "tab" && this.focus.contains_focused(window, cx) {
                    this.focused = true;
                    this.sync_timers(cx);
                    cx.notify();
                }
            }),
        ];
        let (send, mut receive) = futures_channel::oneshot::channel();
        let signal = Rc::new(RefCell::new(Some(send)));
        let listener = listen(&options.toaster, signal.clone());
        let wake = signal.clone();
        let queue_watcher = cx.spawn_in(window, async move |this, cx| {
            loop {
                if receive.await.is_err() {
                    break;
                }
                let (send, next) = futures_channel::oneshot::channel();
                *wake.borrow_mut() = Some(send);
                receive = next;
                if this
                    .update_in(cx, |region, window, cx| region.refresh(Some(window), cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let vertical = match options.side {
            ToastSide::Top => ToastSwipeDirection::Up,
            ToastSide::Bottom => ToastSwipeDirection::Down,
        };
        let horizontal = match options.align {
            ToastAlign::Start => Some(ToastSwipeDirection::Left),
            ToastAlign::Center => None,
            ToastAlign::End => Some(ToastSwipeDirection::Right),
        };
        Self {
            items: Vec::new(),
            announcements: None,
            options,
            window: window_handle,
            focus,
            previous_focus: None,
            entered_by_shortcut: false,
            hovered: false,
            pointer: window.mouse_position(),
            region_bounds: Default::default(),
            focused: false,
            inactive: !window.is_window_active(),
            hidden: !window.visibility().is_visible(),
            mounted: false,
            rtl: false,
            pause_reasons: Default::default(),
            swipe_directions: [Some(vertical), horizontal].into_iter().flatten().collect(),
            swipe: None,
            watching_swipe_mount: false,
            renderer: None,
            attachment: None,
            signal,
            _listener: listener,
            _queue_watcher: queue_watcher,
            _subscriptions: subscriptions,
        }
    }

    /// Supplies the native region composition.
    #[must_use]
    pub fn render_with(
        mut self,
        render: impl Fn(&ToastRegionParts, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.renderer = Some(Renderer(Rc::new(render)));
        self
    }

    /// Updates the mounted region without restarting unchanged countdowns.
    /// Changing the toaster releases the old queue and follows the new one.
    pub fn update_options(
        &mut self,
        update: impl FnOnce(&mut ToastRegionInternalOptions),
        cx: &mut Context<Self>,
    ) {
        let mut next = self.options.clone();
        update(&mut next);
        let switched = !next.toaster.same_queue(self.toaster());
        let reconnect = switched || next.placed != self.options.placed;
        let moved = next.side != self.options.side || next.align != self.options.align;
        if switched {
            self._listener = listen(&next.toaster, self.signal.clone());
        }
        self.options = next;
        if reconnect {
            self.attachment = None;
            if self.mounted {
                self.attachment =
                    Some(toaster_internals(self.toaster()).attach_region(self.options.placed));
            }
        }
        if moved {
            self.swipe_directions = vec![match self.options.side {
                ToastSide::Top => ToastSwipeDirection::Up,
                ToastSide::Bottom => ToastSwipeDirection::Down,
            }];
            self.set_rtl(self.rtl);
            self.swipe = None;
        }
        self.refresh(None, cx);
    }

    /// Sets the writing direction for horizontal swipes.
    pub fn set_rtl(&mut self, rtl: bool) {
        self.rtl = rtl;
        let horizontal = match (self.options.align, rtl) {
            (ToastAlign::Start, false) | (ToastAlign::End, true) => Some(ToastSwipeDirection::Left),
            (ToastAlign::End, false) | (ToastAlign::Start, true) => {
                Some(ToastSwipeDirection::Right)
            }
            (ToastAlign::Center, _) => None,
        };
        self.swipe_directions
            .retain(|direction| direction.axis() == SwipeAxis::Vertical);
        self.swipe_directions.extend(horizontal);
    }

    /// Supplies the imperative operations for this region.
    #[must_use]
    pub fn api(entity: &gpui::Entity<Self>) -> ToastRegionApi {
        ToastRegionApi(entity.downgrade())
    }

    fn toaster(&self) -> &Toaster {
        &self.options.toaster
    }

    fn superseded(&self) -> bool {
        !self.options.placed && toaster_internals(self.toaster()).has_placed_region()
    }

    fn refresh(&mut self, mut window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.superseded() {
            self.mounted = false;
            self.attachment = None;
            self.items.clear();
            self.announcements = None;
            self.swipe = None;
            self.previous_focus = None;
            self.entered_by_shortcut = false;
            self.pause_reasons.clear();
            self.hovered = false;
            self.focused = false;
            cx.notify();
            return;
        }
        let queued = self.toaster().toasts();
        // GPUI coalesces queue notifications. A dismissal and a new toast
        // with the same public id can arrive in one update.
        if let Some(swipe) = &self.swipe
            && !self.items.iter().any(|item| {
                item.id == swipe.id && queued.iter().any(|toast| toast.order == item.toast.order)
            })
        {
            self.swipe = None;
        }
        let mut previous = std::mem::take(&mut self.items);
        let closing_focus = window.as_ref().and_then(|window| {
            previous
                .iter()
                .find(|item| {
                    item.visible
                        && item.focus.contains_focused(window, cx)
                        && !queued
                            .iter()
                            .take(self.options.max_visible)
                            .any(|toast| toast.order == item.toast.order)
                })
                .map(|item| item.index)
        });
        for toast in queued.iter() {
            let mut item = if let Some(index) = previous
                .iter()
                .position(|item| item.toast.order == toast.order)
            {
                previous.remove(index)
            } else {
                RegionItem {
                    id: toast.id.clone(),
                    toast: toast.clone(),
                    remaining: None,
                    lifetime: None,
                    index: 0,
                    countdown: None,
                    buttons: Default::default(),
                    close_action: None,
                    action_props: Default::default(),
                    focus: cx.focus_handle(),
                    button_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
                    visible: false,
                    bounds: Default::default(),
                    layout_top: Default::default(),
                    button_bounds: Default::default(),
                    announced_version: 0,
                    needs_announcement: false,
                    dismissed: false,
                    exit: None,
                }
            };
            if item.lifetime.is_none() || item.toast.version != toast.version {
                item.lifetime = match toast.duration {
                    ToastDuration::Timed(value) => Some(value),
                    ToastDuration::Persistent => None,
                };
                item.remaining = item.lifetime;
                item.countdown = None;
            }
            item.toast = toast.clone();
            self.items.push(item);
        }
        for mut item in previous {
            if queued.iter().any(|toast| toast.id == item.id) {
                continue;
            }
            item.dismissed = true;
            item.buttons = Default::default();
            self.items.push(item);
        }
        self.items
            .sort_by_key(|item| std::cmp::Reverse(item.toast.order));
        self.sync_timers(cx);
        self.schedule_announcements(cx);
        if let Some(index) = closing_focus
            && let Some(window) = window.as_mut()
        {
            let mut visible = self.items.iter().filter(|item| item.visible);
            if let Some(next) = visible.clone().nth(index).or_else(|| visible.next_back()) {
                next.focus.focus(window, cx);
            } else {
                self.restore_focus(window, cx);
            }
        }
        cx.notify();
    }

    fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        let reason = ToastPauseReason::Custom("agent".into());
        if paused {
            self.pause_reasons.insert(reason);
        } else {
            self.pause_reasons.remove(&reason);
        }
        self.sync_timers(cx);
        cx.notify();
    }

    fn close(
        &mut self,
        id: &str,
        reason: ToastDismissReason,
        event: Option<InputEvent>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let source = event
            .as_ref()
            .map(InputEvent::source)
            .or_else(|| crate::kernel::Cause::current().source)
            .unwrap_or(match reason {
                ToastDismissReason::EscapeKey => ChangeSource::Keyboard,
                ToastDismissReason::Swipe => window
                    .as_ref()
                    .map_or(ChangeSource::Mouse, |window| source_of(None, window)),
                _ => ChangeSource::Programmatic,
            });
        self.close_with_source(id, reason, event, source, window, cx)
    }

    fn close_with_source(
        &mut self,
        id: &str,
        reason: ToastDismissReason,
        event: Option<InputEvent>,
        source: ChangeSource,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self
            .items
            .iter()
            .find(|item| !item.dismissed && item.id.as_ref() == id)
            .is_some_and(|item| {
                (!item.toast.dismissible
                    && matches!(
                        reason,
                        ToastDismissReason::EscapeKey | ToastDismissReason::Swipe
                    ))
                    || !self.toaster().toasts().iter().any(|live| {
                        live.order == item.toast.order
                            && (reason != ToastDismissReason::Timeout
                                || live.version == item.toast.version)
                    })
            })
            || !self.toaster().close(id, reason, event, source)
        {
            return false;
        }
        if let Some(window) = window.as_ref() {
            self.pointer = window.mouse_position();
            if source == ChangeSource::Touch {
                self.hovered = false;
            }
        }
        self.refresh(window, cx);
        cx.emit(ToastDismissed {
            id: id.to_owned().into(),
            reason,
        });
        true
    }
    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let mut visible = 0;
        for item in &mut self.items {
            let shown = !item.dismissed && visible < self.options.max_visible;
            if !item.dismissed {
                visible += 1;
            }
            item.visible = shown;
            if shown {
                item.index = visible - 1;
            }
            if shown {
                item.exit = None;
            } else if let Some(bounds) = item.bounds.get()
                && item.exit.is_none()
            {
                let id = item.id.clone();
                let under_pointer = self.hovered && bounds.contains(&self.pointer);
                let timer = cx.background_executor().timer(TOAST_EXIT_DURATION);
                item.exit = Some(ToastExit {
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
            !self
                .items
                .iter()
                .any(|item| item.id == swipe.id && item.visible && item.toast.dismissible)
        }) {
            self.swipe = None;
            cx.notify();
        }
        let swiping = self
            .swipe
            .as_ref()
            .is_some_and(|swipe| swipe.axis.is_some());
        let paused = !self.mounted
            || !self.pause_reasons.is_empty()
            || self.pointer_attention()
            || self.focused
            || self.inactive
            || self.hidden
            || swiping;
        for item in &mut self.items {
            let Some(remaining) = item.remaining else {
                continue;
            };
            if paused || !item.visible || item.buttons.iter().any(|button| button.task.is_some()) {
                if let Some((start, _)) = item.countdown.take() {
                    item.remaining =
                        Some(remaining.saturating_sub(now.saturating_duration_since(start)));
                    cx.notify();
                }
            } else if item.countdown.is_none() {
                cx.notify();
                let id = item.id.clone();
                let timer = cx.background_executor().timer(remaining);
                let window = self.window;
                item.countdown = Some((
                    now,
                    cx.spawn(async move |this, cx| {
                        timer.await;
                        let _ = window.update(cx, |_, window, cx| {
                            let _ = this.update(cx, |this, cx| {
                                if !this.close(
                                    &id,
                                    ToastDismissReason::Timeout,
                                    None,
                                    Some(window),
                                    cx,
                                ) && let Some(item) =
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
        self.options.expanded || self.pointer_attention() || self.focused
    }

    fn mouse_down(
        &mut self,
        id: &SharedString,
        event: &gpui::MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self.begin_swipe(id, event.position, ToastSwipeInput::Mouse, window, cx) {
            return;
        }
        if let Some(swipe) = &mut self.swipe {
            swipe.mouse = DragBinding::swipe(
                event,
                cx,
                |this, position, cx| {
                    this.move_swipe(position, cx);
                    match &this.swipe {
                        None => Some(false),
                        Some(swipe) => swipe.axis.map(|_| true),
                    }
                },
                Self::move_swipe,
                Self::end_swipe,
                |this, _, cx| this.cancel_swipe(cx),
            );
        }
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
            || !self
                .items
                .iter()
                .any(|item| item.visible && &item.id == id && item.toast.dismissible)
        {
            return false;
        }
        let now = cx.background_executor().now();
        let mut swipe = ToastSwipe {
            id: id.clone(),
            input,
            mouse: None,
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
            // Pickup pauses the timer. The following frame starts translation.
            swipe.axis = Some(axis);
            swipe.sample(position, cx.background_executor().now());
            self.sync_timers(cx);
            cx.notify();
            return;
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

    fn end_swipe(
        &mut self,
        position: Point<Pixels>,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(swipe) = self.swipe.take() else {
            return;
        };
        let Some(axis) = swipe.axis else {
            let delta = position - swipe.origin;
            if let ToastSwipeInput::Touch(Some((button, bounds))) = swipe.input
                && bounds.contains(&position)
                && f32::from(delta.x).hypot(delta.y.into()) < ToastSwipe::SLOP
            {
                let _ = self.press_button(
                    &swipe.id,
                    button,
                    ChangeSource::Touch,
                    Some(event),
                    window,
                    cx,
                );
            }
            return;
        };
        if matches!(swipe.input, ToastSwipeInput::Touch(_)) {
            window.prevent_default();
            cx.stop_propagation();
        }
        let distance = axis.coordinate(position - swipe.origin);
        let velocity = swipe.velocity(axis, cx.background_executor().now());
        if self.swipe_directions.iter().any(|direction| {
            let travel = direction.along(distance);
            direction.axis() == axis
                && (travel >= 40.
                    || (travel > ToastSwipe::SLOP && direction.along(velocity) >= 0.3))
        }) && self.close(
            &swipe.id,
            ToastDismissReason::Swipe,
            Some(event),
            Some(window),
            cx,
        ) && let Some(exit) = self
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
        self.entered_by_shortcut = false;
        if let Some(previous) = self.previous_focus.take().and_then(|focus| focus.upgrade())
            && previous.is_rendered(window)
        {
            previous.focus(window, cx);
        } else {
            window.blur(cx);
        }
    }

    fn toggle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.mounted {
            return false;
        }
        if self.focus.contains_focused(window, cx) {
            if self.focused {
                self.restore_focus(window, cx);
            } else {
                self.focused = true;
                self.sync_timers(cx);
                cx.notify();
            }
            true
        } else if let Some(item) = self
            .items
            .iter()
            .find(|item| item.visible && item.focus.is_rendered(window))
        {
            self.previous_focus = window.focused(cx).map(|focus| focus.downgrade());
            self.entered_by_shortcut = true;
            item.focus.focus(window, cx);
            self.focused = true;
            self.sync_timers(cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    fn tab_from_region(&mut self, backward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.entered_by_shortcut
            || !self
                .previous_focus
                .as_ref()
                .and_then(|focus| focus.upgrade())
                .is_some_and(|focus| focus.is_rendered(window))
        {
            return;
        }
        let mut stops = self
            .items
            .iter()
            .filter(|item| item.visible && item.bounds.get().is_some())
            .flat_map(|item| std::iter::once(&item.focus).chain(item.button_focus.iter()))
            .filter(|focus| focus.is_rendered(window));
        let edge = if backward {
            stops.next()
        } else {
            stops.next_back()
        };
        if edge.is_some_and(|edge| edge.is_focused(window)) {
            window.prevent_default();
            cx.stop_propagation();
            self.restore_focus(window, cx);
        }
    }

    fn press_button(
        &mut self,
        id: &SharedString,
        button: ToastButton,
        source: ChangeSource,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<Task<Result<(), String>>>, String> {
        let index = button.index();
        let item = self
            .items
            .iter_mut()
            .find(|item| {
                item.visible
                    && item.exit.is_none()
                    && item.buttons[index].task.is_none()
                    && &item.id == id
            })
            .ok_or("Toast button is unavailable")?;
        let (handler, href, dismiss, reason) = match button {
            ToastButton::Action => {
                let action = item.toast.action.as_ref();
                (
                    item.action_props
                        .on_action
                        .clone()
                        .or_else(|| action.and_then(|action| action.on_action.clone())),
                    action.and_then(|action| action.href.clone()),
                    item.action_props
                        .dismiss
                        .or(action.and_then(|action| action.dismiss))
                        .unwrap_or(true),
                    ToastDismissReason::Action,
                )
            }
            ToastButton::Close => (
                item.close_action.clone().or_else(|| {
                    item.toast
                        .cancel
                        .as_ref()
                        .and_then(|cancel| cancel.on_cancel.clone())
                }),
                None,
                true,
                ToastDismissReason::ClosePress,
            ),
        };
        item.buttons[index].error = None;
        let outcome = handler.map_or(ActionOutcome::Done, |handler| {
            handler.run(event.clone(), ToastActionDetails { source }, window, cx)
        });
        if let Some(href) = href.filter(|_| !matches!(outcome, ActionOutcome::Canceled)) {
            cx.open_url(&href);
        }
        let task = match outcome {
            ActionOutcome::Canceled => {
                cx.notify();
                return Err("Toast action was cancelled".into());
            }
            ActionOutcome::Done => {
                if dismiss {
                    self.close_from_button(id, reason, source, event, window, cx);
                }
                cx.notify();
                return Ok(None);
            }
            ActionOutcome::Pending(task) => task,
        };
        let id = id.clone();
        let order = item.toast.order;
        #[cfg(debug_assertions)]
        let log = {
            let region_id = cx.entity_id().to_string();
            let debug = self.options.debug;
            move |key, value: serde_json::Value| {
                let write = crate::kernel::dev::events::Write {
                    component: "toast",
                    id: &region_id,
                    key,
                    reason: match button {
                        ToastButton::Action => crate::kernel::ChangeReason::Action,
                        ToastButton::Close => crate::kernel::ChangeReason::ClosePress,
                    },
                    source,
                };
                write.trace(debug, &value);
                write.change(value, false, false);
            }
        };
        #[cfg(debug_assertions)]
        log("pending", true.into());
        let timer = cx
            .background_executor()
            .timer(crate::kernel::PENDING_ANNOUNCE_DELAY);
        item.buttons[index].announcement = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ =
                this.update(cx, |this, cx| {
                    if let Some(item) = this.items.iter_mut().find(|item| {
                        item.toast.order == order && item.buttons[index].task.is_some()
                    }) {
                        item.buttons[index].announced = true;
                        cx.notify();
                    }
                });
        }));
        let (send, receive) = futures_channel::oneshot::channel();
        item.buttons[index].task = Some(cx.spawn_in(window, async move |this, cx| {
            let outcome = task.await;
            let response = outcome.as_ref().map(|_| ()).map_err(ToString::to_string);
            #[cfg(debug_assertions)]
            {
                log("pending", false.into());
                if let Err(error) = &outcome {
                    log("error", error.as_str().into());
                }
            }
            let applied = this.update_in(cx, |this, window, cx| {
                if let Some(item) = this
                    .items
                    .iter_mut()
                    .find(|item| item.toast.order == order && !item.dismissed)
                {
                    let succeeded = outcome.is_ok();
                    item.buttons[index] = ToastButtonRun {
                        error: outcome.err(),
                        ..Default::default()
                    };
                    if succeeded && dismiss {
                        this.close_from_button(&id, reason, source, event, window, cx);
                    }
                    this.sync_timers(cx);
                    cx.notify();
                }
            });
            let _ = send.send(applied.map_err(|err| err.to_string()).and(response));
        }));
        self.sync_timers(cx);
        cx.notify();
        Ok((source == ChangeSource::Agent).then(|| {
            cx.spawn(async move |_, _| {
                receive
                    .await
                    .map_err(|_| "Toast action was cancelled".to_owned())?
            })
        }))
    }

    fn close_from_button(
        &mut self,
        id: &str,
        reason: ToastDismissReason,
        source: ChangeSource,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.close_with_source(id, reason, event, source, Some(window), cx) {
            cx.emit(ToastButtonDismissed {
                dismissal: ToastDismissed {
                    id: id.to_owned().into(),
                    reason,
                },
                source,
            });
        }
    }

    fn watch_region_mount(&mut self, window: &Window, cx: &Context<Self>) {
        let entity = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = entity.update(cx, |this, cx| {
                if !this.mounted {
                    return;
                }
                if this.focus.is_rendered(window) {
                    this.watch_region_mount(window, cx);
                } else {
                    this.mounted = false;
                    this.announcements = None;
                    this.attachment = None;
                    this.cancel_swipe(cx);
                    this.hovered = false;
                    this.focused = false;
                    this.sync_timers(cx);
                }
            });
        });
    }
}

impl Render for ToastRegion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The registry keeps its entry. The hosted renderer follows placement
        // notifications even while an app-provided region owns the queue.
        if self.superseded() {
            return div();
        }
        if !self.mounted {
            self.mounted = true;
            self.attachment =
                Some(toaster_internals(self.toaster()).attach_region(self.options.placed));
            self.refresh(Some(window), cx);
            self.watch_region_mount(window, cx);
        }
        let listener = cx.weak_entity();
        let parts = ToastRegionParts::snapshot(self, cx);
        let content = if let Some(renderer) = &self.renderer {
            (renderer.0)(&parts, window, cx)
        } else {
            parts.default_content()
        };
        div()
            .relative()
            .child(if parts.state().toasts.is_empty() {
                content
            } else {
                deferred(content)
                    .with_priority(usize::MAX)
                    .into_any_element()
            })
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        let moving = listener.clone();
                        window.on_mouse_event(
                            move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                                if phase.capture() && !window.last_input_was_touch() {
                                    let _ = moving.update(cx, |view, cx| {
                                        view.pointer = event.position;
                                        let hovered = view
                                            .region_bounds
                                            .get()
                                            .is_some_and(|bounds| bounds.contains(&event.position));
                                        if view.hovered != hovered {
                                            view.hovered = hovered;
                                            view.sync_timers(cx);
                                            cx.notify();
                                        }
                                    });
                                }
                            },
                        );
                        let touch = listener.clone();
                        window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                            if phase.capture() && event.phase != TouchPhase::Started {
                                let _ = touch.update(cx, |view, cx| {
                                    if view.swipe.as_ref().is_some_and(|swipe| {
                                        matches!(swipe.input, ToastSwipeInput::Touch(_))
                                            && swipe.origin == event.start_position
                                    }) {
                                        match event.phase {
                                            TouchPhase::Moved => {
                                                view.move_swipe(event.position, cx)
                                            }
                                            TouchPhase::Ended => view.end_swipe(
                                                event.position,
                                                InputEvent::TouchDrag(event.clone()),
                                                window,
                                                cx,
                                            ),
                                            TouchPhase::Cancelled => view.cancel_swipe(cx),
                                            TouchPhase::Started => {}
                                        }
                                    }
                                });
                            }
                        });
                        let presses = listener.clone();
                        window.on_mouse_event(
                            move |event: &gpui::MouseDownEvent, phase, window, cx| {
                                if phase.capture()
                                    && event.button == gpui::MouseButton::Left
                                    && !window.last_input_was_touch()
                                {
                                    let _ = presses.update(cx, |this, cx| {
                                        if this
                                            .swipe
                                            .as_ref()
                                            .is_some_and(|swipe| swipe.mouse.is_some())
                                        {
                                            this.cancel_swipe(cx);
                                        }
                                    });
                                }
                            },
                        );
                        DragBinding::listen_for_swipe(window, move |cx| {
                            listener.upgrade()?.read(cx).swipe.as_ref()?.mouse.clone()
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
    }
}
