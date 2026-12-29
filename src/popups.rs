//! Popup foundations from upstream `packages/core/src/foundation/popups/create-popup.ts`.
//!
//! Create a controller with `create_popup(POPOVER_PRESET, None, None)`,
//! then compose the trigger and content around the app's own elements.
//! Native focus handles stand in for DOM selectors. The platform layer
//! dispatches dismissals and deferred placement replaces a DOM portal.
//!
//! ```no_run
//! use gpui::{App, Window, div, prelude::*, rgb};
//! use gpui_ui_sdk::popups::*;
//!
//! fn invite(window: &mut Window, cx: &mut App) -> impl IntoElement {
//!     let state = window.use_keyed_state("invite-popup", cx, |_, cx| {
//!         let popup: PopupController = create_popup(POPOVER_PRESET, None, None);
//!         (popup, cx.focus_handle().tab_stop(true), cx.focus_handle())
//!     });
//!     let (popup, trigger, panel) = state.read(cx).clone();
//!     let button = popup_trigger(
//!         &popup, "invite".into(), trigger, None,
//!         PopupTriggerProps { label: Some("Invite".into()), ..Default::default() },
//!         window, cx, |_| div().child("Invite"),
//!     );
//!     let close = popup.clone();
//!     let content = popup_content(
//!         &popup, panel, PopupContentProps::default(), window, cx,
//!         move |_| {
//!             let done = div().id("done").aria_label("Done").child("Done");
//!             div().p_3().bg(rgb(0xffffff)).text_color(rgb(0x141414))
//!                 .child("Anyone with the link can join.")
//!                 .child(popup_close(&close, "done", None, done))
//!         },
//!     );
//!     div().child(button).children(content)
//! }
//! ```

use crate::kernel::{
    Cause, ChangeDetails, ChangeReason, ChangeSource, DismissAttemptDetails, EventDetails,
    InputEvent, dispatch,
};
use crate::platform::{Anchor, LayerDismissReason, Side};
use futures_channel::oneshot;
use gpui::{Bounds, FocusHandle, Pixels, Window};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) mod dismissal;
mod presets;
mod sheet;
pub(crate) use sheet::bind_surface as bind_sheet_surface;
mod slots;
pub(crate) use slots::{
    TriggerInteraction, dialog_surface, popup_content_with_focus, popup_content_with_options,
    popup_trigger_with_options,
};
mod warm;

pub use presets::*;
pub use slots::*;

/// Whether a popup excludes input or contains focus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Modal {
    /// Interaction and focus can leave the popup.
    #[default]
    None,
    /// Prevent pointer interaction underneath and trap focus.
    Full,
    /// Prevent pointer interaction underneath.
    Pointer,
    /// Trap keyboard focus.
    TrapFocus,
}

/// Modality for dialog surfaces that do not support pointer-only capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogModal {
    /// Allow interaction outside the panel.
    None,
    /// Block outside interaction and contain keyboard focus.
    Full,
    /// Only contain keyboard focus.
    TrapFocus,
}

impl From<DialogModal> for Modal {
    fn from(mode: DialogModal) -> Self {
        match mode {
            DialogModal::None => Self::None,
            DialogModal::Full => Self::Full,
            DialogModal::TrapFocus => Self::TrapFocus,
        }
    }
}

/// How a popup presents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    /// Positioned against an anchor.
    #[default]
    Popover,
    /// A dialog independent of the anchor.
    Dialog,
    /// A sheet against a window edge.
    Sheet,
    /// Choose a sheet for a narrow touch viewport. State reports the resolved presentation.
    Auto,
}

/// Driver for a drawer gesture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawerDriver {
    /// Choose the driver appropriate to the pointer.
    #[default]
    #[doc(alias = "auto")]
    Auto,
    /// Track pointer movement.
    #[doc(alias = "pointer")]
    Pointer,
    /// Track scroll snap points.
    #[doc(alias = "scroll-snap")]
    ScrollSnap,
}

/// Physical or logical edge where a drawer opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerSide {
    /// Bottom edge.
    #[doc(alias = "bottom")]
    Bottom,
    /// Block end.
    #[doc(alias = "end")]
    End,
    /// Inline end.
    #[doc(alias = "inline-end")]
    InlineEnd,
    /// Inline start.
    #[doc(alias = "inline-start")]
    InlineStart,
    /// Left edge.
    #[doc(alias = "left")]
    Left,
    /// Right edge.
    #[doc(alias = "right")]
    Right,
    /// Block start.
    #[doc(alias = "start")]
    Start,
    /// Top edge.
    #[doc(alias = "top")]
    Top,
}

/// Per-property keyframes, represented as text as GPUI has no CSS animator.
pub type DrawerKeyframes = std::collections::BTreeMap<String, Vec<String>>;

/// Whether automatic presentation uses a sheet for these viewport conditions.
#[must_use]
#[doc(alias = "matchesSheet")]
pub fn matches_sheet(viewport_width: gpui::Pixels, coarse_pointer: bool) -> bool {
    coarse_pointer && viewport_width <= gpui::px(640.)
}

/// Popup fields embedded in a primitive's state.
#[derive(Clone, Debug)]
pub struct PopupState<P = ()> {
    /// Whether the popup is open.
    pub open: bool,
    /// Whether the popup is mounted.
    pub mounted: bool,
    /// The active trigger's ID.
    pub trigger: Option<gpui::SharedString>,
    /// The active trigger's payload.
    pub payload: Option<P>,
    /// Whether a title is registered, or unknown before mounting.
    pub titled: Option<bool>,
    /// Whether content has a bound accessible name.
    pub named: Option<bool>,
    /// Whether a description is bound.
    pub described: bool,
    /// Effective modality.
    pub modal: Modal,
    /// Current presentation.
    pub presentation: Presentation,
}

/// Initializes a popup's shared state. A controlled value takes precedence.
#[must_use]
#[doc(alias = "popupState")]
pub fn popup_state<P>(open: Option<bool>, default_open: Option<bool>) -> PopupState<P> {
    let open = open.or(default_open).unwrap_or(false);
    PopupState {
        open,
        mounted: open,
        trigger: None,
        payload: None,
        titled: None,
        named: None,
        described: false,
        modal: Modal::None,
        presentation: Presentation::Popover,
    }
}

// Keep both directions of each component's reason conversion in sync.
macro_rules! popup_reasons {
    ($name:ident, $($variant:ident),+ $(,)?) => {
        impl From<ChangeReason> for $name {
            fn from(reason: ChangeReason) -> Self {
                match reason {
                    $(ChangeReason::$variant => Self::$variant,)+
                    _ => Self::Imperative,
                }
            }
        }

        impl From<$name> for ChangeReason {
            fn from(reason: $name) -> Self {
                match reason {
                    $($name::$variant => Self::$variant,)+
                }
            }
        }
    };
}
pub(crate) use popup_reasons;

/// Metadata for a controller change.
#[derive(Clone, Debug)]
pub struct PopupChangeOptions<Reason = ChangeReason> {
    /// Why the popup changes.
    pub reason: Option<Reason>,
    /// The input event that caused the change.
    pub event: Option<InputEvent>,
}

impl<Reason> Default for PopupChangeOptions<Reason> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
        }
    }
}

impl<Reason: Into<ChangeReason>> PopupChangeOptions<Reason> {
    pub(crate) fn into_shared(self) -> PopupChangeOptions {
        PopupChangeOptions {
            reason: self.reason.map(Into::into),
            event: self.event,
        }
    }
}

