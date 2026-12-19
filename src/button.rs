//! Upstream: `button` in `@ui-sdk/core`, `packages/core/src/components/button/button.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::button::*;
//! # fn save() -> impl IntoElement {
//! Button::new().kind(ButtonType::Submit).child("Save")
//! # }
//! ```
//!
//! Button: runs an action when pressed. An action that returns a task makes the
//! button pending until the task finishes, and presses do nothing meanwhile.
//! In a [`Form`](crate::form::Form), a submit button submits it and a reset
//! button resets it.

use crate::{
    field::Around,
    form::FormApi,
    foundation::forms::{Control, ControlKind, announcement},
    kernel::{
        Attrs, ChangeSource, Focusable, Instance, PartContext, Primitive, PrimitiveContext, Scope,
        Slot,
    },
    parts::{PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, KeyboardButton, Pixels, SharedString, Task, Window,
    accesskit::Role,
};
use std::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    rc::{Rc, Weak},
    time::Duration,
};

/// What a button does in a form.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ButtonType {
    /// Nothing.
    #[default]
    Button,
    /// Submits it.
    Submit,
    /// Resets it.
    Reset,
}

/// What a button's action receives: how it was pressed.
#[derive(Clone, Copy, Debug)]
pub struct ButtonActionDetails {
    /// How it was pressed, like the mouse or the keyboard.
    pub source: ChangeSource,
}

type Pending = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;

/// What an action returns. `()` finishes at once. A task makes the button
/// pending until it finishes, and an error it ends with goes to the state.
#[diagnostic::on_unimplemented(
    message = "a button's action can't return `{Self}`",
    note = "upstream `action` returns anything, and a promise keeps the button pending until it settles",
    note = "return `()`, or a `Task<Result<(), E>>` whose error displays"
)]
pub trait ActionResult {
    #[doc(hidden)]
    fn into_pending(self) -> Option<Pending>;
}

impl ActionResult for () {
    fn into_pending(self) -> Option<Pending> {
        None
    }
}

impl<E: std::fmt::Display + 'static> ActionResult for Task<Result<(), E>> {
    fn into_pending(self) -> Option<Pending> {
        Some(Box::pin(async move {
            self.await.map_err(|error| error.to_string().into())
        }))
    }
}

type Action = Rc<dyn Fn(&ButtonActionDetails, &mut Window, &mut App) -> Option<Pending>>;

/// The button's options.
#[derive(Clone, Default)]
pub struct ButtonOptions {
    disabled: bool,
    focusable_when_disabled: bool,
    kind: ButtonType,
    pending_announcement: Option<SharedString>,
    form: Option<SharedString>,
    action: Option<Action>,
    set_disabled: bool,
}

impl std::fmt::Debug for ButtonOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ButtonOptions")
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .field("kind", &self.kind)
            .field("pending_announcement", &self.pending_announcement)
            .field("form", &self.form)
            .field("set_disabled", &self.set_disabled)
            .finish_non_exhaustive()
    }
}

/// What the button remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ButtonStore {
    pending: bool,
    error: Option<SharedString>,
    announce: bool,
}

/// What a button shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ButtonState {
    /// Whether it's disabled, by itself or by a field set around it. A running
    /// press shows in `pending` instead.
    pub disabled: bool,
    /// Whether the task the last press returned is still running. Presses do
    /// nothing meanwhile.
    pub pending: bool,
    /// Why the last press failed: the error its task ended with. Cleared by
    /// the next press.
    pub error: Option<SharedString>,
}

// What a pending button says by default, once it has been pending a second.
const DEFAULT_PENDING_ANNOUNCEMENT: &str = "Loading";
const PENDING_ANNOUNCE_DELAY: Duration = Duration::from_millis(1000);

/// The button's API.
#[derive(Debug)]
pub struct ButtonApi {
    context: PrimitiveContext<Self>,
    form: RefCell<Weak<Instance<FormApi>>>,
    this: RefCell<Weak<Instance<ButtonApi>>>,
    waits: RefCell<Vec<Task<()>>>,
}

