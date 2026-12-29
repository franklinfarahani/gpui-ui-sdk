use crate::kernel::{
    ActionDetails, ActionResult, ChangeDetails, ChangeSource, EventDetails, InputEvent, dispatch,
};
use crate::page::{OVERLAYS, Overlays};
use gpui::{App, SharedString, Task, Window};
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fmt,
    ops::Bound::{Excluded, Unbounded},
    rc::{Rc, Weak},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// A toast's purpose and default lifetime.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToastType {
    /// A general notification.
    #[default]
    #[doc(alias = "default")]
    Default,
    /// A successful operation.
    #[doc(alias = "success")]
    Success,
    /// An assertive error.
    #[doc(alias = "error")]
    Error,
    /// An informational message.
    #[doc(alias = "info")]
    Info,
    /// A warning.
    #[doc(alias = "warning")]
    Warning,
    /// Work in progress.
    #[doc(alias = "loading")]
    Loading,
}

/// How urgently assistive technology announces a toast.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastPriority {
    /// Waits for a pause.
    Polite,
    /// Interrupts a running announcement.
    Assertive,
}

/// A finite or indefinite toast lifetime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastDuration {
    /// Visible for this long while its countdown is running.
    Timed(Duration),
    /// Stays until dismissed.
    Persistent,
}

/// Why a toast closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastDismissReason {
    /// The countdown elapsed.
    #[doc(alias = "timeout")]
    Timeout,
    /// The close or cancel button was pressed.
    #[doc(alias = "close-press")]
    ClosePress,
    /// Escape was pressed within the toast.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// A swipe crossed the dismissal threshold.
    #[doc(alias = "swipe")]
    Swipe,
    /// An action completed successfully.
    #[doc(alias = "action")]
    Action,
    /// The application requested dismissal.
    #[doc(alias = "imperative")]
    Imperative,
}

/// A cancelable dismissal proposal and the interaction that triggered it.
pub type ToastDismissDetails = ChangeDetails<ToastDismissReason, InputEvent>;

/// The interaction that initiated a toast button action.
pub type ToastActionDetails = ActionDetails;

type RunAction =
    dyn Fn(Option<InputEvent>, ToastActionDetails, &mut Window, &mut App) -> ActionOutcome;

/// A toast callback returning a synchronous, canceled or pending action.
#[derive(Clone)]
pub struct ToastActionHandler(Rc<RunAction>);

pub(super) enum ActionOutcome {
    Done,
    Canceled,
    Pending(std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), SharedString>>>>),
}

impl fmt::Debug for ToastActionHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToastActionHandler").finish_non_exhaustive()
    }
}

impl ToastActionHandler {
    /// Wraps a toast action. The first argument is the activating event, or
    /// `None` for an agent invocation without a native input event.
    #[must_use]
    pub fn new<R: ActionResult>(
        handler: impl Fn(Option<InputEvent>, ToastActionDetails, &mut Window, &mut App) -> R + 'static,
    ) -> Self {
        Self(Rc::new(
            move |event, details, window, cx| match crate::kernel::with_source(
                details.source,
                || handler(event, details, window, cx).into_pending(),
            ) {
                Ok(None) => ActionOutcome::Done,
                Ok(Some(work)) => ActionOutcome::Pending(work),
                Err(_) => ActionOutcome::Canceled,
            },
        ))
    }

    pub(super) fn run(
        &self,
        event: Option<InputEvent>,
        details: ToastActionDetails,
        window: &mut Window,
        cx: &mut App,
    ) -> ActionOutcome {
        self.0(event, details, window, cx)
    }
}

/// An action that can appear alongside a toast, such as Undo.
#[derive(Clone, Debug)]
pub struct ToastAction {
    /// The button or link's text.
    pub label: SharedString,
    /// Runs when the action is pressed.
    #[doc(alias = "onAction")]
    pub on_action: Option<ToastActionHandler>,
    /// A URL opened through GPUI.
    pub href: Option<SharedString>,
    /// Whether the action closes the toast on success. Defaults to true.
    pub dismiss: Option<bool>,
}

impl ToastAction {
    /// Creates an action button with a handler.
    #[must_use]
    pub fn new<R: ActionResult>(
        label: impl Into<SharedString>,
        handler: impl Fn(Option<InputEvent>, ToastActionDetails, &mut Window, &mut App) -> R + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            on_action: Some(ToastActionHandler::new(handler)),
            href: None,
            dismiss: None,
        }
    }
}