/// Options for opening a popup.
#[derive(Debug)]
pub struct PopupOpenOptions<P = (), Reason = ChangeReason> {
    /// Why the popup opens.
    pub reason: Option<Reason>,
    /// The input event opening the popup.
    pub event: Option<InputEvent>,
    /// The payload made available to the content.
    pub payload: Option<P>,
    /// Alternate position anchor.
    pub anchor: Option<Anchor>,
    /// Sending on this channel requests closure.
    pub signal: Option<oneshot::Receiver<()>>,
}

impl<P, Reason> Default for PopupOpenOptions<P, Reason> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
            payload: None,
            anchor: None,
            signal: None,
        }
    }
}

/// A controller can resolve when the component disappears even without a close request.
/// The unmount outcome is unavailable as an input to the component's close method.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PopupResultReason<T> {
    /// The component reported a reason from its own vocabulary.
    Closed(T),
    /// The component left the window before reporting a result.
    Unmount,
}

impl<T: Into<ChangeReason>> From<PopupResultReason<T>> for ChangeReason {
    fn from(reason: PopupResultReason<T>) -> Self {
        match reason {
            PopupResultReason::Closed(reason) => reason.into(),
            PopupResultReason::Unmount => Self::Unmount,
        }
    }
}

/// How a popup closed and any result reported by it.
#[derive(Clone, Debug)]
pub struct PopupResult<R = String, Reason = ChangeReason> {
    /// Why the popup closed.
    pub reason: Reason,
    /// Input source that closed the popup.
    pub source: ChangeSource,
    /// Value reported by the close action.
    #[doc(alias = "returnValue")]
    pub return_value: Option<R>,
}

/// Options that can change while a popup is mounted.
#[derive(Clone)]
pub struct PopupOptions<P = (), R = String> {
    /// The owner's value for a controlled popup.
    pub open: Option<bool>,
    /// Override the preset's modality.
    pub modal: Option<Modal>,
    /// Override how the popup presents.
    pub presentation: Option<Presentation>,
    /// Detents for sheet presentation. An empty list uses the content extent.
    pub sheet_snap_points: Vec<crate::motion::SnapPoint>,
    /// Whether a press popup also opens by hovering.
    pub open_on_hover: bool,
    /// Override the delay before hover opening.
    pub delay: Option<std::time::Duration>,
    /// Override the delay before hover closure.
    pub close_delay: Option<std::time::Duration>,
    /// Keep the closing surface mounted for this exit animation duration.
    pub exit_duration: std::time::Duration,
    /// Suppress hover and focus opening. Disable a press on the individual trigger.
    pub disabled: bool,
    /// Whether dismissal gestures, focus leaving, or window deactivation can close the popup.
    pub dismissible: Option<bool>,
    /// Reports a proposed open state and can cancel the proposal.
    pub on_open_change: Option<Rc<OnOpenChange<R>>>,
    /// Reports a payload proposal and can cancel it.
    pub on_payload_change: Option<Rc<OnPayloadChange<P>>>,
    /// Reports a state once mounted or closed.
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Reports a refused dismissal gesture.
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DismissAttemptDetails)>>,
}

impl<P, R: 'static> PopupOptions<P, R> {
    /// Installs an open-change callback with the popup's custom `rules.details`.
    ///
    /// Replaces any previous open-change callback. Each proposal computes fresh
    /// details and borrows the original change so cancellation reaches the controller.
    #[must_use]
    pub fn on_open_change_with_details<Extra>(
        mut self,
        details: impl Fn() -> Extra + 'static,
        on_open_change: impl Fn(bool, &mut PopupOpenChangeDetails<'_, R, ChangeReason, Extra>) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(move |open, base| {
            on_open_change(
                open,
                &mut PopupOpenChangeDetails {
                    return_value: base.return_value,
                    extra: details(),
                    change: &mut *base.change,
                },
            );
        }));
        self
    }
}

/// A proposed popup change, including any result supplied by the close request.
#[derive(Debug)]
pub struct PopupOpenChangeDetails<'a, R = String, Reason = ChangeReason, Extra = ()> {
    /// The value reported by this close request.
    #[doc(alias = "returnValue")]
    pub return_value: Option<&'a R>,
    /// Custom fields supplied by [`PopupOptions::on_open_change_with_details`].
    /// Rust collects these in a typed value because structs have fixed fields.
    pub extra: Extra,
    change: &'a mut ChangeDetails<Reason, InputEvent>,
}

impl<'a, R, Reason> PopupOpenChangeDetails<'a, R, Reason> {
    pub(crate) fn new(
        change: &'a mut ChangeDetails<Reason, InputEvent>,
        return_value: Option<&'a R>,
    ) -> Self {
        Self {
            return_value,
            extra: (),
            change,
        }
    }
}

impl<R, Reason, Extra> std::ops::Deref for PopupOpenChangeDetails<'_, R, Reason, Extra> {
    type Target = ChangeDetails<Reason, InputEvent>;

    fn deref(&self) -> &Self::Target {
        self.change
    }
}

impl<R, Reason, Extra> std::ops::DerefMut for PopupOpenChangeDetails<'_, R, Reason, Extra> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.change
    }
}

/// Cancelable popup open-change callback.
pub type OnOpenChange<R = String> = dyn Fn(bool, &mut PopupOpenChangeDetails<'_, R>);

/// Cancelable payload-change callback.
pub type OnPayloadChange<P> = dyn Fn(Option<&P>, &mut ChangeDetails<ChangeReason, InputEvent>);

impl<P, R> Default for PopupOptions<P, R> {
    fn default() -> Self {
        Self {
            open: None,
            modal: None,
            presentation: None,
            sheet_snap_points: Vec::new(),
            open_on_hover: false,
            delay: None,
            close_delay: None,
            exit_duration: std::time::Duration::ZERO,
            disabled: false,
            dismissible: None,
            on_open_change: None,
            on_payload_change: None,
            on_open_change_complete: None,
            on_dismiss_attempt: None,
        }
    }
}

impl<P, R> std::fmt::Debug for PopupOptions<P, R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PopupOptions")
            .field("open", &self.open)
            .field("modal", &self.modal)
            .field("presentation", &self.presentation)
            .field("disabled", &self.disabled)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}

type Waiter<R> = oneshot::Sender<PopupResult<R>>;

type AcceptChange = dyn Fn(bool, &PopupChangeOptions) -> bool;
type AppliedChange = dyn Fn(bool, &mut Window, &mut gpui::App);

// Component rules run outside the popup borrow so a callback can inspect its controller.
pub(crate) struct PopupRules {
    pub enter_duration: std::time::Duration,
    pub accept: Option<Rc<AcceptChange>>,
    pub changed: Rc<AppliedChange>,
    pub child_active: Rc<dyn Fn() -> bool>,
}

// Keep a copy of the route back through popups. A parent may close and
// release its content while the child is still active.
#[derive(Default)]
struct ReturnRoutes(Vec<std::rc::Weak<ReturnRoute>>);
impl gpui::Global for ReturnRoutes {}

struct ReturnRoute {
    trigger: Option<FocusHandle>,
    panel: FocusHandle,
    targets: Vec<FocusHandle>,
}

