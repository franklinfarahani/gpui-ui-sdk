use super::{Store, primitive::is_destroying};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// The event associated with each reason in `foundation/kernel/details.ts`.
/// Each constructor accepts the native event for that reason. Reasons without
/// an event take no argument. Mixed event families use [`InputEvent`].
///
/// ```
/// # use gpui_ui_sdk::kernel::{ChangeReason, ReasonVocabulary};
/// let details = ReasonVocabulary::escape_key(None);
/// assert_eq!(details.reason, ChangeReason::EscapeKey);
/// ```
#[derive(Debug)]
pub struct ReasonVocabulary;

macro_rules! reasons {
    ($($(#[$alias:meta])* $name:ident => $variant:ident, $wire:literal $(, $event:ty, $source:expr)?;)*) => {
        /// Shared reasons for a primitive interaction. Custom primitives can use their own reason type.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum ChangeReason {
            $(
                #[doc = concat!("The `", $wire, "` reason.")]
                #[doc(alias = $wire)]
                $variant,
            )*
        }

        impl ChangeReason {
            /// The upstream spelling of this reason.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self { $( Self::$variant => $wire, )* }
            }
        }

        impl ReasonVocabulary {
            $(reasons!(@constructor $(#[$alias])* $name, $variant, $wire $(, $event, $source)?);)*
        }
    };
    (@constructor $(#[$alias:meta])* $name:ident, $variant:ident, $wire:literal, $event:ty, $source:expr) => {
        #[doc = concat!("An interaction caused by `", $wire, "`.")]
        $(#[$alias])*
        #[must_use]
        pub fn $name(event: Option<$event>) -> EventDetails<ChangeReason, $event> {
            let reason = ChangeReason::$variant;
            let source = reason.source(event.as_ref().map($source), Cause::default());
            EventDetails { reason, event, source }
        }
    };
    (@constructor $(#[$alias:meta])* $name:ident, $variant:ident, $wire:literal) => {
        #[doc = concat!("An interaction caused by `", $wire, "`.")]
        $(#[$alias])*
        #[must_use]
        pub fn $name() -> EventDetails<ChangeReason> {
            let reason = ChangeReason::$variant;
            EventDetails { reason, event: None, source: reason.source(None, Cause::default()) }
        }
    };
}

reasons! {
    #[doc(alias = "accessibility-adjust")]
    accessibility_adjust => AccessibilityAdjust, "accessibility-adjust", InputEvent, InputEvent::source;
    action => Action, "action", InputEvent, InputEvent::source;
    #[doc(alias = "anchor-hidden")]
    anchor_hidden => AnchorHidden, "anchor-hidden";
    back => Back, "back", InputEvent, InputEvent::source;
    #[doc(alias = "caret-move")]
    caret_move => CaretMove, "caret-move", InputEvent, InputEvent::source;
    #[doc(alias = "clear-press")]
    clear_press => ClearPress, "clear-press", InputEvent, InputEvent::source;
    #[doc(alias = "close-press")]
    close_press => ClosePress, "close-press", InputEvent, InputEvent::source;
    collapse => Collapse, "collapse", InputEvent, InputEvent::source;
    #[doc(alias = "content-resize")]
    content_resize => ContentResize, "content-resize";
    cut => Cut, "cut", InputEvent, InputEvent::source;
    #[doc(alias = "decrement-press")]
    decrement_press => DecrementPress, "decrement-press", InputEvent, InputEvent::source;
    drag => Drag, "drag", InputEvent, InputEvent::source;
    drop => Drop, "drop", InputEvent, InputEvent::source;
    #[doc(alias = "escape-key")]
    escape_key => EscapeKey, "escape-key", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "find-in-page")]
    find_in_page => FindInPage, "find-in-page", InputEvent, InputEvent::source;
    #[doc(alias = "first-press")]
    first_press => FirstPress, "first-press", InputEvent, InputEvent::source;
    #[doc(alias = "focus-in")]
    focus_in => FocusIn, "focus-in", InputEvent, InputEvent::source;
    #[doc(alias = "focus-out")]
    focus_out => FocusOut, "focus-out", InputEvent, InputEvent::source;
    #[doc(alias = "form-submit")]
    form_submit => FormSubmit, "form-submit", InputEvent, InputEvent::source;
    #[doc(alias = "handle-key")]
    handle_key => HandleKey, "handle-key", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "handle-press")]
    handle_press => HandlePress, "handle-press", InputEvent, InputEvent::source;
    #[doc(alias = "handle-reset")]
    handle_reset => HandleReset, "handle-reset", InputEvent, InputEvent::source;
    #[doc(alias = "history-key")]
    history_key => HistoryKey, "history-key", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "image-error")]
    image_error => ImageError, "image-error", InputEvent, InputEvent::source;
    #[doc(alias = "image-load")]
    image_load => ImageLoad, "image-load", InputEvent, InputEvent::source;
    imperative => Imperative, "imperative";
    #[doc(alias = "increment-press")]
    increment_press => IncrementPress, "increment-press", InputEvent, InputEvent::source;
    #[doc(alias = "input-change")]
    input_change => InputChange, "input-change", InputEvent, InputEvent::source;
    #[doc(alias = "input-commit")]
    input_commit => InputCommit, "input-commit", InputEvent, InputEvent::source;
    #[doc(alias = "item-hover")]
    item_hover => ItemHover, "item-hover", InputEvent, InputEvent::source;
    #[doc(alias = "item-press")]
    item_press => ItemPress, "item-press", InputEvent, InputEvent::source;
    #[doc(alias = "item-removed")]
    item_removed => ItemRemoved, "item-removed";
    #[doc(alias = "last-press")]
    last_press => LastPress, "last-press", InputEvent, InputEvent::source;
    #[doc(alias = "link-press")]
    link_press => LinkPress, "link-press", InputEvent, InputEvent::source;
    #[doc(alias = "list-navigation")]
    list_navigation => ListNavigation, "list-navigation", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "move-key")]
    move_key => MoveKey, "move-key", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "next-press")]
    next_press => NextPress, "next-press", InputEvent, InputEvent::source;
    #[doc(alias = "outside-press")]
    outside_press => OutsidePress, "outside-press", InputEvent, InputEvent::source;
    #[doc(alias = "preset-press")]
    preset_press => PresetPress, "preset-press";
    #[doc(alias = "page-hide")]
    page_hide => PageHide, "page-hide", InputEvent, InputEvent::source;
    #[doc(alias = "parent-close")]
    parent_close => ParentClose, "parent-close";
    paste => Paste, "paste", InputEvent, InputEvent::source;
    picker => Picker, "picker", InputEvent, InputEvent::source;
    press => Press, "press", InputEvent, InputEvent::source;
    #[doc(alias = "previous-press")]
    previous_press => PreviousPress, "previous-press", InputEvent, InputEvent::source;
    redo => Redo, "redo", InputEvent, InputEvent::source;
    #[doc(alias = "remove-press")]
    remove_press => RemovePress, "remove-press", InputEvent, InputEvent::source;
    reset => Reset, "reset";
    resize => Resize, "resize";
    restore => Restore, "restore";
    scroll => Scroll, "scroll", InputEvent, InputEvent::source;
    scrub => Scrub, "scrub", InputEvent, InputEvent::source;
    shortcut => Shortcut, "shortcut", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "src-change")]
    src_change => SrcChange, "src-change";
    #[doc(alias = "step-key")]
    step_key => StepKey, "step-key", gpui::KeyDownEvent, |_| ChangeSource::Keyboard;
    #[doc(alias = "storage-sync")]
    storage_sync => StorageSync, "storage-sync", InputEvent, InputEvent::source;
    #[doc(alias = "submenu-switch")]
    submenu_switch => SubmenuSwitch, "submenu-switch", InputEvent, InputEvent::source;
    swipe => Swipe, "swipe", InputEvent, InputEvent::source;
    timeout => Timeout, "timeout";
    #[doc(alias = "toggle-press")]
    toggle_press => TogglePress, "toggle-press", InputEvent, InputEvent::source;
    #[doc(alias = "track-press")]
    track_press => TrackPress, "track-press", InputEvent, InputEvent::source;
    #[doc(alias = "trigger-focus")]
    trigger_focus => TriggerFocus, "trigger-focus", InputEvent, InputEvent::source;
    #[doc(alias = "trigger-hover")]
    trigger_hover => TriggerHover, "trigger-hover", InputEvent, InputEvent::source;
    #[doc(alias = "trigger-press")]
    trigger_press => TriggerPress, "trigger-press", InputEvent, InputEvent::source;
    #[doc(alias = "trigger-release")]
    trigger_release => TriggerRelease, "trigger-release", InputEvent, InputEvent::source;
    undo => Undo, "undo", InputEvent, InputEvent::source;
    unmount => Unmount, "unmount";
    wheel => Wheel, "wheel", gpui::ScrollEvent, |_| ChangeSource::Mouse;
    #[doc(alias = "window-blur")]
    window_blur => WindowBlur, "window-blur", InputEvent, InputEvent::source;
}

