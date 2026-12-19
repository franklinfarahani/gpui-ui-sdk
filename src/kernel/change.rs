use super::{Store, primitive::is_destroying};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Shared reasons for a primitive interaction. Custom primitives can use their own reason type.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeReason {
    /// The `trigger-press` reason.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// The `trigger-hover` reason.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The `trigger-focus` reason.
    #[doc(alias = "trigger-focus")]
    TriggerFocus,
    /// The `item-press` reason.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The `close-press` reason.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The `press` reason.
    #[doc(alias = "press")]
    Press,
    /// The `list-navigation` reason.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The `link-press` reason.
    #[doc(alias = "link-press")]
    LinkPress,
    /// The `item-hover` reason.
    #[doc(alias = "item-hover")]
    ItemHover,
    /// The `outside-press` reason.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The `escape-key` reason.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// The `focus-out` reason.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// The `focus-in` reason.
    #[doc(alias = "focus-in")]
    FocusIn,
    /// The `window-blur` reason.
    #[doc(alias = "window-blur")]
    WindowBlur,
    /// The `submenu-switch` reason.
    #[doc(alias = "submenu-switch")]
    SubmenuSwitch,
    /// The `parent-close` reason.
    #[doc(alias = "parent-close")]
    ParentClose,
    /// The `anchor-hidden` reason.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// The `trigger-release` reason.
    #[doc(alias = "trigger-release")]
    TriggerRelease,
    /// The `find-in-page` reason.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// The `item-removed` reason.
    #[doc(alias = "item-removed")]
    ItemRemoved,
    /// The `reset` reason.
    #[doc(alias = "reset")]
    Reset,
    /// The `restore` reason.
    #[doc(alias = "restore")]
    Restore,
    /// The `storage-sync` reason.
    #[doc(alias = "storage-sync")]
    StorageSync,
    /// The `swipe` reason.
    #[doc(alias = "swipe")]
    Swipe,
    /// The `scroll` reason.
    #[doc(alias = "scroll")]
    Scroll,
    /// The `handle-press` reason.
    #[doc(alias = "handle-press")]
    HandlePress,
    /// The `handle-key` reason.
    #[doc(alias = "handle-key")]
    HandleKey,
    /// The `content-resize` reason.
    #[doc(alias = "content-resize")]
    ContentResize,
    /// The `back` reason.
    #[doc(alias = "back")]
    Back,
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `shortcut` reason.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The `timeout` reason.
    #[doc(alias = "timeout")]
    Timeout,
    /// The `action` reason.
    #[doc(alias = "action")]
    Action,
    /// The `unmount` reason.
    #[doc(alias = "unmount")]
    Unmount,
    /// The `clear-press` reason.
    #[doc(alias = "clear-press")]
    ClearPress,
    /// The `input-change` reason.
    #[doc(alias = "input-change")]
    InputChange,
    /// The `history-key` reason.
    #[doc(alias = "history-key")]
    HistoryKey,
    /// The `remove-press` reason.
    #[doc(alias = "remove-press")]
    RemovePress,
    /// The `input-commit` reason.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// The `step-key` reason.
    #[doc(alias = "step-key")]
    StepKey,
    /// The `track-press` reason.
    #[doc(alias = "track-press")]
    TrackPress,
    /// The `drag` reason.
    #[doc(alias = "drag")]
    Drag,
    /// The `move-key` reason.
    #[doc(alias = "move-key")]
    MoveKey,
    /// The `collapse` reason.
    #[doc(alias = "collapse")]
    Collapse,
    /// The `handle-reset` reason.
    #[doc(alias = "handle-reset")]
    HandleReset,
    /// The `resize` reason.
    #[doc(alias = "resize")]
    Resize,
    /// The `increment-press` reason.
    #[doc(alias = "increment-press")]
    IncrementPress,
    /// The `decrement-press` reason.
    #[doc(alias = "decrement-press")]
    DecrementPress,
    /// The `wheel` reason.
    #[doc(alias = "wheel")]
    Wheel,
    /// The `scrub` reason.
    #[doc(alias = "scrub")]
    Scrub,
    /// The `accessibility-adjust` reason.
    #[doc(alias = "accessibility-adjust")]
    AccessibilityAdjust,
    /// The `drop` reason.
    #[doc(alias = "drop")]
    Drop,
    /// The `paste` reason.
    #[doc(alias = "paste")]
    Paste,
    /// The `picker` reason.
    #[doc(alias = "picker")]
    Picker,
    /// The `caret-move` reason.
    #[doc(alias = "caret-move")]
    CaretMove,
    /// The `cut` reason.
    #[doc(alias = "cut")]
    Cut,
    /// The `undo` reason.
    #[doc(alias = "undo")]
    Undo,
    /// The `redo` reason.
    #[doc(alias = "redo")]
    Redo,
    /// The `image-load` reason.
    #[doc(alias = "image-load")]
    ImageLoad,
    /// The `image-error` reason.
    #[doc(alias = "image-error")]
    ImageError,
    /// The `src-change` reason.
    #[doc(alias = "src-change")]
    SrcChange,
    /// The `toggle-press` reason.
    #[doc(alias = "toggle-press")]
    TogglePress,
    /// The `form-submit` reason.
    #[doc(alias = "form-submit")]
    FormSubmit,
    /// The `page-hide` reason.
    #[doc(alias = "page-hide")]
    PageHide,
    /// The `previous-press` reason.
    #[doc(alias = "previous-press")]
    PreviousPress,
    /// The `next-press` reason.
    #[doc(alias = "next-press")]
    NextPress,
    /// The `first-press` reason.
    #[doc(alias = "first-press")]
    FirstPress,
    /// The `last-press` reason.
    #[doc(alias = "last-press")]
    LastPress,
}