impl Primitive for ButtonApi {
    const NAME: &'static str = "button";
    type Options = ButtonOptions;
    type State = ButtonStore;
    type Key = ();

    fn state(_: &ButtonOptions) -> ButtonStore {
        ButtonStore::default()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            form: RefCell::default(),
            this: RefCell::default(),
            waits: RefCell::default(),
        }
    }
}

impl ButtonApi {
    fn is_disabled(&self) -> bool {
        let options = self.context.options();
        options.disabled || options.set_disabled
    }

    fn button_state(&self) -> ButtonState {
        let store = self.context.store().get();
        ButtonState {
            disabled: self.is_disabled(),
            pending: store.pending,
            error: store.error,
        }
    }

    fn write(&self, change: impl FnOnce(&mut ButtonStore), cx: &mut App) {
        if self.context.store().update(vec![()], false, change) {
            self.context.notify(cx);
        }
    }

    /// Runs the action, unless the button is disabled or still pending.
    fn press(&self, source: ChangeSource, window: &mut Window, cx: &mut App) {
        if self.is_disabled() || self.context.store().get().pending {
            return;
        }
        self.write(|store| store.error = None, cx);
        let options = self.context.options();
        let details = ButtonActionDetails { source };
        let pending = options
            .action
            .as_ref()
            .and_then(|action| action(&details, window, cx));
        if let Some(pending) = pending {
            self.wait(pending, cx);
        }
        let form = self.form.borrow().upgrade();
        match (options.kind, form) {
            (ButtonType::Submit, Some(form)) => form.request_submit(window, cx),
            (ButtonType::Reset, Some(form)) => form.reset(window, cx),
            _ => {}
        }
    }

    // Pending until the task finishes. Screen readers hear the announcement
    // once it has taken a second, since they don't read a change of state.
    fn wait(&self, pending: Pending, cx: &mut App) {
        self.write(|store| store.pending = true, cx);
        let button = self.this.borrow().clone();
        let finished = cx.spawn(async move |cx| {
            let result = pending.await;
            cx.update(|cx| {
                if let Some(button) = button.upgrade() {
                    button.write(
                        |store| {
                            store.pending = false;
                            store.announce = false;
                            store.error = result.err();
                        },
                        cx,
                    );
                }
            });
        });
        let button = self.this.borrow().clone();
        let announce = cx.spawn(async move |cx| {
            cx.background_executor().timer(PENDING_ANNOUNCE_DELAY).await;
            cx.update(|cx| {
                if let Some(button) = button.upgrade()
                    && button.context.store().get().pending
                {
                    button.write(|store| store.announce = true, cx);
                }
            });
        });
        self.waits.replace(vec![finished, announce]);
    }
}

impl Control for Instance<ButtonApi> {
    fn kind(&self) -> ControlKind {
        match self.context.options().kind {
            ButtonType::Submit => ControlKind::Submit,
            ButtonType::Reset => ControlKind::Reset,
            ButtonType::Button => ControlKind::Button,
        }
    }

    fn disabled(&self) -> bool {
        self.is_disabled()
    }

    fn validates(&self) -> bool {
        false
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let root = self
            .context
            .parts()
            .ensure("root", &SharedString::default(), cx);
        root.focus().focus(window, cx);
    }

    fn is_focused(&self, window: &Window, _: &App) -> bool {
        let root = self.context.parts().get("root", "");
        root.is_some_and(|root| root.focus().is_focused(window))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.context.parts().get("root", "")?.bounds()
    }

    fn click(&self, window: &mut Window, cx: &mut App) {
        let button = self.this.borrow().upgrade();
        if let Some(button) = button {
            button.press(ChangeSource::Keyboard, window, cx);
        }
    }
}

type Part = PartContext<ButtonApi, ()>;

/// The part behind [`Button`].
#[derive(Debug)]
pub struct ButtonPart;

impl PartSpec for ButtonPart {
    type Primitive = ButtonApi;
    type Props = ();
    type State = ButtonState;