impl ChangeReason {
    /// Resolves this reason using the native event and an explicitly propagated cause.
    #[must_use]
    pub fn source(self, event: Option<ChangeSource>, cause: Cause) -> ChangeSource {
        let cause = if cause.source.is_some() {
            cause
        } else {
            Cause::current()
        };
        if cause.source == Some(ChangeSource::Agent) {
            return cause.acting_for.unwrap_or(ChangeSource::Agent);
        }
        if matches!(
            self,
            Self::ImageLoad
                | Self::ImageError
                | Self::Imperative
                | Self::ItemRemoved
                | Self::Unmount
                | Self::Reset
                | Self::Restore
                | Self::Timeout
                | Self::Resize
                | Self::PageHide
        ) {
            return ChangeSource::Programmatic;
        }
        match event {
            Some(ChangeSource::Programmatic) | None => {
                cause.source.unwrap_or(ChangeSource::Programmatic)
            }
            Some(source) => source,
        }
    }
}

/// How an interaction was initiated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeSource {
    /// A mouse or trackpad.
    #[doc(alias = "mouse")]
    Mouse,
    /// A finger on a touchscreen.
    #[doc(alias = "touch")]
    Touch,
    /// A pen or stylus.
    #[doc(alias = "pen")]
    Pen,
    /// A keyboard.
    #[doc(alias = "keyboard")]
    Keyboard,
    /// A virtual input, such as assistive technology.
    #[doc(alias = "virtual")]
    Virtual,
    /// A direct call or an automatic update.
    #[doc(alias = "programmatic")]
    Programmatic,
    /// An agent.
    #[doc(alias = "agent")]
    Agent,
}

