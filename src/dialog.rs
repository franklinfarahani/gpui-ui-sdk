//! Dialog and Alert Dialog from `packages/core/src/components/dialog/dialog.ts` and `alert-dialog.ts`.
//!
//! Create a root with `Dialog::<()>::new(Default::default(), window, cx)`.
//! The application supplies the elements. Pass the root to each part, including
//! triggers rendered elsewhere. Native handles replace focus selectors, bounds
//! identify persistent elements, and GPUI defers surfaces in the current window.
//! Supply explicit labels for application text that GPUI cannot inspect.

pub use crate::popups::DIALOG_PRESET;
use crate::{
    kernel::{
        ActionDetails, ActionResult, Cause, ChangeDetails, ChangeReason, ChangeSource,
        DismissAttemptDetails, DismissAttemptReason, EventDetails, InputEvent, PropKind,
        PropSchema, Scope, dispatch,
    },
    popups::{
        self, Modal, PopupChangeOptions, PopupController, PopupFocusTarget, PopupOptions,
        PopupRules, Presentation,
    },
};
use gpui::{App, AppContext, Bounds, FocusHandle, Pixels, Role, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::Duration,
};

mod agent;
mod confirm;
mod parts;
pub use confirm::*;
pub use parts::*;

/// The imperative operations of a Dialog.
pub type DialogApi<P = (), R = String> = DialogController<P, R>;
/// The imperative operations of an Alert Dialog.
pub type AlertDialogApi<P = (), R = String> = DialogApi<P, R>;
/// Controller shared between a dialog and its triggers.
#[derive(Clone, Debug)]
pub struct DialogController<P = (), R = String> {
    pub(crate) link: popups::PopupLink<P, R>,
}
impl<P: Clone + PartialEq + 'static, R: Clone + 'static> DialogController<P, R> {
    popups::popup_methods!(DialogOpenChangeReason, DialogPayloadChangeReason, R, R);
}
/// Controller shared between an alert dialog and its triggers.
#[derive(Debug)]
pub struct AlertDialogController<P = (), R = String> {
    pub(crate) link: popups::PopupLink<P, R>,
}
impl<P, R> Clone for AlertDialogController<P, R> {
    fn clone(&self) -> Self {
        Self {
            link: self.link.clone(),
        }
    }
}
impl<P: Clone + PartialEq + 'static, R: Clone + 'static> AlertDialogController<P, R> {
    popups::popup_methods!(
        AlertDialogOpenChangeReason,
        AlertDialogPayloadChangeReason,
        R,
        R
    );
}
/// An interaction that can be refused.
pub type DialogDismissReason = DismissAttemptReason;
/// A refused gesture and its native input.
pub type DialogDismissAttemptDetails = DismissAttemptDetails;
/// How a Close action was invoked.
pub type DialogCloseActionDetails = ActionDetails;
/// How an alert dialog Close action was invoked.
pub type AlertDialogCloseActionDetails = ActionDetails;
/// Where focus lands on opening.
pub type DialogInitialFocus = PopupFocusTarget;
/// Where focus goes on closing.
pub type DialogFinalFocus = PopupFocusTarget;

/// Creates an unattached dialog controller.
#[must_use]
#[doc(alias = "createDialogController")]
pub fn create_dialog_controller<P, R>() -> DialogController<P, R> {
    DialogController {
        link: popups::PopupLink::new(),
    }
}

/// Creates an unattached alert dialog controller.
#[must_use]
#[doc(alias = "createAlertDialogController")]
pub fn create_alert_dialog_controller<P, R>() -> AlertDialogController<P, R> {
    AlertDialogController {
        link: popups::PopupLink::new(),
    }
}

const ALERT_DIALOG_PRESET: popups::PopupPreset = popups::PopupPreset {
    role: Some(Role::AlertDialog),
    modal: None,
    presentation: false,
    ..DIALOG_PRESET
};

/// What a proposed open or close reports. Cancel to keep the current state.
#[derive(Clone, Debug)]
pub struct DialogOpenChangeDetails<Reason = DialogOpenChangeReason, R = String> {
    /// What initiated the change.
    pub reason: Reason,
    /// Native event while the press is still being handled.
    pub event: Option<InputEvent>,
    /// Input modality or programmatic origin.
    pub source: ChangeSource,
    /// Result supplied by the close control.
    #[doc(alias = "returnValue")]
    pub return_value: Option<R>,
    canceled: bool,
}
impl<Reason, R> DialogOpenChangeDetails<Reason, R> {
    /// Veto this proposal.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }
    /// Whether this proposal was vetoed.
    #[must_use]
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}