/// A button that closes the toast, such as Cancel.
#[derive(Clone, Debug)]
pub struct ToastCancel {
    /// The button's text.
    pub label: SharedString,
    /// Runs before a cancel press closes the toast.
    #[doc(alias = "onCancel")]
    pub on_cancel: Option<ToastActionHandler>,
}

/// A listener for a cancelable dismissal proposal.
#[derive(Clone)]
pub struct ToastDismissHandler(Rc<dyn Fn(&mut ToastDismissDetails)>);

impl fmt::Debug for ToastDismissHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToastDismissHandler")
            .finish_non_exhaustive()
    }
}

impl ToastDismissHandler {
    /// Creates a listener. Call `details.cancel()` to keep the toast.
    #[must_use]
    pub fn new(callback: impl Fn(&mut ToastDismissDetails) + 'static) -> Self {
        Self(Rc::new(callback))
    }
}

/// The data and options submitted when showing or updating a toast.
#[derive(Clone, Debug, Default)]
pub struct ToastOptions {
    /// Reuses a still-queued toast with this ID.
    pub id: Option<SharedString>,
    /// The main message.
    pub title: Option<SharedString>,
    /// Additional detail.
    pub description: Option<SharedString>,
    /// The toast's purpose and default priority.
    pub r#type: Option<ToastType>,
    /// The visible lifetime.
    pub duration: Option<ToastDuration>,
    /// How urgently the toast is announced.
    pub priority: Option<ToastPriority>,
    /// An action to show.
    pub action: Option<ToastAction>,
    /// A labeled dismissal.
    pub cancel: Option<ToastCancel>,
    /// Whether gestures such as a swipe or Escape can dismiss the toast.
    pub dismissible: Option<bool>,
    /// App data for rendering.
    pub data: Option<Rc<dyn Any>>,
    /// Receives dismissal proposals.
    #[doc(alias = "onDismiss")]
    pub on_dismiss: Option<ToastDismissHandler>,
}

impl ToastOptions {
    /// Uses the given text as the main message.
    #[must_use]
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: Some(title.into()),
            ..Self::default()
        }
    }
    /// Attaches cloneable application-rendered data.
    #[must_use]
    pub fn with_data<T: Any>(mut self, data: T) -> Self {
        self.data = Some(Rc::new(data));
        self
    }
}

impl From<SharedString> for ToastOptions {
    fn from(title: SharedString) -> Self {
        Self::new(title)
    }
}
impl From<String> for ToastOptions {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}
impl From<&str> for ToastOptions {
    fn from(title: &str) -> Self {
        Self::new(title.to_owned())
    }
}

/// A toast in the queue, including filled defaults.
#[derive(Clone, Debug)]
pub struct Toast {
    /// Unique within its toaster.
    pub id: SharedString,
    /// The main message.
    pub title: Option<SharedString>,
    /// Additional detail.
    pub description: Option<SharedString>,
    /// Its purpose.
    pub r#type: ToastType,
    /// The resolved lifetime.
    pub duration: ToastDuration,
    /// The resolved announcement priority.
    pub priority: ToastPriority,
    /// A button or link.
    pub action: Option<ToastAction>,
    /// A labeled dismissal.
    pub cancel: Option<ToastCancel>,
    /// Whether a swipe or Escape can dismiss the toast.
    pub dismissible: bool,
    /// App data for rendering.
    pub data: Option<Rc<dyn Any>>,
    /// Receives dismissal proposals.
    #[doc(alias = "onDismiss")]
    pub on_dismiss: Option<ToastDismissHandler>,
    /// Increases on updates so a region can restart the countdown.
    pub version: u64,
    /// Order of insertion.
    pub order: u64,
}

impl Toast {
    /// Borrows the application data as its original Rust type.
    #[must_use]
    pub fn data_as<T: Any>(&self) -> Option<&T> {
        self.data.as_ref()?.downcast_ref()
    }
}

/// Messages for a tracked task.
pub struct ToastPromiseMessages<T, E> {
    /// The message while the task is pending.
    pub loading: ToastOptions,
    /// Builds the replacement on success. Omit to dismiss on success.
    pub success: Option<Box<dyn FnOnce(T) -> ToastOptions>>,
    /// Builds the replacement on failure. Omit to dismiss on failure.
    pub error: Option<Box<dyn FnOnce(E) -> ToastOptions>>,
}