/// The source carried into a cascade, including calls an agent makes on someone's behalf.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Cause {
    /// The source of the parent operation.
    pub source: Option<ChangeSource>,
    /// The reported source when an agent acts on someone's behalf.
    pub acting_for: Option<ChangeSource>,
}

thread_local! {
    static CURRENT_CAUSE: Cell<Cause> = const { Cell::new(Cause {
        source: None,
        acting_for: None,
    }) };
}

impl Cause {
    /// Returns the cause carried by the currently running interaction callback.
    #[must_use]
    pub fn current() -> Self {
        CURRENT_CAUSE.get()
    }

    /// Runs related work with this cause, restoring the outer cause on exit.
    pub fn run<T>(self, run: impl FnOnce() -> T) -> T {
        struct Restore(Cause);

        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT_CAUSE.set(self.0);
            }
        }

        let _restore = Restore(CURRENT_CAUSE.replace(self));
        run()
    }

    /// Carries an interaction's reported source forward to an operation it caused.
    pub fn from_interaction<R, E>(details: &EventDetails<R, E>) -> Self {
        Self {
            source: Some(details.source),
            acting_for: None,
        }
    }
}

/// Runs a callback in the initiating interaction, restoring the outer cause
/// even if the callback unwinds. Pass `None` to clear the current source.
#[doc(alias = "withSource")]
pub fn with_source<T>(source: impl Into<Option<ChangeSource>>, run: impl FnOnce() -> T) -> T {
    Cause {
        source: source.into(),
        ..Cause::current()
    }
    .run(run)
}