impl ChangeReason {
    /// Returns the shared SDK name for this reason.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TriggerPress => "trigger-press",
            Self::TriggerHover => "trigger-hover",
            Self::TriggerFocus => "trigger-focus",
            Self::ItemPress => "item-press",
            Self::ClosePress => "close-press",
            Self::Press => "press",
            Self::ListNavigation => "list-navigation",
            Self::LinkPress => "link-press",
            Self::ItemHover => "item-hover",
            Self::OutsidePress => "outside-press",
            Self::EscapeKey => "escape-key",
            Self::FocusOut => "focus-out",
            Self::FocusIn => "focus-in",
            Self::WindowBlur => "window-blur",
            Self::SubmenuSwitch => "submenu-switch",
            Self::ParentClose => "parent-close",
            Self::AnchorHidden => "anchor-hidden",
            Self::TriggerRelease => "trigger-release",
            Self::FindInPage => "find-in-page",
            Self::ItemRemoved => "item-removed",
            Self::Reset => "reset",
            Self::Restore => "restore",
            Self::StorageSync => "storage-sync",
            Self::Swipe => "swipe",
            Self::Scroll => "scroll",
            Self::HandlePress => "handle-press",
            Self::HandleKey => "handle-key",
            Self::ContentResize => "content-resize",
            Self::Back => "back",
            Self::Imperative => "imperative",
            Self::Shortcut => "shortcut",
            Self::Timeout => "timeout",
            Self::Action => "action",
            Self::Unmount => "unmount",
            Self::ClearPress => "clear-press",
            Self::InputChange => "input-change",
            Self::HistoryKey => "history-key",
            Self::RemovePress => "remove-press",
            Self::InputCommit => "input-commit",
            Self::StepKey => "step-key",
            Self::TrackPress => "track-press",
            Self::Drag => "drag",
            Self::MoveKey => "move-key",
            Self::Collapse => "collapse",
            Self::HandleReset => "handle-reset",
            Self::Resize => "resize",
            Self::IncrementPress => "increment-press",
            Self::DecrementPress => "decrement-press",
            Self::Wheel => "wheel",
            Self::Scrub => "scrub",
            Self::AccessibilityAdjust => "accessibility-adjust",
            Self::Drop => "drop",
            Self::Paste => "paste",
            Self::Picker => "picker",
            Self::CaretMove => "caret-move",
            Self::Cut => "cut",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::ImageLoad => "image-load",
            Self::ImageError => "image-error",
            Self::SrcChange => "src-change",
            Self::TogglePress => "toggle-press",
            Self::FormSubmit => "form-submit",
            Self::PageHide => "page-hide",
            Self::PreviousPress => "previous-press",
            Self::NextPress => "next-press",
            Self::FirstPress => "first-press",
            Self::LastPress => "last-press",
        }
    }

    /// Whether this interaction dismissed a layer.
    #[must_use]
    pub fn is_dismissal(self) -> bool {
        matches!(
            self,
            Self::EscapeKey
                | Self::OutsidePress
                | Self::FocusOut
                | Self::WindowBlur
                | Self::Back
                | Self::Swipe
        )
    }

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

    fn for_callback(source: ChangeSource) -> Self {
        Self {
            source: Some(source),
            acting_for: Self::current().acting_for,
        }
    }

    /// Carries an interaction's reported source forward to an operation it caused.
    pub fn from_interaction<R, E>(details: &EventDetails<R, E>) -> Self {
        Self {
            source: Some(details.source),
            acting_for: None,
        }
    }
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
}