type Persistent = Rc<dyn Fn() -> Vec<Bounds<Pixels>>>;
type OpenChanged<Reason, R> = Rc<dyn Fn(bool, &mut DialogOpenChangeDetails<Reason, R>)>;
type PayloadChanged<P> =
    Rc<dyn Fn(Option<&P>, &mut ChangeDetails<DialogPayloadChangeReason, InputEvent>)>;

/// Why an alert dialog's payload changes.
pub type AlertDialogPayloadChangeReason = DialogPayloadChangeReason;

/// Upstream `DialogOpenChangeReason` change vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogOpenChangeReason {
    /// The `Action` interaction.
    #[doc(alias = "action")]
    Action,
    /// The `Back` interaction.
    #[doc(alias = "back")]
    Back,
    /// The `ClosePress` interaction.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The `EscapeKey` interaction.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// The `Imperative` interaction.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `OutsidePress` interaction.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The `ParentClose` interaction.
    #[doc(alias = "parent-close")]
    ParentClose,
    /// The `Shortcut` interaction.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The `Swipe` interaction.
    #[doc(alias = "swipe")]
    Swipe,
    /// The `TriggerPress` interaction.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}
crate::popups::popup_reasons!(
    DialogOpenChangeReason,
    Action,
    Back,
    ClosePress,
    EscapeKey,
    Imperative,
    OutsidePress,
    ParentClose,
    Shortcut,
    Swipe,
    TriggerPress
);
/// Upstream `AlertDialogOpenChangeReason` change vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertDialogOpenChangeReason {
    /// The `Action` interaction.
    #[doc(alias = "action")]
    Action,
    /// The `Back` interaction.
    #[doc(alias = "back")]
    Back,
    /// The `ClosePress` interaction.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The `EscapeKey` interaction.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// The `Imperative` interaction.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `ParentClose` interaction.
    #[doc(alias = "parent-close")]
    ParentClose,
    /// The `Shortcut` interaction.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The `TriggerPress` interaction.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}
crate::popups::popup_reasons!(
    AlertDialogOpenChangeReason,
    Action,
    Back,
    ClosePress,
    EscapeKey,
    ParentClose,
    Shortcut,
    TriggerPress,
    Imperative
);
/// Upstream `DialogPayloadChangeReason` change vocabulary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogPayloadChangeReason {
    /// The `Imperative` interaction.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `Shortcut` interaction.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The `TriggerPress` interaction.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}
crate::popups::popup_reasons!(
    DialogPayloadChangeReason,
    Imperative,
    Shortcut,
    TriggerPress
);
/// Options of the `DialogShared` root.
#[derive(Clone)]
pub struct DialogSharedOptions {
    /// Controlled open state.
    pub open: Option<bool>,
    /// Initial uncontrolled state.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Allow dismissal gestures.
    pub dismissible: bool,
    /// Called on a refused gesture.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DialogDismissAttemptDetails)>>,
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
}
impl Default for DialogSharedOptions {
    fn default() -> Self {
        Self {
            open: None,
            default_open: false,
            dismissible: true,
            on_dismiss_attempt: None,
            on_open_change_complete: None,
            persistent_elements: None,
            pending_announcement: "Loading".into(),
            debug: false,
        }
    }
}
impl std::fmt::Debug for DialogSharedOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogSharedOptions")
            .field("open", &self.open)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}
/// Options of the `Dialog` root.
#[derive(Clone)]
pub struct DialogOptions<P = (), R = String> {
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
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DialogDismissAttemptDetails)>>,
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
    pub controller: Option<DialogController<P, R>>,
    /// Cancelable open and close proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChanged<DialogOpenChangeReason, R>>,
    /// Cancelable payload proposal.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<PayloadChanged<P>>,
    /// The native content's exit animation duration.
    pub exit_duration: Duration,
    /// The native content's entrance animation duration.
    pub enter_duration: Duration,
    /// The backdrop's entrance duration. Completion waits for both parts.
    pub backdrop_enter_duration: Duration,
    /// The backdrop's exit duration. Both parts stay mounted until the longer exit finishes.
    pub backdrop_exit_duration: Duration,
    /// Block the page, only trap focus, or leave it usable.
    pub modal: Modal,
    /// Defaults to true unless non-modal.
    #[doc(alias = "closeOnOutsidePress")]
    pub close_on_outside_press: Option<bool>,
    /// Dialog, sheet, or automatic on small touch screens.
    pub presentation: Presentation,
}
impl<P, R> Default for DialogOptions<P, R> {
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
            exit_duration: Duration::ZERO,
            enter_duration: Duration::ZERO,
            backdrop_enter_duration: Duration::ZERO,
            backdrop_exit_duration: Duration::ZERO,
            modal: Modal::Full,
            close_on_outside_press: None,
            presentation: Presentation::Dialog,
        }
    }
}
impl<P, R> std::fmt::Debug for DialogOptions<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogOptions")
            .field("open", &self.open)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}