/// The GPUI event behind an interaction.
#[derive(Clone, Debug)]
pub enum InputEvent {
    /// A key went down.
    Key(gpui::KeyDownEvent),
    /// A click or a tap.
    Click(gpui::ClickEvent),
    /// A mouse button went down.
    MouseDown(gpui::MouseDownEvent),
    /// A mouse button went up.
    MouseUp(gpui::MouseUpEvent),
    /// The pointer moved.
    MouseMove(gpui::MouseMoveEvent),
    /// A long press recognized from a touch, with both the origin and current position.
    LongPress(gpui::LongPressEvent),
    /// A direct touch drag, including a swipe.
    TouchDrag(gpui::TouchDragEvent),
    /// Wheel or trackpad scrolling.
    Scroll(gpui::ScrollEvent),
    /// A two-finger zoom gesture.
    Pinch(gpui::PinchEvent),
}

impl InputEvent {
    // GPUI also generates a mouse click for a tap. Keep the touch source
    // when forwarding that click through a second primitive.
    pub(crate) fn from_click(event: &gpui::ClickEvent, source: ChangeSource) -> Self {
        if matches!(event, gpui::ClickEvent::Mouse(_)) && source == ChangeSource::Touch {
            Self::Click(gpui::ClickEvent::Touch(gpui::TouchClickEvent {
                position: event.position(),
                tap_count: event.click_count(),
                long_press: false,
            }))
        } else {
            Self::Click(event.clone())
        }
    }

    /// What made the event.
    #[must_use]
    pub fn source(&self) -> ChangeSource {
        match self {
            Self::Key(_) | Self::Click(gpui::ClickEvent::Keyboard(_)) => ChangeSource::Keyboard,
            Self::Click(gpui::ClickEvent::Touch(_))
            | Self::LongPress(_)
            | Self::TouchDrag(_)
            | Self::Pinch(_) => ChangeSource::Touch,
            _ => ChangeSource::Mouse,
        }
    }
}

/// Optional overrides supplied to a primitive operation.
#[derive(Clone, Debug)]
pub struct ChangeOptions<R = ChangeReason, E = InputEvent> {
    /// Replaces the operation's default reason.
    pub reason: Option<R>,
    /// Native event that initiated the operation.
    pub event: Option<E>,
}

impl<R, E> Default for ChangeOptions<R, E> {
    fn default() -> Self {
        Self {
            reason: None,
            event: None,
        }
    }
}

impl ChangeOptions {
    /// Supplies the operation's default reason and resolves the input source.
    #[must_use]
    pub fn resolve(self, default: ChangeReason) -> EventDetails<ChangeReason, InputEvent> {
        let reason = self.reason.unwrap_or(default);
        let source = reason.source(
            self.event.as_ref().map(InputEvent::source),
            Cause::default(),
        );
        EventDetails {
            reason,
            event: self.event,
            source,
        }
    }
}

/// Provenance shared by change and commit listeners.
#[derive(Clone, Debug)]
pub struct EventDetails<R, E = ()> {
    /// The primitive's reason for the interaction.
    pub reason: R,
    /// The native event, if there is one.
    pub event: Option<E>,
    /// How the interaction began.
    pub source: ChangeSource,
}

/// Information passed to a callback when an interaction finishes.
pub type CommitDetails<R, E = ()> = EventDetails<R, E>;

/// A cancelable proposal. The owner of a controlled field may still apply its own value.
#[derive(Clone, Debug)]
pub struct ChangeDetails<R, E = ()> {
    /// The provenance of this proposal.
    pub interaction: EventDetails<R, E>,
    canceled: bool,
}

impl<R, E> ChangeDetails<R, E> {
    /// Vetoes the proposed change.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// Whether the callback vetoed the proposal.
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}

// `details.reason` reads as it does upstream.
impl<R, E> std::ops::Deref for ChangeDetails<R, E> {
    type Target = EventDetails<R, E>;

    fn deref(&self) -> &Self::Target {
        &self.interaction
    }
}