impl InputEvent {
    /// What made the event.
    #[must_use]
    pub fn source(&self) -> ChangeSource {
        match self {
            Self::Key(_) | Self::Click(gpui::ClickEvent::Keyboard(_)) => ChangeSource::Keyboard,
            Self::Click(gpui::ClickEvent::Touch(_)) => ChangeSource::Touch,
            _ => ChangeSource::Mouse,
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

/// Runs a cancelable non-state callback and returns whether it was vetoed.
pub fn dispatch<T, R, E>(
    value: &T,
    interaction: EventDetails<R, E>,
    callback: impl FnOnce(&T, &mut ChangeDetails<R, E>),
) -> bool {
    let mut details = ChangeDetails {
        interaction,
        canceled: false,
    };
    Cause::for_callback(details.interaction.source).run(|| callback(value, &mut details));
    details.canceled()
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
    active: Vec<Rc<T>>,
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
    /// Creates the writer for a single field. Keep one writer per field per primitive.
    pub fn new(store: Store<S, K>, key: K, read: fn(&S) -> &T, write: fn(&mut S, T)) -> Self {
        Self {
            store,
            key,
            read,
            write,
            channel: RefCell::new(Channel {
                sequence: 0,
                control_revision: 0,
                controlled: false,
                pending: None,
                active: Vec::new(),
            }),
        }
    }

    /// Reads the value currently displayed.
    pub fn get(&self) -> T {
        (self.read)(&self.store.get()).clone()
    }

    /// Enables controlled mode and applies the owner's value, or releases control
    /// on `None`. A matching reply consumes the proposal and returns its source.
    pub fn sync(&self, controlled: Option<T>) -> Option<ChangeSource> {
        let previous = self.store.held();
        let previous = (self.read)(&previous);
        let mut channel = self.channel.borrow_mut();
        if channel.controlled == controlled.is_some()
            && controlled.as_ref().is_none_or(|value| value == previous)
        {
            return None;
        }
        channel.control_revision += 1;
        channel.controlled = controlled.is_some();
        let pending = channel.pending.take();
        drop(channel);
        let value = controlled?;
        let source = pending
            .filter(|(asked, _)| asked == &value)
            .map(|(_, source)| source);
        self.store.update(vec![self.key.clone()], true, |state| {
            (self.write)(state, value)
        });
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
        let value = Rc::new(value);
        let (sequence, revision, controlled) = {
            let mut channel = self.channel.borrow_mut();
            if channel.active.last() == Some(&value) {
                return false;
            }
            channel.sequence += 1;
            if self.get() == *value {
                return false;
            }
            channel.active.push(value.clone());
            (
                channel.sequence,
                channel.control_revision,
                channel.controlled,
            )
        };
        let _active = Active(&self.channel);
        let source = interaction.source;
        if dispatch(&value, interaction, |value, details| {
            callback(value, details)
        }) {
            return false;
        }
        let mut channel = self.channel.borrow_mut();
        if channel.sequence != sequence || channel.control_revision != revision {
            return true;
        }
        if controlled {
            channel.pending = Some(((*value).clone(), source));
        } else {
            drop(channel);
            Cause::for_callback(source).run(|| {
                self.store.update(vec![self.key.clone()], false, |state| {
                    (self.write)(state, (*value).clone())
                });
            });
        }
        true
    }

    /// Reports interaction completion with the current value. Commits cannot be vetoed.
    pub fn commit<R, E>(
        &self,
        details: CommitDetails<R, E>,
        callback: impl FnOnce(&T, &CommitDetails<R, E>),
    ) {
        self.commit_value(&self.get(), details, callback);
    }

    /// Reports the value that finished the interaction, including a proposal
    /// that the controlled owner has yet to apply.
    pub fn commit_value<R, E>(
        &self,
        value: &T,
        details: CommitDetails<R, E>,
        callback: impl FnOnce(&T, &CommitDetails<R, E>),
    ) {
        if !is_destroying() {
            Cause::for_callback(details.source).run(|| callback(value, &details));
        }
    }
}