impl<T, E> fmt::Debug for ToastPromiseMessages<T, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToastPromiseMessages")
            .field("loading", &self.loading)
            .finish_non_exhaustive()
    }
}

/// Configures a toaster queue.
#[derive(Clone, Debug)]
pub struct ToasterOptions {
    /// The default lifetime for non-loading toasts.
    pub duration: ToastDuration,
    /// The overlay registry that owns automatically mounted regions.
    pub overlays: Overlays,
}

impl Default for ToasterOptions {
    fn default() -> Self {
        Self {
            duration: ToastDuration::Timed(Duration::from_secs(5)),
            overlays: OVERLAYS.with(Clone::clone),
        }
    }
}

struct Queue {
    options: ToasterOptions,
    duration: Cell<ToastDuration>,
    toasts: RefCell<Rc<Vec<Toast>>>,
    listeners: RefCell<BTreeMap<u64, Rc<dyn Fn()>>>,
    placed: Cell<usize>,
    mounted: RefCell<Option<String>>,
}

/// A shareable queue of toasts.
#[derive(Clone)]
pub struct Toaster(Rc<Queue>);

impl fmt::Debug for Toaster {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Toaster")
            .field("toasts", &self.toasts())
            .finish_non_exhaustive()
    }
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_ORDER: AtomicU64 = AtomicU64::new(1);

/// Creates a queue for a toast region.
#[doc(alias = "createToaster")]
#[must_use]
pub fn create_toaster(options: ToasterOptions) -> Toaster {
    Toaster(Rc::new(Queue {
        duration: Cell::new(options.duration),
        options,
        toasts: Default::default(),
        listeners: Default::default(),
        placed: Cell::new(0),
        mounted: Default::default(),
    }))
}

thread_local! {
    static SHARED: Toaster = create_toaster(ToasterOptions::default());
}

/// Returns the UI thread's shared toaster, with typed methods such as `success`.
#[must_use]
pub fn shared_toaster() -> Toaster {
    SHARED.with(Clone::clone)
}

/// Shows a toast on the UI thread's shared queue.
pub fn toast(message: impl Into<ToastOptions>) -> SharedString {
    shared_toaster().show(message)
}

