//! Upstream: `button` in `@ui-sdk/core`, `packages/core/src/components/button/button.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::button::*;
//! # fn save() -> impl IntoElement {
//! Button::new().r#type(ButtonType::Submit).child("Save")
//! # }
//! ```
//!
//! Button: runs an action when pressed. An action that returns a task makes the
//! button pending until the task finishes, and presses do nothing meanwhile.
//! In a [`Form`](crate::form::Form), a submit button submits it and a reset
//! button resets it.

mod agent_button;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "basic")))]
pub(crate) use agent_button::DefaultActivation;
pub use agent_button::{AgentButton, ButtonActionEvent, Pressed};

use crate::{
    field::Around,
    form::FormApi,
    foundation::forms::{Control, ControlKind, announcement},
    kernel::{
        ActionDetails, ActionResult, Attrs, CanceledAction, Cause, ChangeReason, ChangeSource,
        DEFAULT_PENDING_ANNOUNCEMENT, Focusable, PENDING_ANNOUNCE_DELAY, PartContext, Pending,
        Press, Primitive, PrimitiveContext, PrimitiveInstance, Scope, SlotDefinition,
    },
    parts::{PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, Bounds, InteractiveElement as _, Pixels, SharedString, Task, Window,
    accesskit::Role,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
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
pub type ButtonActionDetails = ActionDetails;

type Action = Rc<
    dyn Fn(
        &ButtonActionDetails,
        Press<'_>,
        &mut Window,
        &mut App,
    ) -> Result<Option<Pending>, CanceledAction>,
>;

/// The button's options.
#[derive(Clone, Debug, Default)]
pub struct ButtonOptions {
    /// Enable diagnostics.
    pub debug: bool,
    /// Whether activation is disabled.
    pub disabled: bool,
    /// Whether a disabled button stays in the tab order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Default action within the associated form.
    pub r#type: ButtonType,
    /// Screen reader message after one second of pending action.
    #[doc(alias = "pendingAnnouncement")]
    pub pending_announcement: Option<SharedString>,
}

/// The native action and inherited field state supplied by the adapter.
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct ButtonInternalOptions {
    options: ButtonOptions,
    form: Option<SharedString>,
    action: Option<Action>,
    set_disabled: bool,
    expanded: Option<bool>,
    skip_tab: bool,
    held_touch: Option<Rc<Cell<bool>>>,
}

impl std::fmt::Debug for ButtonInternalOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ButtonInternalOptions")
            .field("options", &self.options)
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

/// The button's API.
#[derive(Debug)]
pub struct ButtonApi {
    context: PrimitiveContext<Self>,
    form: RefCell<Weak<PrimitiveInstance<FormApi>>>,
    this: RefCell<Weak<PrimitiveInstance<ButtonApi>>>,
    waits: RefCell<Vec<Task<()>>>,
}

/// Core definition of Button.
pub type ButtonPrimitive = ButtonApi;
impl ButtonApi {
    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
            .with("disabled", crate::kernel::PropKind::Boolean)
            .with("focusableWhenDisabled", crate::kernel::PropKind::Boolean)
            .with("type", crate::kernel::PropKind::String)
            .with("pendingAnnouncement", crate::kernel::PropKind::String)
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(ButtonPart::slot())
    }
}
impl Primitive for ButtonApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "button";
    type Options = ButtonInternalOptions;
    type State = ButtonStore;
    type Key = ();

    fn state(_: &ButtonInternalOptions) -> ButtonStore {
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
        options.options.disabled || options.set_disabled
    }

    fn button_state(&self) -> ButtonState {
        let store = self.context.store().get();
        ButtonState {
            disabled: self.is_disabled(),
            pending: store.pending,
            error: store.error,
        }
    }

    fn write(&self, source: ChangeSource, change: impl FnOnce(&mut ButtonStore), cx: &mut App) {
        #[cfg(not(debug_assertions))]
        let _ = source;
        let before = self.context.store().get();
        if self.context.store().update(vec![()], false, change) {
            let after = self.context.store().get();
            let id = self.context.id();
            #[cfg(debug_assertions)]
            {
                let action = |key| crate::kernel::dev::events::Write {
                    component: "button",
                    id,
                    key,
                    reason: ChangeReason::Action,
                    source,
                };
                if before.pending != after.pending {
                    action("pending").change(after.pending.into(), false, false);
                }
                if before.error != after.error {
                    action("error").change(serde_json::json!(after.error.as_deref()), false, false);
                }
            }
            if crate::kernel::dev::enabled() && self.context.options().options.debug {
                if before.pending != after.pending {
                    eprintln!("[ui-sdk] button#{id} pending: {} (action)", after.pending);
                }
                if before.error != after.error {
                    eprintln!("[ui-sdk] button#{id} error: {:?} (action)", after.error);
                }
            }
            // Action failures are data even in strict mode. Kernel warnings
            // would panic there, preventing the next press from recovering.
            if crate::kernel::dev::enabled()
                && before.error != after.error
                && let Some(error) = after.error
            {
                eprintln!("[ui-sdk] button#{id} action failed: {error}");
            }
            self.context.notify(cx);
        }
    }

    /// Runs the action, unless the button is disabled or still pending.
    fn press(&self, press: Press<'_>, window: &mut Window, cx: &mut App) {
        if self.is_disabled() || self.context.store().get().pending {
            return;
        }
        let source = ChangeReason::Action.source(Some(press.source), Cause::current());
        self.write(source, |store| store.error = None, cx);
        let options = self.context.options();
        let details = ButtonActionDetails { source };
        if let Some(action) = &options.action {
            match action(&details, press, window, cx) {
                Err(_) => return,
                Ok(Some(pending)) => self.wait(pending, source, cx),
                Ok(None) => {}
            }
        }
        let form = self.form.borrow().upgrade();
        match (options.options.r#type, form) {
            (ButtonType::Submit, Some(form)) => form.request_submit(window, cx),
            (ButtonType::Reset, Some(form)) => form.reset(window, cx),
            _ => {}
        }
    }

    // Pending until the task finishes. Screen readers hear the announcement
    // once it has taken a second, since they don't read a change of state.
    fn wait(&self, pending: Pending, source: ChangeSource, cx: &mut App) {
        self.write(source, |store| store.pending = true, cx);
        let button = self.this.borrow().clone();
        let finished = cx.spawn(async move |cx| {
            let result = pending.await;
            cx.update(|cx| {
                if let Some(button) = button.upgrade() {
                    button.write(
                        source,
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
                    button.write(source, |store| store.announce = true, cx);
                }
            });
        });
        self.waits.replace(vec![finished, announce]);
    }
}

impl Control for PrimitiveInstance<ButtonApi> {
    fn part(&self) -> Option<std::rc::Rc<crate::kernel::PartHandle>> {
        self.context().parts().all("root").into_iter().next()
    }

    fn kind(&self) -> ControlKind {
        match self.context.options().options.r#type {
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
            button.press(
                Press {
                    source: ChangeSource::Keyboard,
                    event: None,
                },
                window,
                cx,
            );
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

    fn slot() -> SlotDefinition<ButtonApi, (), ButtonState> {
        SlotDefinition::new("root", |_, part: &Part| part.instance.button_state())
            .role(Role::Button)
            .press_after_touch_down(|part, window, _| {
                match &part.instance.context.options().held_touch {
                    Some(held) => held.take(),
                    None => part.handle.focus().is_focused(window),
                }
            })
            .focusable(|_, part| {
                let options = part.instance.context.options();
                if part.instance.is_disabled() && !options.options.focusable_when_disabled {
                    Focusable::No
                } else if options.skip_tab {
                    Focusable::Programmatic
                } else {
                    Focusable::Tab
                }
            })
            .attrs(|store, part| Attrs {
                disabled: part.instance.is_disabled() || store.pending,
                busy: store.pending,
                expanded: part.instance.context.options().expanded,
                ..Attrs::default()
            })
            .press(|part, press, window, cx| {
                part.instance.press(press, window, cx);
            })
    }
}

impl RootPart for ButtonPart {
    fn prepare(options: &mut ButtonInternalOptions, scope: &Scope) {
        options.set_disabled = crate::field::set_disables(scope);
    }

    fn rendered(
        button: &Rc<PrimitiveInstance<ButtonApi>>,
        scope: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
        let options = button.context.options();
        let around = Around::find(scope, options.form.as_ref(), None);
        let form = around.form();
        button
            .form
            .replace(form.as_ref().map_or_else(Weak::new, Rc::downgrade));
        button.this.replace(Rc::downgrade(button));
        around.join(button.clone());
    }

    fn extra(button: &Rc<PrimitiveInstance<ButtonApi>>) -> Option<AnyElement> {
        let store = button.context.store().get();
        let options = button.context.options();
        let text = options
            .options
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
    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.options.debug = debug)
    }

    /// Makes a button.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::with_options(ButtonOptions::default())
    }

    /// Creates a button from its public options.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: ButtonOptions) -> Self {
        Self::make(ButtonInternalOptions {
            options,
            ..Default::default()
        })
    }

    // An editor accessory can cancel focus on down. GPUI dispatches a tap's
    // release with that same cancellation, so accept only the tap we held.
    pub(crate) fn keep_focus_on_press(self) -> Self {
        let held = Rc::new(Cell::new(false));
        self.set(|options| options.held_touch = Some(held.clone()))
            .capture_any_mouse_down(move |_, window, _| {
                held.set(window.last_input_was_touch() && !window.default_prevented());
                window.prevent_default();
            })
    }

    pub(crate) fn editor_accessory(self) -> Self {
        self.keep_focus_on_press()
            .set(|options| options.skip_tab = true)
    }

    pub(crate) fn popup_trigger(self, expanded: bool, skip_tab: bool) -> Self {
        self.set(|options| {
            options.expanded = Some(expanded);
            options.skip_tab = skip_tab;
        })
    }

    /// Stops presses. It leaves the tab order unless
    /// [`focusable_when_disabled`](Self::focusable_when_disabled) is set.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|options| options.options.disabled = disabled)
    }

    /// Keeps a disabled button in the tab order, so it can hold focus while it
    /// becomes disabled. Presses still do nothing.
    #[doc(alias = "focusableWhenDisabled")]
    #[must_use]
    pub fn focusable_when_disabled(self, focusable: bool) -> Self {
        self.set(|options| options.options.focusable_when_disabled = focusable)
    }

    /// What it does in a form: submit it, reset it, or nothing.
    #[must_use]
    pub fn r#type(self, kind: ButtonType) -> Self {
        self.set(|options| options.options.r#type = kind)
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
        self.set(|options| options.options.pending_announcement = Some(text))
    }

    /// What a press does. Return a task to make the button pending until it
    /// finishes.
    #[must_use]
    pub fn on_click<R: ActionResult>(
        self,
        action: impl Fn(&ButtonActionDetails, &mut Window, &mut App) -> R + 'static,
    ) -> Self {
        self.on_native_press(move |details, _, window, cx| action(details, window, cx))
    }

    pub(crate) fn on_native_press<R: ActionResult>(
        self,
        action: impl Fn(&ButtonActionDetails, Press<'_>, &mut Window, &mut App) -> R + 'static,
    ) -> Self {
        let action: Action = Rc::new(move |details, press, window, cx| {
            action(details, press, window, cx).into_pending()
        });
        self.set(|options| options.action = Some(action))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "button")))]