/// The Dialog option and slot schema.
#[derive(Debug)]
pub struct DialogPrimitive;
impl DialogPrimitive {
    /// Options for this primitive.
    #[must_use]
    pub fn options() -> PropSchema {
        shared_schema()
            .with("modal", PropKind::Value)
            .with("closeOnOutsidePress", PropKind::Boolean)
            .with("presentation", PropKind::String)
    }
    /// Slots for this primitive.
    #[must_use]
    pub const fn slots() -> [&'static str; 8] {
        [
            "trigger",
            "backdrop",
            "content",
            "title",
            "description",
            "close",
            "shortcut",
            "viewport",
        ]
    }
}
/// Options of the `AlertDialog` root.
#[derive(Clone)]
pub struct AlertDialogOptions<P = (), R = String> {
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
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DialogDismissAttemptDetails)>>,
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
    pub controller: Option<AlertDialogController<P, R>>,
    /// Cancelable open and close proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChanged<AlertDialogOpenChangeReason, R>>,
    /// Cancelable payload proposal.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<PayloadChanged<P>>,
    /// The native content's exit animation duration.
    pub exit_duration: Duration,
    /// The native content's entrance animation duration.
    pub enter_duration: Duration,
    /// The backdrop's entrance duration. Completion waits for both parts.
    pub backdrop_enter_duration: Duration,
    /// The backdrop's exit duration. Both parts stay mounted until the longer exit finishes.
    pub backdrop_exit_duration: Duration,
}
impl<P, R> Default for AlertDialogOptions<P, R> {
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
            exit_duration: Duration::ZERO,
            enter_duration: Duration::ZERO,
            backdrop_enter_duration: Duration::ZERO,
            backdrop_exit_duration: Duration::ZERO,
        }
    }
}
impl<P, R> std::fmt::Debug for AlertDialogOptions<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlertDialogOptions")
            .field("open", &self.open)
            .field("dismissible", &self.dismissible)
            .finish_non_exhaustive()
    }
}
/// The `AlertDialog` option and slot schema.
#[derive(Debug)]
pub struct AlertDialogPrimitive;
impl AlertDialogPrimitive {
    /// Options for this primitive.
    #[must_use]
    pub fn options() -> PropSchema {
        shared_schema()
    }
    /// Slots for this primitive.
    #[must_use]
    pub const fn slots() -> [&'static str; 7] {
        [
            "trigger",
            "backdrop",
            "content",
            "title",
            "description",
            "close",
            "shortcut",
        ]
    }
}

pub(crate) fn shared_schema() -> PropSchema {
    PropSchema::default()
        .with("open", PropKind::Boolean)
        .with("defaultOpen", PropKind::Boolean)
        .with("onOpenChange", PropKind::Callback)
        .with("onPayloadChange", PropKind::Callback)
        .with("onOpenChangeComplete", PropKind::Callback)
        .with("dismissible", PropKind::Boolean)
        .with("onDismissAttempt", PropKind::Callback)
        .with("persistentElements", PropKind::Value)
        .with("pendingAnnouncement", PropKind::String)
        .with("controller", PropKind::Value)
        .with("debug", PropKind::Boolean)
}

type CloseChild = dyn Fn(&mut Window, &mut App);

struct Nesting {
    parent: RefCell<Weak<Self>>,
    children: RefCell<Vec<Weak<Self>>>,
    close: Box<CloseChild>,
    active: Cell<bool>,
    order: Rc<Cell<Option<u32>>>,
}

thread_local! {
    // A parent and child can have unrelated payload and result types.
    static ROOTS: RefCell<HashMap<usize,Weak<Nesting>>> = RefCell::default();
}

