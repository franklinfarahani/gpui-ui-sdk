//! Drawer from `packages/core/src/components/drawer/drawer.ts` and `drawer-api.ts`.
//!
//! Create a root with `Drawer::<()>::new(DrawerOptions::default(), window, cx)`.
//! The window hosts the deferred sheet. Pass the same root to external parts.
//! Native focus handles, measured bounds and pointer events replace selectors,
//! browser scrolling and CSS. GPUI cannot change Safari chrome or edge navigation.

use crate::{
    dialog::{self, Dialog, DialogOpenChangeDetails, DialogOptions},
    kernel::{
        Cause, ChangeDetails, ChangeOptions, ChangeReason, EventDetails, InputEvent, PropKind,
        PropSchema, dispatch,
    },
    platform::PhysicalSide,
    popups::{
        self, DialogModal, Modal, PopupChangeOptions, PopupController, PopupOpenOptions,
        PopupResult, PopupResultReason, Presentation,
    },
};
use gpui::{App, Bounds, Pixels, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::Rc,
    time::Duration,
};

mod model;
mod parts;
pub(crate) mod surface;
pub use crate::{
    dialog::{
        DialogClose as DrawerClose, DialogCloseProps as DrawerCloseProps,
        DialogCloseState as DrawerCloseState, DialogDescription as DrawerDescription,
        DialogDismissAttemptDetails as DrawerDismissAttemptDetails,
        DialogDismissReason as DrawerDismissReason,
        DialogOpenChangeReason as DrawerOpenChangeReason,
        DialogPayloadChangeReason as DrawerPayloadChangeReason, DialogShortcut as DrawerShortcut,
        DialogShortcutProps as DrawerShortcutProps, DialogShortcutState as DrawerShortcutState,
        DialogTitle as DrawerTitle, DialogTrigger as DrawerTrigger,
        DialogTriggerProps as DrawerTriggerProps, DialogTriggerState as DrawerTriggerState,
    },
    motion::{SHEET_PHYSICS, SheetPhysics, SnapPoint},
    popups::{DrawerDriver, DrawerKeyframes, DrawerSide},
};
pub(crate) use model::Model;
pub use parts::*;

type Persistent = Rc<dyn Fn() -> Vec<Bounds<Pixels>>>;
type OpenChanged<Reason, R> = Rc<dyn Fn(bool, &mut DialogOpenChangeDetails<Reason, R>)>;
type PayloadChanged<P> =
    Rc<dyn Fn(Option<&P>, &mut ChangeDetails<DrawerPayloadChangeReason, InputEvent>)>;
type SnapChanged =
    Rc<dyn Fn(SnapPoint, &mut ChangeDetails<DrawerSnapPointChangeReason, InputEvent>)>;

/// The cause of a snap point change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawerSnapPointChangeReason {
    /// Pointer or touch release.
    #[doc(alias = "swipe")]
    Swipe,
    /// Handle activation.
    #[doc(alias = "handle-press")]
    HandlePress,
    /// Directional key, Home or End.
    #[doc(alias = "handle-key")]
    HandleKey,
    /// A changed measurement.
    #[doc(alias = "content-resize")]
    ContentResize,
    /// A committed system Back gesture.
    #[doc(alias = "back")]
    Back,
    /// A controller request.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
}