mod tests {
    use super::*;
    use gpui::{Context, IntoElement, Render, TestAppContext, div, prelude::*};
    use std::{cell::Cell, time::Duration};

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn development_reports_pending_settlement_and_action_failure(cx: &mut TestAppContext) {
        let (_, view) = cx.add_window_view(|_, _| gpui::Empty);
        let button = crate::kernel::define_primitive::<ButtonApi>().create(
            "b1",
            ButtonInternalOptions {
                action: Some(Rc::new(|details, _, _, _| {
                    assert_eq!(details.source, ChangeSource::Keyboard);
                    Ok(Some(Box::pin(async { Err("Offline".into()) })))
                })),
                ..Default::default()
            },
        );
        button.this.replace(Rc::downgrade(&button));
        view.update(|window, cx| {
            crate::kernel::with_source(ChangeSource::Keyboard, || {
                button.press(
                    Press {
                        source: ChangeSource::Programmatic,
                        event: None,
                    },
                    window,
                    cx,
                )
            });
        });
        view.run_until_parked();
        let events = crate::kernel::dev::events::take("button");
        let changes = events
            .iter()
            .filter(|e| e["type"] == "change" && e["id"] == "b1")
            .collect::<Vec<_>>();
        assert_eq!(changes.len(), 3);
        for (e, (key, value)) in changes.into_iter().zip([
            ("pending", serde_json::json!(true)),
            ("pending", serde_json::json!(false)),
            ("error", serde_json::json!("Offline")),
        ]) {
            assert_eq!(e["key"], key);
            assert_eq!(e["value"], value);
            assert_eq!(e["reason"], "action");
            assert_eq!(e["source"], "keyboard");
            assert_eq!(e["canceled"], false);
            assert_eq!(e["controlled"], false);
        }
    }