/// A text proposal, including whether an input method is composing it.
#[derive(Clone, Debug)]
pub struct TextChangeDetails<R = ChangeReason, E = InputEvent> {
    /// What prompted this edit.
    pub reason: R,
    /// The event behind the edit, when available.
    pub event: Option<E>,
    /// How the interaction began.
    pub source: ChangeSource,
    /// Whether the input method still has marked text.
    pub composing: bool,
    canceled: bool,
}

impl<R, E> TextChangeDetails<R, E> {
    pub(crate) fn dispatch(
        interaction: EventDetails<R, E>,
        composing: bool,
        callback: impl FnOnce(&mut Self),
    ) -> bool {
        let EventDetails {
            reason,
            event,
            source,
        } = interaction;
        let mut details = Self {
            reason,
            event,
            source,
            composing,
            canceled: false,
        };
        with_source(source, || callback(&mut details));
        details.canceled
    }

    /// Vetoes the proposed edit.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// Whether the listener vetoed this edit.
    #[must_use]
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}

/// Runs a cancelable non-state callback and returns whether it was vetoed.
pub fn dispatch<T: ?Sized, R, E>(
    value: &T,
    interaction: EventDetails<R, E>,
    callback: impl FnOnce(&T, &mut ChangeDetails<R, E>),
) -> bool {
    let mut details = ChangeDetails {
        interaction,
        canceled: false,
    };
    with_source(details.interaction.source, || callback(value, &mut details));
    details.canceled()
}

/// Creates the writer for a single field. Keep one writer per field per primitive.
/// The field accessors select the value type. The callback selects its reasons.
///
/// ```
/// # use gpui_ui_sdk::kernel::*;
/// let store = Store::new(false, []);
/// let open = create_change(store, "open", |s| s, |s, next| *s = next);
/// assert!(open.request(true, ReasonVocabulary::trigger_press(None), |_, _| {}));
/// assert!(open.get());
/// ```
///
/// A boolean field cannot receive a string.
/// ```compile_fail
/// # use gpui_ui_sdk::kernel::*;
/// let open = create_change(Store::new(false, []), "open", |s| s, |s, next| *s = next);
/// open.request("yes", ReasonVocabulary::timeout(), |_, _| {});
/// ```
#[doc(alias = "createChange")]
pub fn create_change<S, K, T>(
    store: Store<S, K>,
    key: K,
    read: fn(&S) -> &T,
    write: fn(&mut S, T),
) -> Change<S, K, T> {
    Change {
        store,
        key,
        read,
        write,
        channel: RefCell::new(Channel {
            sequence: 0,
            control_revision: 0,
            controlled: false,
            pending: None,
            #[cfg(debug_assertions)]
            warning: None,
            active: Vec::new(),
        }),
    }
}

/// A typed writer for one field of a primitive's store.
#[derive(Debug)]
pub struct Change<S, K, T> {
    store: Store<S, K>,
    key: K,
    read: fn(&S) -> &T,
    write: fn(&mut S, T),
    channel: RefCell<Channel<T>>,
}

#[derive(Debug)]
struct Channel<T> {
    sequence: u64,
    control_revision: u64,
    controlled: bool,
    pending: Option<(T, ChangeSource)>,
    #[cfg(debug_assertions)]
    warning: Option<super::Subscription>,
    active: Vec<Proposal<T>>,
}

#[derive(Debug)]
struct Proposal<T> {
    value: Rc<T>,
    sequence: u64,
    revision: u64,
    source: ChangeSource,
}

struct Active<'a, T>(&'a RefCell<Channel<T>>);

impl<T> Drop for Active<'_, T> {
    fn drop(&mut self) {
        self.0.borrow_mut().active.pop();
    }
}