/// Configuration for a Drawer root.
#[derive(Clone)]
pub struct DrawerOptions<P = (), R = String> {
    /// Public name for an opt-in page registration.
    pub label: Option<SharedString>,
    /// Controlled open state.
    pub open: Option<bool>,
    /// Initial uncontrolled state.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Allow dismissal gestures.
    pub dismissible: bool,
    /// Called on a refused gesture.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DrawerDismissAttemptDetails)>>,
    /// Called after entering or exiting.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Bounds of controls that stay interactive through a modal.
    #[doc(alias = "persistentElements")]
    pub persistent_elements: Option<Persistent>,
    /// Announcement after a Close action has waited one second.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: SharedString,
    /// Log action transitions in debug builds.
    pub debug: bool,
    /// External handle for this instance.
    pub controller: Option<DrawerController<P, R>>,
    /// Cancelable open and close proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChanged<DrawerOpenChangeReason, R>>,
    /// Cancelable payload proposal.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<PayloadChanged<P>>,
    /// How long to retain exiting parts for native animation.
    pub exit_duration: Duration,
    /// Native entrance animation length before reporting completion.
    pub enter_duration: Duration,
    /// Block the page, only trap focus, or leave it usable.
    pub modal: DialogModal,
    /// Defaults to true unless non-modal.
    #[doc(alias = "closeOnOutsidePress")]
    pub close_on_outside_press: Option<bool>,
    /// Edge the sheet slides from.
    pub side: DrawerSide,
    /// Resolve logical edges in a right-to-left layout.
    pub rtl: bool,
    /// Authored resting points, measured against the window and capped by content.
    #[doc(alias = "snapPoints")]
    pub snap_points: Vec<SnapPoint>,
    /// Controlled value. A present outer option with no point represents controlled null.
    #[doc(alias = "snapPoint")]
    pub snap_point: Option<Option<SnapPoint>>,
    /// Initial point for each uncontrolled opening.
    #[doc(alias = "defaultSnapPoint")]
    pub default_snap_point: Option<SnapPoint>,
    /// Cancel a proposed change to leave the resting point unchanged.
    #[doc(alias = "onSnapPointChange")]
    pub on_snap_point_change: Option<SnapChanged>,
    /// The page remains usable up to and including this point.
    #[doc(alias = "modalAbove")]
    pub modal_above: Option<SnapPoint>,
    /// Native gesture driver. GPUI has no browser scroll-snap compositor.
    pub driver: DrawerDriver,
    /// Grow the sheet before scrolling the content.
    #[doc(alias = "expandOnScroll")]
    pub expand_on_scroll: bool,
    /// Spring, projection and gesture parameters.
    pub physics: SheetPhysics,
    /// Scroll handle of the app's scrollable region, if present.
    pub scroll_handle: Option<gpui::ScrollHandle>,
}
impl<P, R> Default for DrawerOptions<P, R> {
    fn default() -> Self {
        Self {
            label: None,
            open: None,
            default_open: false,
            dismissible: true,
            on_dismiss_attempt: None,
            on_open_change_complete: None,
            persistent_elements: None,
            pending_announcement: "Loading".into(),
            debug: false,
            controller: None,
            on_open_change: None,
            on_payload_change: None,
            exit_duration: Duration::from_millis(500),
            enter_duration: Duration::from_millis(500),
            modal: DialogModal::Full,
            close_on_outside_press: None,
            side: DrawerSide::Bottom,
            rtl: false,
            snap_points: vec![SnapPoint::Content],
            snap_point: None,
            default_snap_point: None,
            on_snap_point_change: None,
            modal_above: None,
            driver: DrawerDriver::Auto,
            expand_on_scroll: true,
            physics: SheetPhysics::default(),
            scroll_handle: None,
        }
    }
}
impl<P, R> std::fmt::Debug for DrawerOptions<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawerOptions")
            .field("open", &self.open)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}

/// Schema for the drawer and its parts.
#[derive(Debug)]
pub struct DrawerPrimitive;
impl DrawerPrimitive {
    /// Options consumed by the primitive.
    #[must_use]
    pub fn options() -> PropSchema {
        dialog::shared_schema()
            .with("modal", PropKind::Value)
            .with("closeOnOutsidePress", PropKind::Boolean)
            .with("side", PropKind::String)
            .with("snapPoints", PropKind::Value)
            .with("snapPoint", PropKind::Value)
            .with("defaultSnapPoint", PropKind::Value)
            .with("onSnapPointChange", PropKind::Callback)
            .with("modalAbove", PropKind::Value)
            .with("driver", PropKind::String)
            .with("expandOnScroll", PropKind::Boolean)
            .with("physics", PropKind::Value)
    }
    /// Slot names in core order.
    #[must_use]
    pub const fn slots() -> [&'static str; 10] {
        [
            "trigger",
            "title",
            "description",
            "close",
            "shortcut",
            "backdrop",
            "viewport",
            "content",
            "handle",
            "outlet",
        ]
    }
}

/// Operations available to the root and its triggers.
pub type DrawerApi<P = (), R = String> = DrawerController<P, R>;

/// An external popup controller with a sheet's additional operations.
#[derive(Clone)]
pub struct DrawerController<P = (), R = String> {
    popup: PopupController<P, R>,
    model: Rc<Model>,
}
impl<P, R> std::fmt::Debug for DrawerController<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DrawerController")
            .field("snap_point", &self.model.point.get())
            .finish_non_exhaustive()
    }
}
impl<P, R> Deref for DrawerController<P, R> {
    type Target = PopupController<P, R>;
    fn deref(&self) -> &Self::Target {
        &self.popup
    }
}