    #[gpui::test]
    fn only_explicit_disabled_blocks_a_focusable_button(cx: &mut TestAppContext) {
        struct Fixture(Option<bool>, Rc<Cell<usize>>);

        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let calls = self.1.clone();
                let button = Button::new().focusable_when_disabled(true);
                let button = match self.0 {
                    Some(disabled) => button.disabled(disabled),
                    None => button,
                };
                button
                    .on_click(move |_, _, _| calls.set(calls.get() + 1))
                    .child("Send")
            }
        }

        for disabled in [None, Some(false), Some(true)] {
            let calls = Rc::new(Cell::new(0));
            let mut view = crate::testing::mount(cx, |_, _| Fixture(disabled, calls.clone()));
            view.keys("tab enter");
            assert_eq!(
                calls.get(),
                usize::from(disabled != Some(true)),
                "{disabled:?}"
            );
        }
    }

    #[gpui::test]
    fn custom_button_uses_the_native_pointer_enter_and_space_sources_once(cx: &mut TestAppContext) {
        struct Fixture(Rc<RefCell<Vec<ChangeSource>>>);
        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let sources = self.0.clone();
                Button::new()
                    .aria_label("Save")
                    .on_click(move |details, _, _| sources.borrow_mut().push(details.source))
                    .render(|props, _, _, _| props.apply(div().child("◇").child("Save")))
            }
        }
        let sources = Rc::new(RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |_, _| Fixture(sources.clone()));
        view.keys("tab enter space");
        let point = gpui::point(gpui::px(10.), gpui::px(10.));
        view.click(point, gpui::Modifiers::default());
        assert_eq!(
            *sources.borrow(),
            [
                ChangeSource::Keyboard,
                ChangeSource::Keyboard,
                ChangeSource::Mouse
            ]
        );
    }

    #[gpui::test]
    fn native_custom_buttons_submit_and_reset_the_associated_form(cx: &mut TestAppContext) {
        use crate::{
            form::Form,
            input::{Input, InputController, create_input_controller},
        };

        struct Fixture {
            input: InputController,
            submitted: Rc<RefCell<Vec<String>>>,
            resets: Rc<Cell<usize>>,
        }
        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let submitted = self.submitted.clone();
                let resets = self.resets.clone();
                Form::new()
                    .on_submit(move |data, _, _| {
                        let value = data.get("name").unwrap();
                        submitted.borrow_mut().push(value.to_string());
                    })
                    .on_reset(move |_, _| resets.set(resets.get() + 1))
                    .child(
                        Input::new()
                            .name("name")
                            .default_value("Ada")
                            .controller(&self.input),
                    )
                    .child(
                        Button::new()
                            .r#type(ButtonType::Submit)
                            .render(|props, _, _, _| props.apply(div().child("Save"))),
                    )
                    .child(
                        Button::new()
                            .r#type(ButtonType::Reset)
                            .render(|props, _, _, _| props.apply(div().child("Reset"))),
                    )
            }
        }
        let input = create_input_controller();
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let resets = Rc::new(Cell::new(0));
        let mut view = crate::testing::mount(cx, |_, _| Fixture {
            input: input.clone(),
            submitted: submitted.clone(),
            resets: resets.clone(),
        });
        view.context().update(|window, cx| window.focus_next(cx));
        view.keys("end");
        view.type_text("!");
        assert_eq!(input.get_value(), "Ada!");
        view.context().update(|window, cx| window.focus_next(cx));
        view.keys("enter");
        view.settle();
        assert_eq!(*submitted.borrow(), ["Ada!"]);
        view.context().update(|window, cx| window.focus_next(cx));
        view.keys("space");
        view.settle();
        assert_eq!(input.get_value(), "Ada");
        assert_eq!(resets.get(), 1);
        assert_eq!(*submitted.borrow(), ["Ada!"]);
    }

    #[gpui::test]
    fn mounted_button_reports_one_second_pending_failure_and_successful_retry(
        cx: &mut TestAppContext,
    ) {
        type Finish = futures_channel::oneshot::Sender<Result<(), &'static str>>;
        struct Fixture {
            finish: Rc<RefCell<Option<Finish>>>,
            live_state: Rc<RefCell<ButtonState>>,
            calls: Rc<Cell<usize>>,
        }
        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let finish = self.finish.clone();
                let live_state = self.live_state.clone();
                let calls = self.calls.clone();
                Button::new()
                    .pending_announcement("Saving changes")
                    .on_click(move |_, window, cx| {
                        calls.set(calls.get() + 1);
                        let (send, receive) = futures_channel::oneshot::channel();
                        finish.replace(Some(send));
                        window.spawn(cx, async move |_| receive.await.unwrap())
                    })
                    .render(move |props, state, _, _| {
                        live_state.replace(state.clone());
                        props.apply(div().child("Save"))
                    })
            }
        }
        let clock = cx.executor();
        let finish = Rc::new(RefCell::new(None));
        let state = Rc::new(RefCell::new(ButtonState::default()));
        let calls = Rc::new(Cell::new(0));
        let mut view = crate::testing::mount(cx, |_, _| Fixture {
            finish: finish.clone(),
            live_state: state.clone(),
            calls: calls.clone(),
        });
        let announces = |view: &mut crate::testing::Mounted<Fixture>| {
            view.accessibility_tree().unwrap()["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| {
                    node["aria"]["role"] == "Status" && node["aria"]["label"] == "Saving changes"
                })
        };
        view.keys("tab");
        let started = clock.now();
        view.keys("enter enter space");
        assert_eq!(calls.get(), 1);
        assert!(state.borrow().pending);
        assert!(!announces(&mut view));
        clock.advance_clock(Duration::from_millis(800) - (clock.now() - started));
        assert!(!announces(&mut view));
        clock.advance_clock(Duration::from_millis(200));
        assert!(announces(&mut view));

        finish
            .borrow_mut()
            .take()
            .unwrap()
            .send(Err("Offline"))
            .unwrap();
        view.settle();
        assert!(!state.borrow().pending);
        assert_eq!(state.borrow().error.as_deref(), Some("Offline"));
        assert!(!announces(&mut view));

        view.keys("enter");
        view.settle();
        assert_eq!(calls.get(), 2);
        assert!(state.borrow().pending);
        assert!(state.borrow().error.is_none());
        finish.borrow_mut().take().unwrap().send(Ok(())).unwrap();
        view.settle();
        assert!(!state.borrow().pending);
        assert!(state.borrow().error.is_none());
        assert!(!announces(&mut view));
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn an_accessory_button_can_press_without_stealing_the_editor_caret(cx: &mut TestAppContext) {
        use crate::text::{TextEditorAdapter as _, TextInput, TextRange, text_field_adapter};
        use gpui::{
            AppContext as _, Entity, EntityInputHandler as _, InteractiveElement as _, Styled as _,
        };

        struct Fixture {
            editor: Entity<TextInput>,
            presses: Rc<Cell<usize>>,
        }
        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let presses = self.presses.clone();
                div().child(self.editor.clone()).child(
                    Button::new()
                        .on_click(move |_, _, _| presses.set(presses.get() + 1))
                        .render(|props, _, _, _| {
                            props.apply(
                                div()
                                    .capture_any_mouse_down(|_, window, _| window.prevent_default())
                                    .child(
                                        div()
                                            .id("editor-accessory-text")
                                            .debug_selector(|| "editor-accessory".into())
                                            .h(gpui::px(30.))
                                            .child("Format"),
                                    ),
                            )
                        }),
                )
            }
        }
        let presses = Rc::new(Cell::new(0));
        let mut view = crate::testing::mount(cx, |window, cx| Fixture {
            editor: cx.new(|cx| TextInput::new("Search", window, cx).with_default_value("abc")),
            presses: presses.clone(),
        });
        let editor = view.read(|fixture, _, _| fixture.editor.clone());
        let adapter = text_field_adapter(&editor);
        view.context().update(|window, cx| {
            adapter.element(cx).unwrap().focus(window, cx);
            editor.update(cx, |editor, cx| {
                editor.set_selected_text_range(1..2, window, cx);
            });
        });
        view.settle();
        let accessory = view.part("editor-accessory").unwrap();
        view.click(accessory, gpui::Modifiers::default());
        assert_eq!(presses.get(), 1);
        view.context().update(|window, cx| {
            assert_eq!(
                adapter.selection(window, cx),
                Some(TextRange { start: 1, end: 2 })
            );
        });
        view.type_text("X");
        assert_eq!(
            view.read(|fixture, _, cx| fixture.editor.read(cx).value().to_owned()),
            "aXc"
        );
    }

    #[gpui::test]
    fn custom_render_keeps_link_role_and_enter_but_disabled_link_refuses_action(
        cx: &mut TestAppContext,
    ) {
        struct Link {
            disabled: bool,
            calls: Rc<Cell<usize>>,
        }
        impl Render for Link {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let calls = self.calls.clone();
                Button::with_options(ButtonOptions {
                    disabled: self.disabled,
                    focusable_when_disabled: true,
                    ..Default::default()
                })
                .on_click(move |_, _, _| calls.set(calls.get() + 1))
                .render(|props, _, _, _| props.apply(div().child("Reference")).role(Role::Link))
            }
        }
        let calls = Rc::new(Cell::new(0));
        let mut view = crate::testing::mount(cx, |_, _| Link {
            disabled: true,
            calls: calls.clone(),
        });
        let tree = view.accessibility_tree().unwrap();
        assert!(
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .any(|node| node["aria"]["role"] == "Link")
        );
        assert_eq!(tree["frame"]["tab_stop_count"], 1);
        view.keys("tab enter");
        assert_eq!(calls.get(), 0);
        let root = view.root().clone();
        root.update(view.context(), |link, cx| {
            link.disabled = false;
            cx.notify();
        });
        view.settle();
        view.keys("enter");
        assert_eq!(calls.get(), 1);
    }
}