// A handle can still be registered while its popup is leaving. Returning
// focus to that subtree would strand it when the panel unmounts.
pub(crate) fn first_return_target(
    candidates: impl IntoIterator<Item = FocusHandle>,
    panel: Option<&FocusHandle>,
    window: &Window,
) -> Option<FocusHandle> {
    candidates.into_iter().find(|candidate| {
        candidate.is_rendered(window)
            && !panel.is_some_and(|panel| panel.contains(candidate, window))
    })
}

fn containing_route(
    origin: &FocusHandle,
    window: &Window,
    cx: &gpui::App,
) -> Option<Rc<ReturnRoute>> {
    cx.try_global::<ReturnRoutes>()?
        .0
        .iter()
        .rev()
        .filter_map(std::rc::Weak::upgrade)
        .find(|route| route.panel.contains(origin, window))
}

pub(crate) fn popup_opener(
    origin: &FocusHandle,
    window: &Window,
    cx: &gpui::App,
) -> Option<Vec<gpui::WeakFocusHandle>> {
    let route = cx
        .try_global::<ReturnRoutes>()?
        .0
        .iter()
        .rev()
        .filter_map(std::rc::Weak::upgrade)
        .find(|route| {
            route.panel.contains(origin, window)
                || route
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.contains(origin, window))
        })?;
    Some(
        route
            .targets
            .iter()
            .chain(&route.trigger)
            .map(FocusHandle::downgrade)
            .collect(),
    )
}

fn return_path(
    window: &mut Window,
    cx: &mut gpui::App,
    origin: Option<FocusHandle>,
) -> Vec<FocusHandle> {
    let Some(origin) = origin else {
        return Vec::new();
    };
    let mut path = vec![origin.clone()];
    if let Some(parent) = containing_route(&origin, window, cx) {
        path.extend(
            parent
                .targets
                .iter()
                .filter(|handle| **handle != origin)
                .cloned(),
        );
    } else if origin.is_focused(window) && origin.is_rendered(window) {
        // GPUI exposes tab traversal but no iterator. Snapshot the adjacent
        // stops within this dispatch, before the page can remove the opener.
        window.focus_next(cx);
        if let Some(next) = window.focused(cx).filter(|next| *next != origin) {
            path.push(next);
        }
        origin.focus(window, cx);
        window.focus_prev(cx);
        if let Some(prev) = window.focused(cx).filter(|prev| !path.contains(prev)) {
            path.push(prev);
        }
        origin.focus(window, cx);
    }
    path
}

// Outside presses close a popover on down, but the page has until release
// to focus the control under the pointer. The owner may acknowledge a
// controlled close on either side of that release.
struct OutsidePress {
    button: gpui::MouseButton,
    restore: Option<(FocusHandle, ReturnRoute)>,
    _fallback: gpui::Task<()>,
}

#[cfg(debug_assertions)]
#[derive(Clone)]
struct PopupDiagnostic {
    component: &'static str,
    id: gpui::SharedString,
    debug: bool,
    standalone: bool,
}

struct Popup<P, R> {
    #[cfg(debug_assertions)]
    diagnostic: PopupDiagnostic,
    #[cfg(debug_assertions)]
    open_warning: Option<gpui::Task<()>>,
    #[cfg(debug_assertions)]
    control: crate::kernel::dev::Control,
    open_observer: Option<gpui::EntityId>,
    drawer: Option<Rc<crate::drawer::Model>>,
    rules: Option<Rc<PopupRules>>,
    state: PopupState<P>,
    options: PopupOptions<P, R>,
    enter_duration: std::time::Duration,
    pending_enter: Option<std::time::Duration>,
    pending_change: Option<PopupResult<R>>,
    outside_press: Option<OutsidePress>,
    preset: PopupPreset,
    anchor: Option<Anchor>,
    open_anchor: Option<Anchor>,
    geometry: Option<crate::platform::PopupGeometry>,
    arrow_anchor: Option<(Bounds<Pixels>, Pixels)>,
    arrow: Option<Rc<crate::kernel::PartHandle>>,
    title: Option<gpui::SharedString>,
    description: Option<gpui::SharedString>,
    trigger_label: Option<gpui::SharedString>,
    triggers: Vec<std::rc::Weak<slots::TriggerTarget>>,
    opener: Option<FocusHandle>,
    return_path: Vec<FocusHandle>,
    route: Option<Rc<ReturnRoute>>,
    trigger_focus: Option<FocusHandle>,
    pressed_trigger: Option<FocusHandle>,
    waiters: Vec<Waiter<R>>,
    abort: Vec<gpui::Task<()>>,
    next_hover: Option<gpui::Task<()>>,
    next_focus: Option<gpui::Task<()>>,
    exit: Option<gpui::Task<()>>,
    content_focus: Option<FocusHandle>,
    content_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    restore_preview_focus: bool,
    content_blur_held: bool,
    initial_focus_pending: Option<ChangeSource>,
    opening_reason: ChangeReason,
    pointer_modality: bool,
    last_pointer: Option<gpui::Point<Pixels>>,
    closing_reason: Option<ChangeReason>,
    session: u64,
    instant: bool,
    tooltip_interaction: TriggerInteraction,
    final_focus: PopupFocusTarget,
    mounts: usize,
    root_owned: bool,
}

impl<P, R> Drop for Popup<P, R> {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        if self.diagnostic.standalone {
            crate::kernel::dev::events::instance(
                self.diagnostic.component,
                &self.diagnostic.id,
                "destroy",
                if self.options.open.is_some() {
                    &["open"]
                } else {
                    &[]
                },
            );
        }
        for waiter in self.waiters.drain(..) {
            let _ = waiter.send(result(ChangeReason::Unmount, None, None));
        }
    }
}

fn result<R>(
    reason: ChangeReason,
    event: Option<&InputEvent>,
    return_value: Option<R>,
) -> PopupResult<R> {
    let source = reason.source(event.map(InputEvent::source), Cause::default());
    PopupResult {
        reason,
        source,
        return_value,
    }
}

impl<P, R> Popup<P, R> {
    fn unbind_labels(&mut self) {
        self.title = None;
        self.description = None;
        // Keep the unknown state until the panel has actually been built.
        self.state.named = self.state.named.map(|_| false);
        self.state.titled = self.state.titled.map(|_| false);
        self.state.described = false;
    }

    fn bind_labels(&mut self, named: bool, described: bool) {
        self.state.named = Some(named);
        self.state.titled = Some(self.title.is_some());
        self.state.described = described;
    }
}

pub(crate) struct PopupLease<P, R> {
    owner: std::rc::Weak<RefCell<Popup<P, R>>>,
    keeps_alive: bool,
}

impl<P, R> std::fmt::Debug for PopupLease<P, R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PopupLease").finish_non_exhaustive()
    }
}

impl<P, R> Drop for PopupLease<P, R> {
    fn drop(&mut self) {
        if self.keeps_alive
            && let Some(popup) = self.owner.upgrade()
        {
            let mut popup = popup.borrow_mut();
            popup.mounts -= 1;
            if popup.mounts == 0 {
                if let Some(sheet) = &popup.drawer {
                    sheet.detach();
                }
                if popup.drawer.is_some() || popup.root_owned {
                    popup.options = PopupOptions::default();
                    #[cfg(debug_assertions)]
                    {
                        popup.control = Default::default();
                    }
                    popup.rules = None;
                    popup.state = popup_state(None, None);
                    popup.geometry = None;
                    popup.arrow_anchor = None;
                    popup.trigger_label = None;
                    if popup.drawer.is_some() {
                        popup.triggers.clear();
                    }
                    popup.anchor = None;
                    popup.opener = None;
                    popup.return_path.clear();
                }
                popup.unbind_labels();
                popup.exit.take();
                popup.pending_change.take();
                #[cfg(debug_assertions)]
                popup.open_warning.take();
                popup.outside_press.take();
                popup.pending_enter = None;
                popup.initial_focus_pending = None;
                popup.content_bounds.set(None);
                popup.open_anchor = None;
                popup.state.open = false;
                popup.state.mounted = false;
                popup.route = None;
                popup.trigger_focus = None;
                popup.pressed_trigger = None;
                popup.content_focus = None;
                popup.abort.clear();
                popup.next_hover.take();
                popup.next_focus.take();
                for waiter in popup.waiters.drain(..) {
                    let _ = waiter.send(result(ChangeReason::Unmount, None, None));
                }
            }
        }
    }
}