impl Nesting {
    fn parent(&self) -> Option<Rc<Self>> {
        self.parent.borrow().upgrade()
    }
    fn stack(&self) -> usize {
        self.children
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|child| child.active.get())
            .map(|child| 1 + child.stack())
            .max()
            .unwrap_or(0)
    }
    fn attach(self: &Rc<Self>, parent: Rc<Self>) {
        let mut ancestor = Some(parent.clone());
        while let Some(node) = ancestor {
            if Rc::ptr_eq(self, &node) {
                return;
            }
            ancestor = node.parent();
        }
        if let Some(previous) = self.parent() {
            if Rc::ptr_eq(&previous, &parent) {
                return;
            }
            previous
                .children
                .borrow_mut()
                .retain(|child| !child.ptr_eq(&Rc::downgrade(self)));
        }
        self.parent.replace(Rc::downgrade(&parent));
        let mut children = parent.children.borrow_mut();
        children.retain(|child| child.strong_count() > 0 && !child.ptr_eq(&Rc::downgrade(self)));
        children.push(Rc::downgrade(self));
    }
}

#[derive(Default)]
struct Local {
    pending: RefCell<Option<SharedString>>,
    errors: RefCell<HashMap<SharedString, SharedString>>,
    session: Cell<u64>,
    announce: Cell<bool>,
    wait: RefCell<Vec<futures_channel::oneshot::Sender<Result<(), String>>>>,
    message: RefCell<SharedString>,
    debug: Cell<bool>,
    persistent: RefCell<Option<Persistent>>,
    first_close: RefCell<Option<FocusHandle>>,
    keep_content: Cell<bool>,
    viewport: Cell<DialogViewportProps>,
    inline: Cell<bool>,
}

/// A mounted dialog root. Use [`AlertDialog`] for an always-modal question.
pub struct DialogRoot<P, R, const ALERT: bool> {
    pub(crate) api: PopupController<P, R>,
    controller: DialogApi<P, R>,
    label: SharedString,
    bindings: agent::Bindings<P, R>,
    nesting: Rc<Nesting>,
    local: Rc<Local>,
    _lease: popups::PopupLease<P, R>,
    _lifetime: gpui::Entity<()>,
}
impl<P, R, const ALERT: bool> Drop for DialogRoot<P, R, ALERT> {
    fn drop(&mut self) {
        // A replacement root may already be using the same external controller.
        // A task started by this root must never close that new owner.
        self.local
            .session
            .set(self.local.session.get().wrapping_add(1));
        self.local.wait.borrow_mut().clear();
    }
}

/// A Dialog with application-supplied parts.
pub type Dialog<P = (), R = String> = DialogRoot<P, R, false>;
/// A modal Alert Dialog with application-supplied parts.
pub type AlertDialog<P = (), R = String> = DialogRoot<P, R, true>;