/// Create a controller to share with a Drawer root.
#[must_use]
#[doc(alias = "createDrawerController")]
pub fn create_drawer_controller<P, R>() -> DrawerController<P, R> {
    let popup = popups::create_popup(popups::DIALOG_PRESET, None, None);
    let model = Rc::new(Model::default());
    model.initial.set(true);
    popup.attach_drawer(model.clone());
    DrawerController { popup, model }
}
impl<P: Clone + PartialEq + 'static, R: Clone + 'static> DrawerController<P, R> {
    /// The resting destination, including one chosen while closed.
    #[must_use]
    #[doc(alias = "getSnapPoint")]
    pub fn get_snap_point(&self) -> Option<SnapPoint> {
        self.model.point.get()
    }
    /// Propose a destination. A controlled value only moves when its owner accepts it.
    #[doc(alias = "setSnapPoint")]
    pub fn set_snap_point(
        &self,
        point: impl Into<SnapPoint>,
        options: Option<ChangeOptions<DrawerSnapPointChangeReason>>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        !self.popup.detached()
            && self
                .model
                .change(point.into(), options.unwrap_or_default(), window, cx)
    }
    /// Whether the drawer is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }
    /// Payload of the opening trigger.
    #[must_use]
    #[doc(alias = "getPayload")]
    pub fn get_payload(&self) -> Option<P> {
        self.popup.get_payload()
    }
    /// Open and await the result of closing.
    pub fn open(
        &self,
        options: PopupOpenOptions<P, DrawerPayloadChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = PopupResult<R, PopupResultReason<DrawerOpenChangeReason>>> + use<P, R>
    {
        self.popup.open_typed(options, window, cx)
    }
    /// Propose an open or closed state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: PopupChangeOptions<DrawerOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.set_open(open, options.into_shared(), window, cx)
    }
    /// Close with an optional return value.
    pub fn close(
        &self,
        options: PopupChangeOptions<DrawerOpenChangeReason>,
        value: Option<R>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.close(options.into_shared(), value, window, cx)
    }
    /// Toggle the drawer.
    pub fn toggle(
        &self,
        options: PopupChangeOptions<DrawerOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.toggle(options.into_shared(), window, cx)
    }
    /// Focus the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.popup.focus(window, cx);
    }
}

/// A mounted sheet sharing Dialog's focus, actions, payload and nested layer.
#[derive(Debug)]
pub struct Drawer<P = (), R = String> {
    dialog: Dialog<P, R>,
    api: DrawerApi<P, R>,
}
impl<P, R> Deref for Drawer<P, R> {
    type Target = Dialog<P, R>;
    fn deref(&self) -> &Self::Target {
        &self.dialog
    }
}
impl<P: Clone + PartialEq + 'static, R: Clone + 'static> Drawer<P, R> {
    /// Attach the controller and reconcile the initial options together.
    #[must_use]
    pub fn new(options: DrawerOptions<P, R>, window: &mut Window, cx: &mut App) -> Self {
        let api = options
            .controller
            .clone()
            .unwrap_or_else(create_drawer_controller);
        api.model.asleep.set(
            options.controller.is_none()
                && options.open.is_none()
                && !options.default_open
                && options.snap_point.is_none(),
        );
        let dialog = Dialog::new(api.prepare(options, window, cx), window, cx);
        api.model.initial.set(false);
        Self { dialog, api }
    }
    /// Reconcile owner values and sheet geometry.
    pub fn configure(&self, options: DrawerOptions<P, R>, window: &mut Window, cx: &mut App) {
        self.dialog
            .configure(self.api.prepare(options, window, cx), window, cx);
    }
    /// Operations shared by the parts and external controls.
    #[must_use]
    pub fn api(&self) -> &DrawerApi<P, R> {
        &self.api
    }
}
impl<P: Clone + PartialEq + 'static, R: Clone + 'static> DrawerController<P, R> {
    fn prepare(
        &self,
        o: DrawerOptions<P, R>,
        window: &mut Window,
        cx: &mut App,
    ) -> DialogOptions<P, R> {
        self.model.configure(&o, window, cx);
        DialogOptions {
            label: o.label,
            controller: Some(self.popup.clone()),
            open: o.open,
            default_open: o.default_open,
            modal: o.modal.into(),
            close_on_outside_press: o.close_on_outside_press,
            presentation: Presentation::Sheet,
            dismissible: o.dismissible,
            on_dismiss_attempt: o.on_dismiss_attempt,
            on_open_change: o.on_open_change,
            on_open_change_complete: o.on_open_change_complete,
            on_payload_change: o.on_payload_change,
            persistent_elements: o.persistent_elements,
            pending_announcement: o.pending_announcement,
            debug: o.debug,
            backdrop_enter_duration: Duration::ZERO,
            backdrop_exit_duration: Duration::ZERO,
            enter_duration: if cx.reduce_motion() {
                Duration::from_millis(150)
            } else {
                o.enter_duration
            },
            exit_duration: if cx.reduce_motion() {
                Duration::from_millis(150)
            } else {
                o.exit_duration
            },
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drawer")))]
mod agent_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drawer")))]
mod legacy_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drawer")))]
mod shared_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "drawer")))]
mod tests;