impl<S: Clone + PartialEq + 'static, K: Clone + PartialEq + 'static, T: Clone + PartialEq>
    Change<S, K, T>
{
    /// Reads the value currently displayed.
    pub fn get(&self) -> T {
        (self.read)(&self.store.get()).clone()
    }

    /// Enables controlled mode and applies the owner's value, or releases control
    /// on `None`. A matching reply consumes the proposal and returns its source.
    pub fn sync(&self, controlled: Option<T>) -> Option<ChangeSource> {
        self.sync_with(controlled, self.write)
    }

    /// Apply fields derived from the owner's value in the same delivered write.
    pub(crate) fn sync_with(
        &self,
        controlled: Option<T>,
        write: fn(&mut S, T),
    ) -> Option<ChangeSource> {
        self.accept_controlled(controlled, |value| {
            self.store
                .update(vec![self.key.clone()], true, |state| write(state, value));
        })
    }

    /// Accept the control mode and source before a primitive lands its own
    /// projected patch. Writing the raw option again would undo derivations.
    pub(crate) fn sync_projected(&self, controlled: Option<T>) -> Option<ChangeSource> {
        self.accept_controlled(controlled, |_| {})
    }

    fn accept_controlled(
        &self,
        controlled: Option<T>,
        apply: impl FnOnce(T),
    ) -> Option<ChangeSource> {
        let previous = self.store.held();
        let previous = (self.read)(&previous);
        let mut channel = self.channel.borrow_mut();
        if channel.controlled == controlled.is_some()
            && controlled.as_ref().is_none_or(|value| value == previous)
        {
            return None;
        }
        // A controlled owner can reply inside the callback, before the
        // proposal becomes pending. Only the current request owns that reply.
        let immediate = channel
            .active
            .last()
            .filter(|request| {
                channel.controlled
                    && request.sequence == channel.sequence
                    && request.revision == channel.control_revision
                    && controlled.as_ref() == Some(request.value.as_ref())
            })
            .map(|request| request.source);
        channel.control_revision += 1;
        channel.controlled = controlled.is_some();
        #[cfg(debug_assertions)]
        {
            channel.warning = None;
        }
        let pending = channel.pending.take();
        drop(channel);
        let value = controlled?;
        let source = immediate.or_else(|| {
            pending
                .filter(|(asked, _)| asked == &value)
                .map(|(_, source)| source)
        });
        apply(value);
        source
    }

    /// Proposes a change. No-op proposals skip the callback. A different nested
    /// proposal supersedes the outer write, and a controlled write waits for `sync`.
    pub fn request<R, E>(
        &self,
        value: T,
        interaction: EventDetails<R, E>,
        callback: impl FnOnce(&T, &mut ChangeDetails<R, E>),
    ) -> bool {
        self.request_with_effect(value, interaction, callback, || {})
    }

    // The public return value reports cancellation. Only the winning proposal
    // can supply metadata for the pending owner reply or the store write.
    pub(crate) fn request_with_effect<R, E>(
        &self,
        value: T,
        interaction: EventDetails<R, E>,
        callback: impl FnOnce(&T, &mut ChangeDetails<R, E>),
        effect: impl FnOnce(),
    ) -> bool {
        self.request_with(
            value,
            interaction.source,
            |value| dispatch(value, interaction, callback),
            effect,
        )
    }

    // Component writers have a native executor and a named option. Bare store
    // writers have neither. Only an accepted, still-pending request starts a timer.
    pub(crate) fn request_for<P: super::Primitive<State = S, Key = K>, E>(
        &self,
        context: &super::PrimitiveContext<P>,
        name: &'static str,
        value: T,
        interaction: EventDetails<ChangeReason, E>,
        cx: &mut gpui::App,
        callback: impl FnOnce(&T, &mut ChangeDetails<ChangeReason, E>, &mut gpui::App),
    ) -> bool
    where
        T: 'static,
    {
        #[cfg(debug_assertions)]
        let (reason, sequence) = (interaction.reason, self.channel.borrow().sequence);
        #[cfg(not(debug_assertions))]
        let _ = (context, name);
        let changed = self.request(value, interaction, |value, details| {
            callback(value, details, cx)
        });
        #[cfg(debug_assertions)]
        if changed && super::dev::enabled() {
            use super::dev::events::{CONTROLLED_WAIT, warn_open_unchanged};
            let mut channel = self.channel.borrow_mut();
            if channel.sequence == sequence + 1
                && let Some((asked, source)) = &channel.pending
            {
                let open = match (name, (asked as &dyn std::any::Any).downcast_ref::<bool>()) {
                    ("open", Some(open)) => Some(*open),
                    _ => None,
                };
                let source = *source;
                let id = context.id().clone();
                let alive = context.alive();
                let timer = cx.background_executor().timer(CONTROLLED_WAIT);
                let task = cx.spawn(async move |_| {
                    timer.await;
                    if alive() {
                        if let Some(open) = open {
                            warn_open_unchanged(P::LABEL, &id, open, reason, source);
                        } else {
                            let source = format!("{source:?}").to_lowercase();
                            super::warn(
                                format_args!(
                                    "asked for a change to `{name}` (`{}`, `{source}`), and `{name}` stayed unchanged. \
                                     Update it in the change callback or call `details.cancel()` there to refuse.",
                                    reason.as_str()
                                ),
                                Some((P::LABEL, Some(&id))),
                            );
                        }
                    }
                });
                channel.warning = Some(super::Subscription::new(move || drop(task)));
            }
        }
        changed
    }

    /// Proposes a text edit with the native input method's composition state.
    pub fn request_text<R, E>(
        &self,
        value: T,
        interaction: EventDetails<R, E>,
        composing: bool,
        callback: impl FnOnce(&T, &mut TextChangeDetails<R, E>),
    ) -> bool {
        self.request_with(
            value,
            interaction.source,
            |value| {
                TextChangeDetails::dispatch(interaction, composing, |details| {
                    callback(value, details)
                })
            },
            || {},
        )
    }

    fn request_with(
        &self,
        value: T,
        source: ChangeSource,
        canceled: impl FnOnce(&T) -> bool,
        effect: impl FnOnce(),
    ) -> bool {
        let value = Rc::new(value);
        let (sequence, revision, controlled) = {
            let mut channel = self.channel.borrow_mut();
            if channel
                .active
                .last()
                .is_some_and(|request| request.value == value)
            {
                return false;
            }
            channel.sequence += 1;
            if self.get() == *value {
                return false;
            }
            let sequence = channel.sequence;
            let revision = channel.control_revision;
            channel.active.push(Proposal {
                value: value.clone(),
                sequence,
                revision,
                source,
            });
            (sequence, revision, channel.controlled)
        };
        let _active = Active(&self.channel);
        if canceled(&value) {
            return false;
        }
        let mut channel = self.channel.borrow_mut();
        if channel.sequence != sequence {
            return true;
        }
        if channel.control_revision != revision {
            // An exact synchronous echo needs the same opening intent as a
            // delayed echo, but must not enqueue another pending proposal.
            let echoed = controlled
                && channel.controlled
                && channel.control_revision == revision + 1
                && self.get() == *value;
            drop(channel);
            if echoed {
                effect();
            }
            return true;
        }
        if controlled {
            channel.pending = Some(((*value).clone(), source));
        }
        drop(channel);
        effect();
        if !controlled {
            with_source(source, || {
                self.store.update(vec![self.key.clone()], false, |state| {
                    (self.write)(state, (*value).clone())
                });
            });
        }
        true
    }
}

/// Binds a non-cancelable callback for the end of an interaction. The value
/// can be a proposal that a controlled owner has yet to apply.
///
/// ```
/// # use gpui_ui_sdk::kernel::*;
/// let mut commit = create_commit(|value: &u32, details: &CommitDetails<ChangeReason, InputEvent>| {
///     assert_eq!((*value, details.reason), (1, ChangeReason::Drag));
/// });
/// commit(&1, ReasonVocabulary::drag(None));
/// ```
///
/// A callback restricted to a component's reason type rejects other reasons.
/// ```compile_fail
/// # use gpui_ui_sdk::kernel::*;
/// enum SliderReason { Drag }
/// let mut commit = create_commit(|_: &u32, _: &CommitDetails<SliderReason>| {});
/// commit(&1, ReasonVocabulary::timeout());
/// ```
#[doc(alias = "createCommit")]
pub fn create_commit<T, R, E>(
    mut callback: impl FnMut(&T, &CommitDetails<R, E>),
) -> impl FnMut(&T, CommitDetails<R, E>) {
    move |value, details| {
        if !is_destroying() {
            with_source(details.source, || callback(value, &details));
        }
    }
}