impl Toaster {
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "toast")))]
    pub(super) fn set_default_duration(&self, duration: Duration) {
        self.0.duration.set(ToastDuration::Timed(duration));
    }

    /// Enqueues a toast or updates an existing matching ID.
    pub fn show(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.add(message.into(), None).0
    }

    fn typed(&self, message: impl Into<ToastOptions>, r#type: ToastType) -> SharedString {
        self.add(
            ToastOptions {
                r#type: Some(r#type),
                ..message.into()
            },
            None,
        )
        .0
    }

    /// Enqueues a success toast.
    pub fn success(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.typed(message, ToastType::Success)
    }

    /// Enqueues an error toast.
    pub fn error(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.typed(message, ToastType::Error)
    }

    /// Enqueues an informational toast.
    pub fn info(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.typed(message, ToastType::Info)
    }

    /// Enqueues a warning toast.
    pub fn warning(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.typed(message, ToastType::Warning)
    }

    /// Enqueues a loading toast.
    pub fn loading(&self, message: impl Into<ToastOptions>) -> SharedString {
        self.typed(message, ToastType::Loading)
    }

    /// Shows a loading toast and updates it after the task settles.
    pub fn promise<T: 'static, E: 'static>(
        &self,
        task: Task<Result<T, E>>,
        messages: ToastPromiseMessages<T, E>,
        cx: &mut App,
    ) -> SharedString {
        let (id, order) = self.add(
            ToastOptions {
                r#type: Some(ToastType::Loading),
                ..messages.loading
            },
            Some(cx),
        );
        let watched = id.clone();
        let queue = Rc::downgrade(&self.0);
        cx.spawn(async move |_| {
            let result = task.await;
            let Some(queue) = queue.upgrade().map(Toaster) else {
                return;
            };
            let is_current = || {
                queue
                    .toasts()
                    .iter()
                    .any(|toast| toast.id == watched && toast.order == order)
            };
            if !is_current() {
                return;
            }
            let message = match result {
                Ok(value) => messages
                    .success
                    .map(|build| (ToastType::Success, build(value))),
                Err(error) => messages.error.map(|build| (ToastType::Error, build(error))),
            };
            if !is_current() {
                return;
            }
            if let Some((r#type, options)) = message {
                queue.update(
                    &watched,
                    ToastOptions {
                        r#type: Some(r#type),
                        ..options
                    },
                );
            } else {
                queue.dismiss(Some(&watched));
            }
        })
        .detach();
        id
    }

    fn complete(&self, options: ToastOptions, previous: Option<&Toast>) -> Toast {
        let r#type = options
            .r#type
            .or(previous.map(|toast| toast.r#type))
            .unwrap_or_default();
        let same_type = previous.filter(|toast| toast.r#type == r#type);
        Toast {
            id: options
                .id
                .or_else(|| previous.map(|toast| toast.id.clone()))
                .unwrap_or_else(|| {
                    loop {
                        let id: SharedString =
                            format!("toast-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed)).into();
                        if !self.toasts().iter().any(|toast| toast.id == id) {
                            break id;
                        }
                    }
                }),
            title: options
                .title
                .or_else(|| previous.and_then(|toast| toast.title.clone())),
            description: options
                .description
                .or_else(|| previous.and_then(|toast| toast.description.clone())),
            r#type,
            duration: options
                .duration
                .or(same_type.map(|toast| toast.duration))
                .unwrap_or(if r#type == ToastType::Loading {
                    ToastDuration::Persistent
                } else {
                    self.0.duration.get()
                }),
            priority: options
                .priority
                .or(same_type.map(|toast| toast.priority))
                .unwrap_or(if r#type == ToastType::Error {
                    ToastPriority::Assertive
                } else {
                    ToastPriority::Polite
                }),
            action: options
                .action
                .or_else(|| previous.and_then(|toast| toast.action.clone())),
            cancel: options
                .cancel
                .or_else(|| previous.and_then(|toast| toast.cancel.clone())),
            dismissible: options
                .dismissible
                .or(previous.map(|toast| toast.dismissible))
                .unwrap_or(true),
            data: options
                .data
                .or_else(|| previous.and_then(|toast| toast.data.clone())),
            on_dismiss: options
                .on_dismiss
                .or_else(|| previous.and_then(|toast| toast.on_dismiss.clone())),
            version: previous.map_or(1, |toast| toast.version + 1),
            order: previous.map_or_else(
                || NEXT_ORDER.fetch_add(1, Ordering::Relaxed),
                |toast| toast.order,
            ),
        }
    }

    fn add(&self, options: ToastOptions, cx: Option<&mut App>) -> (SharedString, u64) {
        if let Some(id) = options.id.as_ref()
            && let Some((id, order)) = self
                .toasts()
                .iter()
                .find(|toast| &toast.id == id)
                .map(|toast| (toast.id.clone(), toast.order))
        {
            self.update(&id, options);
            return (id, order);
        }
        let toast = self.complete(options, None);
        let id = toast.id.clone();
        let order = toast.order;
        Rc::make_mut(&mut self.0.toasts.borrow_mut()).insert(0, toast);
        self.mount_host(cx);
        self.notify();
        (id, order)
    }

    /// Updates a toast still in the queue and restarts its countdown.
    pub fn update(&self, id: &str, message: impl Into<ToastOptions>) -> bool {
        let snapshot = self.toasts();
        let Some(index) = snapshot.iter().position(|toast| toast.id.as_ref() == id) else {
            return false;
        };
        let toast = self.complete(
            ToastOptions {
                id: None,
                ..message.into()
            },
            Some(&snapshot[index]),
        );
        Rc::make_mut(&mut self.0.toasts.borrow_mut())[index] = toast;
        self.notify();
        true
    }

    /// Dismisses one toast by ID, or all toasts when the ID is omitted.
    pub fn dismiss(&self, id: Option<&str>) {
        for toast in self
            .toasts()
            .iter()
            .filter(|toast| id.is_none_or(|id| id == toast.id.as_ref()))
        {
            self.close(
                &toast.id,
                ToastDismissReason::Imperative,
                None,
                crate::kernel::Cause::current()
                    .source
                    .unwrap_or(ChangeSource::Programmatic),
            );
        }
    }

    /// The current queue snapshot, newest first.
    #[must_use]
    pub fn toasts(&self) -> Rc<Vec<Toast>> {
        self.0.toasts.borrow().clone()
    }

    /// Registers a queue listener and returns its unsubscribe function.
    pub fn subscribe<F: Fn() + 'static>(&self, listener: F) -> impl Fn() + use<F> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.0.listeners.borrow_mut().insert(id, Rc::new(listener));
        let queue = Rc::downgrade(&self.0);
        move || {
            if let Some(queue) = queue.upgrade() {
                let removed = queue.listeners.borrow_mut().remove(&id);
                drop(removed);
            }
        }
    }

    fn notify(&self) {
        // Core visits live subscribers in registration order, including
        // subscribers added by an earlier callback in the same notification.
        let mut previous = 0;
        loop {
            let next = self
                .0
                .listeners
                .borrow()
                .range((Excluded(previous), Unbounded))
                .next()
                .map(|(&id, listener)| (id, Rc::clone(listener)));
            let Some((id, listener)) = next else {
                break;
            };
            previous = id;
            listener();
        }
    }

    pub(super) fn close(
        &self,
        id: &str,
        reason: ToastDismissReason,
        event: Option<InputEvent>,
        source: ChangeSource,
    ) -> bool {
        let snapshot = self.toasts();
        let Some(toast) = snapshot.iter().find(|toast| toast.id.as_ref() == id) else {
            return false;
        };
        if toast.on_dismiss.as_ref().is_some_and(|listener| {
            dispatch(
                toast,
                EventDetails {
                    reason,
                    event,
                    source,
                },
                |_, details| listener.0(details),
            )
        }) {
            return false;
        }
        Rc::make_mut(&mut self.0.toasts.borrow_mut()).retain(|candidate| {
            candidate.order != toast.order || candidate.version != toast.version
        });
        self.notify();
        true
    }

    fn mount_host(&self, _cx: Option<&mut App>) {
        if self.0.placed.get() != 0 || self.0.mounted.borrow().is_some() {
            return;
        }
        let registry = &self.0.options.overlays;
        let _id =
            registry.mount_before_notify("toaster", HostedToaster(Rc::downgrade(&self.0)), |id| {
                *self.0.mounted.borrow_mut() = Some(id.to_owned())
            });
        #[cfg(debug_assertions)]
        if let Some(cx) = _cx {
            let queue = Rc::downgrade(&self.0);
            registry.check_host(
                "toaster",
                _id,
                move || queue.upgrade().is_some_and(|queue| queue.placed.get() > 0),
                cx,
            );
        }
    }

    pub(super) fn same_queue(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        if let Some(id) = self.mounted.get_mut().take() {
            self.options.overlays.unmount(&id);
        }
    }
}

/// Overlay entry data for an automatically rendered toast queue.
#[derive(Clone, Debug)]
pub struct HostedToaster(Weak<Queue>);

impl HostedToaster {
    /// Returns the queue if its owner is still present.
    #[must_use]
    pub fn toaster(&self) -> Option<Toaster> {
        self.0.upgrade().map(Toaster)
    }
}

/// The toaster operations used by region adapters.
#[derive(Clone, Debug)]
pub struct ToasterInternals(Toaster);

/// Gets the internal operations for a toaster.
#[doc(alias = "toasterInternals")]
#[must_use]
pub fn toaster_internals(toaster: &Toaster) -> ToasterInternals {
    ToasterInternals(toaster.clone())
}

impl ToasterInternals {
    /// Closes a toast for a particular reason, unless a listener vetoes it.
    #[must_use]
    pub fn close(
        &self,
        id: &str,
        reason: ToastDismissReason,
        event: Option<InputEvent>,
        source: ChangeSource,
    ) -> bool {
        self.0.close(id, reason, event, source)
    }

    /// Tracks an app-placed region until the returned handle is dropped.
    #[doc(alias = "attachRegion")]
    #[must_use]
    pub fn attach_region(&self, placed: bool) -> ToastRegionAttachment {
        if placed {
            self.0.0.placed.set(self.0.0.placed.get() + 1);
            self.0.notify();
        }
        ToastRegionAttachment(placed.then(|| Rc::downgrade(&self.0.0)))
    }

    /// Whether an app-placed region is responsible for rendering these toasts.
    #[doc(alias = "hasPlacedRegion")]
    #[must_use]
    pub fn has_placed_region(&self) -> bool {
        self.0.0.placed.get() > 0
    }
}

/// Registration of a placed toast region.
#[derive(Debug)]
pub struct ToastRegionAttachment(Option<Weak<Queue>>);

impl Drop for ToastRegionAttachment {
    fn drop(&mut self) {
        if let Some(queue) = self.0.as_ref().and_then(Weak::upgrade) {
            queue.placed.set(queue.placed.get() - 1);
            Toaster(queue).notify();
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toast")))]
mod tests;