/// Imperative access to a popup.
pub struct PopupController<P = (), R = String>(Rc<RefCell<Popup<P, R>>>);

impl<P, R> PopupController<P, R> {
    // A composite trigger can own its press handlers while still counting
    // as inside the popup for dismissal.
    pub(crate) fn set_trigger_anchor(&self, anchor: Anchor) {
        self.0.borrow_mut().anchor = Some(anchor);
    }

    pub(crate) fn detached(&self) -> bool {
        let popup = self.0.borrow();
        (popup.drawer.is_some() || popup.root_owned) && popup.mounts == 0
    }

    pub(crate) fn with_root_owner(self) -> Self {
        self.0.borrow_mut().root_owned = true;
        self
    }

    pub(crate) fn drawer(&self) -> Option<Rc<crate::drawer::Model>> {
        self.0.borrow().drawer.clone()
    }

    pub(crate) fn attach_drawer(&self, model: Rc<crate::drawer::Model>) {
        self.0.borrow_mut().drawer = Some(model);
    }

    pub(crate) fn sync_drawer_modal(&self) {
        let mut popup = self.0.borrow_mut();
        if let Some(sheet) = &popup.drawer {
            popup.state.modal = sheet.modal();
        }
    }
}

impl<P, R> Clone for PopupController<P, R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<P, R> std::fmt::Debug for PopupController<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupController").finish_non_exhaustive()
    }
}

/// Creates the popup behavior for a preset.
#[must_use]
#[doc(alias = "createPopup")]
pub fn create_popup<P, R>(
    preset: PopupPreset,
    open: Option<bool>,
    default_open: Option<bool>,
) -> PopupController<P, R> {
    create_popup_for(
        preset,
        open,
        default_open,
        #[cfg(debug_assertions)]
        None,
    )
}