impl<P, R, const A: bool> std::fmt::Debug for DialogRoot<P, R, A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(if A { "AlertDialog" } else { "Dialog" })
            .field("api", &self.api)
            .finish_non_exhaustive()
    }
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> Dialog<P, R> {
    /// Attach the root to an optional external controller.
    #[must_use]
    pub fn new(options: DialogOptions<P, R>, window: &mut Window, cx: &mut App) -> Self {
        Self::with_popup(
            options,
            popups::create_popup(DIALOG_PRESET, None, None),
            window,
            cx,
        )
    }

    pub(crate) fn with_popup(
        options: DialogOptions<P, R>,
        popup: PopupController<P, R>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let root = Self::attach(options.label.clone().unwrap_or_default(), popup, window, cx);
        root.configure_initial(options, true, window, cx);
        root
    }
    /// Reconcile live options and the controlled open value.
    pub fn configure(&self, options: DialogOptions<P, R>, window: &mut Window, cx: &mut App) {
        self.configure_initial(options, false, window, cx);
    }
    fn configure_initial(
        &self,
        o: DialogOptions<P, R>,
        initial: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.api.connect(o.controller.map(|c| c.link), window);
        let shared = DialogSharedOptions {
            open: o.open,
            default_open: o.default_open,
            dismissible: o.dismissible,
            on_dismiss_attempt: o.on_dismiss_attempt,
            on_open_change_complete: o.on_open_change_complete,
            persistent_elements: o.persistent_elements,
            pending_announcement: o.pending_announcement,
            debug: o.debug,
        };
        let modal = match o.modal {
            Modal::Pointer => Modal::Full,
            other => other,
        };
        self.sync(
            shared,
            initial,
            modal,
            o.presentation,
            o.close_on_outside_press.unwrap_or(modal != Modal::None),
            o.on_open_change,
            o.on_payload_change,
            o.enter_duration.max(o.backdrop_enter_duration),
            o.exit_duration.max(o.backdrop_exit_duration),
            window,
            cx,
        );
    }
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> AlertDialog<P, R> {
    /// Attach an alert dialog to an optional external controller.
    #[must_use]
    pub fn new(options: AlertDialogOptions<P, R>, window: &mut Window, cx: &mut App) -> Self {
        let root = Self::attach(
            options.label.clone().unwrap_or_default(),
            popups::create_popup(ALERT_DIALOG_PRESET, None, None),
            window,
            cx,
        );
        root.configure_initial(options, true, window, cx);
        root
    }
    /// Reconcile live options and the controlled open value.
    pub fn configure(&self, options: AlertDialogOptions<P, R>, window: &mut Window, cx: &mut App) {
        self.configure_initial(options, false, window, cx);
    }
    fn configure_initial(
        &self,
        o: AlertDialogOptions<P, R>,
        initial: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.api.connect(o.controller.map(|c| c.link), window);
        let shared = DialogSharedOptions {
            open: o.open,
            default_open: o.default_open,
            dismissible: o.dismissible,
            on_dismiss_attempt: o.on_dismiss_attempt,
            on_open_change_complete: o.on_open_change_complete,
            persistent_elements: o.persistent_elements,
            pending_announcement: o.pending_announcement,
            debug: o.debug,
        };
        self.sync(
            shared,
            initial,
            Modal::Full,
            Presentation::Dialog,
            false,
            o.on_open_change,
            o.on_payload_change,
            o.enter_duration.max(o.backdrop_enter_duration),
            o.exit_duration.max(o.backdrop_exit_duration),
            window,
            cx,
        );
    }
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static, const A: bool> DialogRoot<P, R, A> {
    fn attach(
        label: SharedString,
        api: PopupController<P, R>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let api = api.with_root_owner();
        let nesting = Rc::new(Nesting {
            parent: RefCell::default(),
            children: RefCell::default(),
            active: Cell::new(api.is_open()),
            close: Box::new(api.close_handler()),
            order: Rc::default(),
        });
        ROOTS.with_borrow_mut(|roots| {
            roots.retain(|_, root| root.strong_count() > 0);
            roots.insert(api.key(), Rc::downgrade(&nesting));
        });
        if let Some(parent) = Scope::current().find::<Nesting>() {
            nesting.attach(parent);
        }
        let owner = api.clone();
        let node = nesting.clone();
        let lifetime = cx.new(|cx| {
            cx.on_release_in(window, move |_, window, cx| {
                let current =
                    ROOTS.with_borrow(|roots| roots.get(&owner.key()).and_then(Weak::upgrade));
                if node.active.get()
                    && current
                        .as_ref()
                        .is_some_and(|current| Rc::ptr_eq(current, &node))
                {
                    owner.restore_on_unmount(window, cx);
                }
            })
            .detach();
        });
        Self {
            label,
            bindings: Default::default(),
            _lifetime: lifetime,
            _lease: api.mount_root(),
            controller: DialogController { link: api.link() },
            api,
            nesting,
            local: Rc::default(),
        }
    }
    /// Access the operations shared by triggers, content and the application.
    #[must_use]
    pub fn api(&self) -> &DialogApi<P, R> {
        &self.controller
    }
    /// Connect independently constructed roots when the child opens from this parent.
    pub fn set_parent<Q: Clone + PartialEq + 'static, T: Clone + 'static>(
        &self,
        parent: &DialogApi<Q, T>,
    ) {
        if let Some(parent) = parent.link.current()
            && let Some(parent) =
                ROOTS.with_borrow(|roots| roots.get(&parent.key()).and_then(Weak::upgrade))
        {
            self.nesting.attach(parent);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn sync<Reason: From<ChangeReason> + 'static>(
        &self,
        shared: DialogSharedOptions,
        initial: bool,
        modal: Modal,
        presentation: Presentation,
        outside: bool,
        change: Option<OpenChanged<Reason, R>>,
        payload: Option<PayloadChanged<P>>,
        enter_duration: Duration,
        exit_duration: Duration,
        window: &mut Window,
        cx: &mut App,
    ) {
        let local = &self.local;
        local.message.replace(shared.pending_announcement);
        local.persistent.replace(shared.persistent_elements);
        local.debug.set(shared.debug);
        #[cfg(debug_assertions)]
        self.api.set_owner_debug(shared.debug);
        let drawer = self.api.drawer();
        let pending = local.clone();
        let local = local.clone();
        let nesting = Rc::downgrade(&self.nesting);
        let stack = nesting.clone();
        self.api.rules(Rc::new(PopupRules {
            enter_duration,
            child_active: Rc::new(move || stack.upgrade().is_some_and(|node| node.stack() > 0)),
            changed: Rc::new(move |open, window, cx| {
                if let Some(node) = nesting.upgrade() {
                    node.active.set(open);
                    if !open {
                        node.order.set(None);
                        let children = node.children.borrow().clone();
                        for child in children
                            .iter()
                            .filter_map(Weak::upgrade)
                            .filter(|child| child.active.get())
                        {
                            (child.close)(window, cx);
                        }
                    }
                }
                local.session.set(local.session.get().wrapping_add(1));
                local.pending.take();
                for waiter in local.wait.take() {
                    let _ = waiter.send(Err("Dialog action interrupted".to_owned()));
                }
                local.announce.set(false);
                if open {
                    local.errors.borrow_mut().clear();
                }
            }),
            accept: Some(Rc::new(move |open, options| {
                let reason = options.reason.unwrap_or(ChangeReason::Imperative);
                if !open {
                    let modal = drawer.as_ref().map_or(modal, |sheet| sheet.modal());
                    let outside = drawer.as_ref().map_or(outside, |sheet| sheet.outside());
                    use crate::popups::dismissal::{self, Refusal};
                    let blocked = pending.pending.borrow().is_some()
                        && !matches!(
                            reason,
                            ChangeReason::Action
                                | ChangeReason::Imperative
                                | ChangeReason::ParentClose
                        );
                    let outside_press = reason == ChangeReason::OutsidePress;
                    let refusal = if blocked || outside_press && (!outside || !shared.dismissible) {
                        Some(
                            if crate::kernel::is_dismissal(reason)
                                && (!outside_press || modal == Modal::Full)
                            {
                                Refusal::Attempt
                            } else {
                                Refusal::Silent
                            },
                        )
                    } else {
                        None
                    };
                    if !dismissal::allows(reason, shared.dismissible, refusal, |reason| {
                        if let Some(callback) = &shared.on_dismiss_attempt {
                            callback(DismissAttemptDetails {
                                reason,
                                event: options.event.clone(),
                            });
                        }
                    }) {
                        return false;
                    }
                }
                true
            })),
        }));
        let on_open_change = change.map(|callback| {
            Rc::new(
                move |open, change: &mut popups::PopupOpenChangeDetails<'_, R>| {
                    let mut details = DialogOpenChangeDetails {
                        reason: change.reason.into(),
                        event: change.event.clone(),
                        source: change.source,
                        return_value: change.return_value.cloned(),
                        canceled: false,
                    };
                    callback(open, &mut details);
                    if details.canceled() {
                        change.cancel();
                    }
                },
            ) as Rc<popups::OnOpenChange<R>>
        });
        let on_payload_change = payload.map(|callback| {
            Rc::new(
                move |value: Option<&P>, details: &mut ChangeDetails<ChangeReason, InputEvent>| {
                    if dispatch(
                        &value,
                        EventDetails {
                            reason: details.reason.into(),
                            event: details.event.clone(),
                            source: details.source,
                        },
                        |value, details| callback(*value, details),
                    ) {
                        details.cancel();
                    }
                },
            ) as Rc<popups::OnPayloadChange<P>>
        });
        let options = PopupOptions {
            open: shared.open,
            on_open_change,
            modal: Some(modal),
            presentation: Some(if presentation == Presentation::Popover {
                Presentation::Dialog
            } else {
                presentation
            }),
            dismissible: Some(shared.dismissible),
            exit_duration,
            on_payload_change,
            on_open_change_complete: shared.on_open_change_complete,
            ..Default::default()
        };
        if initial {
            self.api
                .initialize_open(options.clone(), shared.default_open, window, cx);
        }
        self.api.configure(options, window, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dialog")))]
mod tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dialog")))]
mod agent_tests;