    fn slot() -> Slot<ButtonApi, (), ButtonState> {
        Slot::new("root", |_, part: &Part| part.instance.button_state())
            .role(Role::Button)
            .focusable(|_, part| {
                let options = part.instance.context.options();
                if part.instance.is_disabled() && !options.focusable_when_disabled {
                    Focusable::No
                } else {
                    Focusable::Tab
                }
            })
            // GPUI has no `aria-disabled` or `aria-busy`.
            .attrs(|store, part| Attrs {
                description: if part.instance.is_disabled() {
                    Some("Unavailable".into())
                } else if store.pending {
                    Some("Busy".into())
                } else {
                    None
                },
                ..Attrs::default()
            })
            // A native button presses on Enter as it goes down, and on Space
            // as it comes up, which is GPUI's own.
            .on_key_down(|part, event, window, cx| {
                let stroke = &event.keystroke;
                if stroke.key == "enter" && !stroke.modifiers.modified() && !event.is_held {
                    window.prevent_default();
                    part.instance.press(ChangeSource::Keyboard, window, cx);
                }
            })
            .press(|part, press, window, cx| {
                if let Some(ClickEvent::Keyboard(click)) = press.event
                    && click.button == KeyboardButton::Enter
                {
                    return;
                }
                part.instance.press(press.source, window, cx);
            })
    }
}

impl RootPart for ButtonPart {
    fn prepare(options: &mut ButtonOptions, scope: &Scope) {
        options.set_disabled = crate::field::set_disables(scope);
    }

    fn rendered(button: &Rc<Instance<ButtonApi>>, scope: &Scope, _: &mut Window, _: &mut App) {
        let options = button.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let form = around.form();
        button
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        button.this.replace(Rc::downgrade(button));
        around.join(button.clone());
    }

    fn extra(button: &Rc<Instance<ButtonApi>>) -> Option<AnyElement> {
        let store = button.context.store().get();
        let options = button.context.options();
        let text = options
            .pending_announcement
            .clone()
            .unwrap_or(DEFAULT_PENDING_ANNOUNCEMENT.into());
        (store.announce && !text.is_empty()).then(|| announcement("pending", text))
    }
}

/// A button. Its action runs on a click, Enter, Space or an assistive
/// technology's press.
pub type Button = Root<ButtonPart>;

impl Button {
    /// Makes a button.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(ButtonOptions::default())
    }

    /// Stops presses. It leaves the tab order unless
    /// [`focusable_when_disabled`](Self::focusable_when_disabled) is set.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.disabled = disabled)
    }

    /// Keeps a disabled button in the tab order, so it can hold focus while it
    /// becomes disabled. Presses still do nothing.
    #[doc(alias = "focusableWhenDisabled")]
    #[must_use]
    pub fn focusable_when_disabled(self, focusable: bool) -> Self {
        self.set(|options| options.focusable_when_disabled = focusable)
    }

    /// What it does in a form: submit it, reset it, or nothing.
    #[must_use]
    pub fn kind(self, kind: ButtonType) -> Self {
        self.set(|options| options.kind = kind)
    }

    /// The [`Form`](crate::form::Form) it submits or resets, by its id, when it
    /// is outside it.
    #[must_use]
    pub fn form(self, form: impl Into<SharedString>) -> Self {
        let form = form.into();
        self.set(|options| options.form = Some(form))
    }

    /// What screen readers hear once it has been pending for a second.
    /// `"Loading"` by default. Empty says nothing.
    #[doc(alias = "pendingAnnouncement")]
    #[must_use]
    pub fn pending_announcement(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.set(|options| options.pending_announcement = Some(text))
    }

    /// What a press does. Return a task to make the button pending until it
    /// finishes.
    #[must_use]
    pub fn on_click<R: ActionResult>(
        self,
        action: impl Fn(&ButtonActionDetails, &mut Window, &mut App) -> R + 'static,
    ) -> Self {
        let action: Action =
            Rc::new(move |details, window, cx| action(details, window, cx).into_pending());
        self.set(|options| options.action = Some(action))
    }
}