// An embedded popup writes to its owner's timeline. The owner reports its
// own lifetime and full set of controlled keys.
pub(crate) fn create_popup_for<P, R>(
    preset: PopupPreset,
    open: Option<bool>,
    default_open: Option<bool>,
    #[cfg(debug_assertions)] owner: Option<(&'static str, gpui::SharedString, bool)>,
) -> PopupController<P, R> {
    let mut state = popup_state(open, default_open);
    state.modal = preset.modal.unwrap_or_default();
    state.presentation = if preset.behavior == PopupBehavior::Dialog && preset.presentation {
        Presentation::Dialog
    } else {
        Presentation::Popover
    };
    #[cfg(debug_assertions)]
    let diagnostic = if let Some((component, id, debug)) = owner {
        PopupDiagnostic {
            component,
            id,
            debug,
            standalone: false,
        }
    } else {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
        let component = match preset.behavior {
            PopupBehavior::Popover => "popover",
            PopupBehavior::Dialog => "dialog",
            PopupBehavior::HoverCard => "hover-card",
            PopupBehavior::Tooltip => "tooltip",
        };
        let id = format!(
            "{component}-{}",
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        crate::kernel::dev::events::instance(
            component,
            &id,
            "create",
            if open.is_some() { &["open"] } else { &[] },
        );
        PopupDiagnostic {
            component,
            id: id.into(),
            debug: false,
            standalone: true,
        }
    };
    #[cfg(debug_assertions)]
    let mut control = crate::kernel::dev::Control::default();
    #[cfg(debug_assertions)]
    if diagnostic.standalone
        && (open.is_some() || default_open.is_some())
        && let Some(message) = control.update("open", open.is_some(), default_open.is_some())
    {
        crate::kernel::warn(message, Some((diagnostic.component, Some(&diagnostic.id))));
    }
    PopupController(Rc::new(RefCell::new(Popup {
        #[cfg(debug_assertions)]
        control,
        #[cfg(debug_assertions)]
        diagnostic,
        #[cfg(debug_assertions)]
        open_warning: None,
        open_observer: None,
        drawer: None,
        rules: None,
        initial_focus_pending: (state.open && preset.behavior == PopupBehavior::Dialog)
            .then_some(ChangeSource::Programmatic),
        opening_reason: ChangeReason::Imperative,
        pointer_modality: false,
        last_pointer: None,
        closing_reason: None,
        session: 0,
        instant: false,
        tooltip_interaction: TriggerInteraction::default(),
        state,
        options: PopupOptions {
            open,
            ..PopupOptions::default()
        },
        enter_duration: std::time::Duration::ZERO,
        pending_enter: None,
        pending_change: None,
        outside_press: None,
        preset,
        anchor: None,
        open_anchor: None,
        geometry: None,
        arrow_anchor: None,
        arrow: None,
        title: None,
        description: None,
        trigger_label: None,
        triggers: Vec::new(),
        opener: None,
        return_path: Vec::new(),
        route: None,
        trigger_focus: None,
        pressed_trigger: None,
        waiters: Vec::new(),
        abort: Vec::new(),
        next_hover: None,
        next_focus: None,
        exit: None,
        content_focus: None,
        content_bounds: Rc::default(),
        restore_preview_focus: false,
        content_blur_held: false,
        final_focus: PopupFocusTarget::Trigger,
        mounts: 0,
        root_owned: false,
    })))
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> PopupController<P, R> {
    pub(crate) fn restore_on_unmount(&self, window: &mut Window, cx: &mut gpui::App) {
        let popup = self.0.borrow();
        if matches!(popup.final_focus, PopupFocusTarget::None) {
            return;
        }
        let panel = popup.content_focus.clone();
        let mut targets = popup.return_path.clone();
        if let PopupFocusTarget::Handle(handle) = &popup.final_focus {
            targets.insert(0, handle.clone());
        }
        let focused = window.focused(cx);
        if focused
            .as_ref()
            .is_some_and(|focus| focus.is_rendered(window))
            && popup
                .content_focus
                .as_ref()
                .is_none_or(|panel| !panel.contains_focused(window, cx))
        {
            return;
        }
        window.on_next_frame(move |window, cx| {
            if window
                .focused(cx)
                .is_some_and(|active| active.is_rendered(window))
            {
                return;
            }
            if let Some(handle) = first_return_target(targets, panel.as_ref(), window) {
                handle.focus(window, cx);
            } else {
                window.blur(cx);
            }
        });
    }

    fn bind_return_route(&self, focus: &FocusHandle, cx: &mut gpui::App) {
        let mut popup = self.0.borrow_mut();
        if popup
            .route
            .as_ref()
            .is_some_and(|route| route.panel == *focus && route.trigger == popup.trigger_focus)
        {
            return;
        }
        let route = Rc::new(ReturnRoute {
            trigger: popup.trigger_focus.clone(),
            panel: focus.clone(),
            targets: popup.return_path.clone(),
        });
        let routes = cx.default_global::<ReturnRoutes>();
        routes.0.retain(|route| route.strong_count() > 0);
        routes.0.push(Rc::downgrade(&route));
        popup.route = Some(route);
    }

    pub(crate) fn set_dialog_preset(&self, preset: PopupPreset) {
        self.0.borrow_mut().preset = preset;
    }

    #[cfg(debug_assertions)]
    pub(crate) fn set_owner_debug(&self, debug: bool) {
        self.0.borrow_mut().diagnostic.debug = debug;
    }

    // An embedded popup can also change outside the owner's event handlers.
    // Window refresh repaints it but does not signal observers of the owner.
    pub(crate) fn notify_on_open_change(&self, owner: gpui::EntityId) {
        self.0.borrow_mut().open_observer = Some(owner);
    }

    pub(crate) fn set_enter_duration(&self, duration: std::time::Duration) {
        self.0.borrow_mut().enter_duration = duration;
    }

    pub(crate) fn rules(&self, rules: Rc<PopupRules>) {
        self.0.borrow_mut().rules = Some(rules);
    }

    pub(crate) fn key(&self) -> usize {
        Rc::as_ptr(&self.0) as usize
    }

    pub(crate) fn attached(&self) -> bool {
        self.0.borrow().mounts > 0
    }

    pub(crate) fn close_handler(&self) -> impl Fn(&mut Window, &mut gpui::App) + use<P, R> {
        let owner = Rc::downgrade(&self.0);
        move |window, cx| {
            if let Some(owner) = owner.upgrade() {
                PopupController(owner).close(
                    PopupChangeOptions {
                        reason: Some(ChangeReason::ParentClose),
                        event: None,
                    },
                    None,
                    window,
                    cx,
                );
            }
        }
    }

    pub(crate) fn mount_root(&self) -> PopupLease<P, R> {
        self.0.borrow_mut().mounts += 1;
        PopupLease {
            owner: Rc::downgrade(&self.0),
            keeps_alive: true,
        }
    }

    pub(crate) fn mount(&self) -> PopupLease<P, R> {
        // A Popover may have external triggers that outlive its owner. Only
        // the root keeps its controller attached. A standalone popup instead
        // retains its session as long as any of its parts is still bound.
        if self.0.borrow().root_owned {
            PopupLease {
                owner: Rc::downgrade(&self.0),
                keeps_alive: false,
            }
        } else {
            self.mount_root()
        }
    }

    pub(crate) fn set_tooltip_interaction(&self, interaction: TriggerInteraction) {
        self.0.borrow_mut().tooltip_interaction = interaction;
    }

    pub(crate) fn tooltip_interaction(&self) -> TriggerInteraction {
        self.0.borrow().tooltip_interaction.clone()
    }

    pub(crate) fn instant(&self) -> bool {
        self.0.borrow().instant
    }

    /// Whether the popup is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.0.borrow().state.open
    }

    // A search editor inside the popup can be waiting for a touch click.
    pub(crate) fn hold_content_blur(&self, held: bool) {
        self.0.borrow_mut().content_blur_held = held;
    }

    pub(crate) fn session(&self) -> u64 {
        self.0.borrow().session
    }

    pub(crate) fn geometry(&self) -> Option<crate::platform::PopupGeometry> {
        let popup = self.0.borrow();
        popup.geometry.filter(|_| popup.state.open)
    }

    /// Current state for a primitive that composes a popup.
    #[must_use]
    pub fn state(&self) -> PopupState<P> {
        self.0.borrow().state.clone()
    }

    /// The current payload.
    #[must_use]
    #[doc(alias = "getPayload")]
    pub fn get_payload(&self) -> Option<P> {
        self.0.borrow().state.payload.clone()
    }

    /// Focuses the last active trigger, or the first registered one.
    pub fn focus(&self, window: &mut Window, cx: &mut gpui::App) {
        let popup = self.0.borrow();
        let focus = popup
            .triggers
            .iter()
            .filter_map(|weak| weak.upgrade()?.focus.borrow().clone())
            .filter(|focus| focus.is_rendered(window))
            .min_by_key(|focus| Some(focus) != popup.trigger_focus.as_ref());
        drop(popup);
        if let Some(focus) = focus {
            focus.focus(window, cx);
        }
    }

    // An external controller may still be closed when its root first mounts.
    // Applying a default is not a controlled option update.
    pub(crate) fn initialize_open(
        &self,
        options: PopupOptions<P, R>,
        default_open: bool,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        #[cfg(debug_assertions)]
        self.check_control(options.open, default_open);
        if options.open.is_none() && default_open && !self.is_open() {
            self.reconcile_options(
                PopupOptions {
                    open: Some(true),
                    ..options
                },
                window,
                cx,
            );
        }
    }

    #[cfg(debug_assertions)]
    fn check_control(&self, open: Option<bool>, default_open: bool) {
        let mut popup = self.0.borrow_mut();
        if popup.diagnostic.standalone
            && let Some(message) = popup.control.update("open", open.is_some(), default_open)
        {
            let diagnostic = popup.diagnostic.clone();
            drop(popup);
            crate::kernel::warn(message, Some((diagnostic.component, Some(&diagnostic.id))));
        }
    }

    /// Refreshes live options and reconciles the owner's controlled value.
    pub fn configure(&self, options: PopupOptions<P, R>, window: &mut Window, cx: &mut gpui::App) {
        #[cfg(debug_assertions)]
        self.check_control(options.open, false);
        self.reconcile_options(options, window, cx);
    }

    fn reconcile_options(
        &self,
        options: PopupOptions<P, R>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        self.reconcile_trigger_policy(options.disabled, options.open_on_hover, window);
        let mut popup = self.0.borrow_mut();
        let previous = (popup.state.presentation, popup.state.modal);
        if !popup.state.mounted || popup.options.presentation != options.presentation {
            popup.state.presentation = presentation(popup.preset, options.presentation, window);
        }
        popup.state.modal = effective_modal(options.modal, popup.state.presentation, popup.preset);
        if let Some(sheet) = &popup.drawer {
            popup.state.modal = sheet.modal();
        }
        let presentation_changed = previous != (popup.state.presentation, popup.state.modal);
        let open = options.open;
        #[cfg(debug_assertions)]
        if open != popup.options.open {
            popup.open_warning.take();
        }
        let changed = open.is_some_and(|open| open != popup.state.open);
        let pending = if changed || open.is_none() {
            popup.pending_change.take()
        } else {
            None
        };
        popup.options = options;
        drop(popup);
        if let Some(open) = open.filter(|open| *open != self.is_open()) {
            let outcome = pending.unwrap_or_else(|| result(ChangeReason::Imperative, None, None));
            self.apply(open, outcome, window, cx);
        } else if presentation_changed {
            window.refresh();
        }
    }

    /// Sets the open state and reports whether it changed.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: PopupChangeOptions,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        if self.detached() {
            return false;
        }
        if !open || self.is_open() {
            return self.change(open, options, None, window, cx);
        }
        let previous = self.get_payload();
        let payload_options = PopupChangeOptions {
            reason: Some(ChangeReason::Imperative),
            event: options.event.clone(),
        };
        self.write_payload(None, &payload_options);
        if self.change(true, options, None, window, cx) {
            true
        } else {
            self.restore_payload(previous, &payload_options);
            false
        }
    }

    /// Toggles the popup.
    pub fn toggle(
        &self,
        options: PopupChangeOptions,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }

    /// Closes the popup, optionally reporting a value.
    pub fn close(
        &self,
        options: PopupChangeOptions,
        return_value: Option<R>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        self.change(false, options, return_value, window, cx)
    }

    /// Opens the popup and returns a future for the next close.
    pub fn open(
        &self,
        options: PopupOpenOptions<P>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<R>> + use<P, R> {
        self.open_when(true, options, window, cx)
    }

    // Component controllers narrow both the opening payload reason and the
    // eventual close reason. Unmount is an outcome only, never a close request.
    pub(crate) fn open_typed<PayloadReason: Into<ChangeReason>, Reason: From<ChangeReason>>(
        &self,
        options: PopupOpenOptions<P, PayloadReason>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<R, PopupResultReason<Reason>>> + use<P, R, PayloadReason, Reason>
    {
        let pending = self.open(
            PopupOpenOptions {
                reason: options.reason.map(Into::into),
                payload: options.payload,
                event: options.event,
                anchor: options.anchor,
                signal: options.signal,
            },
            window,
            cx,
        );
        async move {
            let result = pending.await;
            PopupResult {
                reason: match result.reason {
                    ChangeReason::Unmount => PopupResultReason::Unmount,
                    reason => PopupResultReason::Closed(reason.into()),
                },
                return_value: result.return_value,
                source: result.source,
            }
        }
    }

    // A locked editor cannot start a session, but can still await an
    // already open one. Check before writing a payload or calling the host.
    pub(crate) fn open_when(
        &self,
        can_open: bool,
        mut options: PopupOpenOptions<P>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<R>> + use<P, R> {
        let (send, receive) = oneshot::channel();
        let already_aborted = options
            .signal
            .as_mut()
            .is_some_and(|signal| matches!(signal.try_recv(), Ok(Some(()))));
        if self.detached() {
            let _ = send.send(result(ChangeReason::Unmount, None, None));
        } else if !already_aborted && !can_open && !self.is_open() {
            let _ = send.send(result(
                options.reason.unwrap_or(ChangeReason::Imperative),
                options.event.as_ref(),
                None,
            ));
        } else if !already_aborted {
            // The controller supersedes a scheduled pointer entry, even if
            // the app closes the panel before that entry would have fired.
            self.0.borrow_mut().next_hover.take();
            let options_change = PopupChangeOptions {
                reason: options.reason,
                event: options.event,
            };
            let needs_open = !self.is_open();
            let previous = self.get_payload();
            let payload_changed = (needs_open || options.payload.is_some())
                && self.write_payload(options.payload, &options_change);
            if !needs_open || self.accepts(true, &options_change, None) {
                let mut popup = self.0.borrow_mut();
                if !needs_open && popup.opening_reason == ChangeReason::TriggerHover {
                    popup.opening_reason = ChangeReason::Imperative;
                }
                if needs_open || (payload_changed && options.anchor.is_some()) {
                    popup.open_anchor = options.anchor;
                }
                popup.waiters.push(send);
                if let Some(signal) = options.signal {
                    let weak = Rc::downgrade(&self.0);
                    popup.abort.push(window.spawn(cx, async move |cx| {
                        if signal.await.is_ok() {
                            let _ = cx.update(|window, cx| {
                                if let Some(popup) = weak.upgrade() {
                                    PopupController(popup).close(
                                        PopupChangeOptions::default(),
                                        None,
                                        window,
                                        cx,
                                    );
                                }
                            });
                        }
                    }));
                }
                drop(popup);
                if needs_open {
                    let opening = result(
                        options_change.reason.unwrap_or(ChangeReason::Imperative),
                        options_change.event.as_ref(),
                        None,
                    );
                    self.request(true, opening, window, cx);
                }
                window.refresh();
            } else {
                self.restore_payload(previous, &options_change);
                let _ = send.send(result(
                    options_change.reason.unwrap_or(ChangeReason::Imperative),
                    options_change.event.as_ref(),
                    None,
                ));
            }
        }
        async move {
            receive
                .await
                .unwrap_or_else(|_| result(ChangeReason::Imperative, None, None))
        }
    }

    fn wait_for_release(&self, button: gpui::MouseButton, window: &mut Window, cx: &mut gpui::App) {
        let owner = Rc::downgrade(&self.0);
        let executor = cx.background_executor().clone();
        // A release outside the window may never reach GPUI.
        let fallback = window.spawn(cx, async move |cx| {
            executor.timer(std::time::Duration::from_secs(1)).await;
            if let Some(owner) = owner.upgrade() {
                _ = cx.update(|w, cx| PopupController(owner).finish_press(button, w, cx));
            }
        });
        self.0.borrow_mut().outside_press = Some(OutsidePress {
            button,
            restore: None,
            _fallback: fallback,
        });
    }

    fn finish_press(&self, button: gpui::MouseButton, window: &mut Window, cx: &mut gpui::App) {
        let mut popup = self.0.borrow_mut();
        let Some((previous, route)) = popup
            .outside_press
            .take_if(|press| press.button == button)
            .and_then(|press| press.restore)
        else {
            return;
        };
        let session = popup.session;
        let owner = Rc::downgrade(&self.0);
        window.defer(cx, move |w, cx| {
            if owner
                .upgrade()
                .is_some_and(|owner| owner.borrow().session == session)
                && w.focused(cx)
                    .is_none_or(|now| now == previous || !now.is_rendered(w))
                && let Some(target) = first_return_target(route.targets, Some(&route.panel), w)
            {
                target.focus(w, cx);
            }
        });
    }

    // GPUI mouse listeners last one frame. Keep listening on the trigger
    // after the pressed popup has disappeared, including across redraws.
    pub(crate) fn watch_release(&self, window: &mut Window) {
        let popup = self.0.borrow();
        if !popup.state.open && popup.outside_press.is_none() {
            return;
        }
        let owner = Rc::downgrade(&self.0);
        window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, w, cx| {
            if phase.capture()
                && let Some(owner) = owner.upgrade()
            {
                owner.borrow_mut().pressed_trigger = None;
                PopupController(owner).finish_press(event.button, w, cx);
            }
        });
    }

    fn change(
        &self,
        open: bool,
        options: PopupChangeOptions,
        return_value: Option<R>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> bool {
        if self.is_open() == open {
            return false;
        }
        if open && options.reason != Some(ChangeReason::TriggerHover) {
            self.0.borrow_mut().next_hover.take();
        }
        if !open
            && options.reason == Some(ChangeReason::Back)
            && let Some(sheet) = self.drawer()
            && sheet.back(options.event.clone(), window, cx)
        {
            return false;
        }
        if !self.accepts(open, &options, return_value.as_ref()) {
            if !open
                && let Some(sheet) = self.drawer()
                && matches!(
                    options.reason,
                    Some(ChangeReason::Back | ChangeReason::EscapeKey | ChangeReason::OutsidePress)
                )
            {
                sheet.nudge(window, cx);
            }
            // The owner may render feedback about a rejected dismissal.
            window.refresh();
            return false;
        }
        let reason = options.reason.unwrap_or(ChangeReason::Imperative);
        if !open
            && reason == ChangeReason::OutsidePress
            && let Some(InputEvent::MouseDown(event)) = &options.event
            && !window.last_input_was_touch()
        {
            self.wait_for_release(event.button, window, cx);
        }
        let outcome = result(reason, options.event.as_ref(), return_value);
        self.request(open, outcome, window, cx);
        true
    }

    fn request(
        &self,
        open: bool,
        outcome: PopupResult<R>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        let mut popup = self.0.borrow_mut();
        if popup.state.open == open {
            return;
        }
        if popup.options.open.is_some() {
            #[cfg(debug_assertions)]
            if crate::kernel::dev::enabled() {
                use crate::kernel::dev::events::{CONTROLLED_WAIT, warn_open_unchanged};
                let diagnostic = popup.diagnostic.clone();
                let timer = cx.background_executor().timer(CONTROLLED_WAIT);
                let (reason, source) = (outcome.reason, outcome.source);
                popup.open_warning = Some(cx.spawn(async move |_| {
                    timer.await;
                    warn_open_unchanged(diagnostic.component, &diagnostic.id, open, reason, source);
                }));
            }
            popup.pending_change = Some(outcome);
            window.refresh();
        } else {
            drop(popup);
            self.apply(open, outcome, window, cx);
        }
    }

    // A named agent action must never continue on a different record if
    // the owner rejects the requested payload. No close waiter is needed.
    pub(crate) fn open_for_agent(
        &self,
        payload: Option<P>,
        trigger: Option<gpui::SharedString>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> Result<(), String> {
        let options = PopupChangeOptions {
            reason: Some(if trigger.is_some() {
                ChangeReason::TriggerPress
            } else {
                ChangeReason::Imperative
            }),
            event: None,
        };
        let previous = self.get_payload();
        if previous != payload && !self.write_payload(payload, &options) {
            return Err("Popup payload change was refused".into());
        }
        if !self.is_open() {
            if let Some(id) = trigger {
                self.activate_trigger(id);
            }
            if !self.change(true, options.clone(), None, window, cx) {
                self.restore_payload(previous, &options);
                return Err("Popup opening was refused".into());
            }
            if !self.is_open() {
                return Err("Popup is still closed".into());
            }
        }
        window.refresh();
        Ok(())
    }

    fn write_payload(&self, payload: Option<P>, options: &PopupChangeOptions) -> bool {
        let popup = self.0.borrow();
        if !popup.preset.payload || popup.state.payload == payload {
            return false;
        }
        let callback = popup.options.on_payload_change.clone();
        drop(popup);
        if let Some(callback) = callback {
            let reason = options.reason.unwrap_or(ChangeReason::Imperative);
            let details = EventDetails {
                reason,
                event: options.event.clone(),
                source: reason.source(
                    options.event.as_ref().map(InputEvent::source),
                    Cause::default(),
                ),
            };
            if dispatch(&payload, details, |payload, change| {
                callback(payload.as_ref(), change)
            }) {
                return false;
            }
        }
        self.0.borrow_mut().state.payload = payload;
        true
    }

    fn restore_payload(&self, payload: Option<P>, options: &PopupChangeOptions) {
        if !self.write_payload(payload.clone(), options) {
            self.0.borrow_mut().state.payload = payload;
        }
    }

    fn schedule(
        &self,
        delay: std::time::Duration,
        window: &mut Window,
        cx: &mut gpui::App,
        action: impl FnOnce(Self, &mut Window, &mut gpui::App) + 'static,
    ) {
        let executor = cx.background_executor().clone();
        let weak = Rc::downgrade(&self.0);
        let task = window.spawn(cx, async move |cx| {
            executor.timer(delay).await;
            if let Some(popup) = weak.upgrade() {
                let _ = cx.update(|window, cx| action(Self(popup), window, cx));
            }
        });
        self.0.borrow_mut().next_hover = Some(task);
    }

    fn accepts(&self, open: bool, options: &PopupChangeOptions, value: Option<&R>) -> bool {
        let popup = self.0.borrow();
        let rules = popup.rules.clone();
        let callbacks = popup.options.clone();
        let dismissible = !popup.preset.dismissal || callbacks.dismissible.unwrap_or(true);
        drop(popup);
        let reason = options.reason.unwrap_or(ChangeReason::Imperative);
        if open
            && callbacks.disabled
            && matches!(
                reason,
                ChangeReason::TriggerHover | ChangeReason::TriggerFocus
            )
        {
            return false;
        }
        if let Some(accept) = rules.as_ref().and_then(|rules| rules.accept.as_ref()) {
            if !accept(open, options) {
                return false;
            }
        } else if !open
            && !dismissal::allows(reason, dismissible, None, |reason| {
                if let Some(callback) = &callbacks.on_dismiss_attempt {
                    callback(DismissAttemptDetails {
                        reason,
                        event: options.event.clone(),
                    });
                }
            })
        {
            return false;
        }
        let source = reason.source(
            options.event.as_ref().map(InputEvent::source),
            Cause::default(),
        );
        #[cfg(debug_assertions)]
        let diagnostic = self.0.borrow().diagnostic.clone();
        #[cfg(debug_assertions)]
        let write = crate::kernel::dev::events::Write {
            component: diagnostic.component,
            id: &diagnostic.id,
            key: "open",
            reason,
            source,
        };
        #[cfg(debug_assertions)]
        write.trace(diagnostic.debug, &open.into());
        let canceled = callbacks.on_open_change.is_some_and(|callback| {
            let details = EventDetails {
                reason,
                event: options.event.clone(),
                source,
            };
            dispatch(&open, details, |open, change| {
                callback(*open, &mut PopupOpenChangeDetails::new(change, value));
            })
        });
        #[cfg(debug_assertions)]
        write.change(open.into(), canceled, callbacks.open.is_some());
        if !open && canceled {
            // A veto replaces any earlier controlled close request. A later
            // owner-only close must not inherit its reason or return value.
            let mut popup = self.0.borrow_mut();
            popup.pending_change.take();
            #[cfg(debug_assertions)]
            popup.open_warning.take();
        }
        !canceled
    }

    fn apply(&self, open: bool, outcome: PopupResult<R>, window: &mut Window, cx: &mut gpui::App) {
        let group = self.0.borrow().preset.group;
        let instant =
            open && group && warm::delay(std::time::Duration::from_millis(1), window, cx).is_zero();
        let mut popup = self.0.borrow_mut();
        if open {
            popup.instant = instant;
        }
        popup.exit.take();
        let duration = if open
            && popup
                .drawer
                .as_ref()
                .is_some_and(|sheet| sheet.initially_opening())
        {
            std::time::Duration::ZERO
        } else if open {
            popup
                .rules
                .as_ref()
                .map_or(popup.enter_duration, |rules| rules.enter_duration)
        } else {
            popup.options.exit_duration
        };
        let exiting = !open && !duration.is_zero() && popup.content_bounds.get().is_some();
        popup.state.open = open;
        if let Some(owner) = popup.open_observer {
            cx.notify(owner);
        }
        popup.pressed_trigger = None;
        popup.last_pointer = None;
        popup.pointer_modality =
            crate::kernel::pointer_modality(outcome.source, Some(outcome.reason));
        popup.session = popup.session.wrapping_add(1);
        popup.content_blur_held = false;
        popup.state.mounted = open || exiting;
        popup.closing_reason = (!open).then_some(outcome.reason);
        if open || outcome.reason != ChangeReason::OutsidePress {
            popup.outside_press.take();
        }
        if open {
            popup.opener = window.focused(cx).filter(|focus| {
                matches!(
                    outcome.reason,
                    ChangeReason::Imperative | ChangeReason::Shortcut
                ) && !popup.triggers.iter().any(|t| {
                    t.upgrade()
                        .is_some_and(|target| target.focus.borrow().as_ref() == Some(focus))
                })
            });
            popup.return_path = return_path(
                window,
                cx,
                popup.opener.clone().or_else(|| popup.trigger_focus.clone()),
            );
            popup.opening_reason = outcome.reason;
            popup.state.presentation =
                presentation(popup.preset, popup.options.presentation, window);
            popup.state.modal =
                effective_modal(popup.options.modal, popup.state.presentation, popup.preset);
        }
        popup.initial_focus_pending = (open
            && !matches!(
                outcome.reason,
                ChangeReason::TriggerHover | ChangeReason::TriggerFocus
            ))
        .then_some(outcome.source);
        if let Some(sheet) = &popup.drawer {
            sheet.visibility(open, exiting, window, cx);
            popup.state.modal = sheet.modal();
        }
        // An attached trigger can open before lazy content is available.
        // Headless controllers have no mounting pass to wait for.
        let await_content = open
            && popup.options.on_open_change_complete.is_some()
            && (popup
                .triggers
                .iter()
                .any(|trigger| trigger.strong_count() != 0)
                || popup.content_focus.is_some());
        popup.pending_enter = await_content.then_some(duration);
        let session = popup.session;
        let reason = outcome.reason;
        if !open {
            popup.open_anchor = None;
            if popup.route.take().is_some() {
                let target = popup
                    .opener
                    .iter()
                    .chain(&popup.trigger_focus)
                    .chain(&popup.return_path)
                    .find(|target| target.is_rendered(window))
                    .map(FocusHandle::downgrade);
                crate::platform::mark_layer_closed(
                    window.window_handle().window_id(),
                    crate::platform::ClosedLayer::Target(target),
                    cx,
                );
            }
            if !exiting {
                popup.content_bounds.set(None);
            }
            popup.next_focus.take();
            for waiter in popup.waiters.drain(..) {
                let _ = waiter.send(outcome.clone());
            }
            popup.abort.clear();
        }
        let rules = popup.rules.clone();
        drop(popup);
        if let Some(rules) = rules {
            (rules.changed)(open, window, cx);
        }
        let mut popup = self.0.borrow_mut();
        let final_focus = popup.final_focus.clone();
        let panel = popup.content_focus.clone();
        let restore = !open
            && !matches!(
                final_focus,
                PopupFocusTarget::None | PopupFocusTarget::Content
            )
            && panel
                .as_ref()
                .is_some_and(|panel| panel.contains_focused(window, cx));
        let mut restore_now = restore;
        let opener = if !open {
            let requested = match &final_focus {
                PopupFocusTarget::Handle(handle) => Some(handle.clone()),
                PopupFocusTarget::Trigger => popup.trigger_focus.clone(),
                _ => None,
            };
            let candidates = requested
                .into_iter()
                .chain(popup.opener.take())
                .chain(popup.trigger_focus.clone())
                .chain(std::mem::take(&mut popup.return_path));
            if restore
                && let Some(press) = popup.outside_press.as_mut()
                && let Some(previous) = window.focused(cx)
                && let Some(panel) = panel
            {
                // The preferred target may leave between down and up.
                let route = ReturnRoute {
                    trigger: None,
                    panel,
                    targets: candidates.collect(),
                };
                press.restore = Some((previous, route));
                restore_now = false;
                None
            } else {
                first_return_target(candidates, panel.as_ref(), window)
            }
        } else {
            None
        };
        if restore
            && matches!(
                popup.preset.behavior,
                PopupBehavior::HoverCard | PopupBehavior::Tooltip
            )
            && (matches!(final_focus, PopupFocusTarget::Trigger)
                || (matches!(final_focus, PopupFocusTarget::Auto)
                    && (opener.is_none() || opener == popup.trigger_focus)))
        {
            popup.restore_preview_focus = true;
        }
        drop(popup);
        if restore_now {
            if let Some(target) = opener {
                target.focus(window, cx);
            } else {
                self.focus(window, cx);
                if self.0.borrow().preset.behavior == PopupBehavior::Dialog
                    && self
                        .0
                        .borrow()
                        .content_focus
                        .as_ref()
                        .is_some_and(|panel| panel.contains_focused(window, cx))
                {
                    window.blur(cx);
                }
            }
        }
        warm::change(self, open, reason, true, window, cx);
        if !await_content && self.0.borrow().session == session {
            self.complete_transition(
                open,
                if exiting || open {
                    duration
                } else {
                    std::time::Duration::ZERO
                },
                window,
                cx,
            );
        }
        window.refresh();
    }

    fn content_bound(&self, window: &Window, cx: &mut gpui::App) {
        let mut popup = self.0.borrow_mut();
        let Some(duration) = popup.pending_enter.take() else {
            return;
        };
        let session = popup.session;
        let weak = Rc::downgrade(&self.0);
        window.defer(cx, move |window, cx| {
            if let Some(popup) = weak.upgrade()
                && popup.borrow().session == session
                && popup.borrow().state.open
            {
                Self(popup).complete_transition(true, duration, window, cx);
            }
        });
    }

    fn complete_transition(
        &self,
        open: bool,
        duration: std::time::Duration,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        if !duration.is_zero() {
            let weak = Rc::downgrade(&self.0);
            let executor = cx.background_executor().clone();
            self.0.borrow_mut().exit = Some(window.spawn(cx, async move |cx| {
                executor.timer(duration).await;
                if let Some(popup) = weak.upgrade() {
                    _ = cx.update(|window, _| {
                        let complete = {
                            let mut state = popup.borrow_mut();
                            state.state.mounted = open;
                            if !open {
                                state.content_bounds.set(None);
                                if let Some(sheet) = &state.drawer {
                                    sheet.unmount();
                                }
                            }
                            state.options.on_open_change_complete.clone()
                        };
                        if let Some(complete) = complete {
                            complete(open);
                        }
                        window.refresh();
                    });
                }
            }));
        } else {
            let on_complete = self.0.borrow().options.on_open_change_complete.clone();
            if let Some(complete) = on_complete {
                complete(open);
            }
        }
    }
}

fn effective_modal(
    setting: Option<Modal>,
    presentation: Presentation,
    preset: PopupPreset,
) -> Modal {
    setting.unwrap_or_else(|| {
        if presentation == Presentation::Sheet {
            Modal::Full
        } else {
            preset.modal.unwrap_or_default()
        }
    })
}

fn presentation(
    preset: PopupPreset,
    setting: Option<Presentation>,
    window: &Window,
) -> Presentation {
    let default = if preset.behavior == PopupBehavior::Dialog && preset.presentation {
        Presentation::Dialog
    } else {
        Presentation::Popover
    };
    match setting {
        Some(Presentation::Auto)
            if preset.presentation
                && matches_sheet(window.viewport_size().width, window.last_input_was_touch()) =>
        {
            Presentation::Sheet
        }
        Some(Presentation::Sheet) if preset.presentation => Presentation::Sheet,
        Some(Presentation::Dialog) => Presentation::Dialog,
        Some(Presentation::Popover) => Presentation::Popover,
        _ => default,
    }
}

pub(crate) fn layer_reason(reason: LayerDismissReason) -> ChangeReason {
    match reason {
        LayerDismissReason::EscapeKey => ChangeReason::EscapeKey,
        LayerDismissReason::OutsidePress => ChangeReason::OutsidePress,
        LayerDismissReason::WindowBlur => ChangeReason::WindowBlur,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "popups")))]
mod tests;
