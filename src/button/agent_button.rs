use crate::agent::{Control, State};
use gpui::{
    AnyElement, App, ClickEvent, Context, EventEmitter, FocusHandle, Focusable, IntoElement,
    KeyboardButton, Render, Role, SharedString, Window, div, prelude::*,
};
use serde_json::Value;

type Panel = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

fn mark_disabled(node: &mut gpui::accesskit::Node) {
    node.set_disabled();
    node.remove_action(gpui::AccessibleAction::Click);
}

use std::{future::Future, pin::Pin};

type Activation = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type SyncAction = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) -> Result<(), SharedString>>;
type ActionFuture = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;
type AsyncAction = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) -> ActionFuture>;
enum ButtonAction {
    Sync(SyncAction),
    Async(AsyncAction),
}

impl std::fmt::Debug for ButtonAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Sync(_) => "Sync(..)",
            Self::Async(_) => "Async(..)",
        })
    }
}

pub(crate) enum DefaultActivation {
    Submit(Activation),
    Link(SharedString),
}

impl std::fmt::Debug for DefaultActivation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Submit(_) => f.write_str("Submit(..)"),
            Self::Link(href) => f.debug_tuple("Link").field(href).finish(),
        }
    }
}

impl DefaultActivation {
    fn role(&self) -> Role {
        match self {
            Self::Submit(_) => Role::Button,
            Self::Link(_) => Role::Link,
        }
    }

    pub(crate) fn run(&self, event: &ClickEvent, window: &mut Window, cx: &mut App) {
        if !window.default_prevented() {
            match self {
                Self::Submit(submit) => submit(event, window, cx),
                Self::Link(url) => cx.open_url(url),
            }
        }
    }
}

fn link_ignores(event: &ClickEvent) -> bool {
    matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Space)
}

/// A button activation, including its GPUI input source.
#[derive(Clone, Debug)]
pub struct Pressed(pub ClickEvent);

/// A change in a button action's lifecycle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ButtonActionEvent {
    /// The action started or stopped waiting.
    Pending(bool),
    /// The action returned an error.
    Error(SharedString),
    /// A new press cleared the previous error.
    ErrorCleared,
}

/// Unstyled entity adapter for button actions observed by the agent.
pub struct AgentButton {
    label: SharedString,
    content: Option<Panel>,
    focus: FocusHandle,
    disabled: bool,
    fieldset_disabled: bool,
    focusable_when_disabled: bool,
    pending: bool,
    running: bool,
    error: Option<SharedString>,
    action: Option<ButtonAction>,
    action_debug: Option<Box<dyn Fn(ButtonActionEvent)>>,
    pending_announcement: SharedString,
    announcement_timer: Option<gpui::Task<()>>,
    announce_pending: bool,
    pub(crate) activation: Option<DefaultActivation>,
}

impl std::fmt::Debug for AgentButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentButton")
            .field("label", &self.label)
            .field("focus", &self.focus)
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .field("pending", &self.pending)
            .field("running", &self.running)
            .field("error", &self.error)
            .field("action", &self.action)
            .field("pending_announcement", &self.pending_announcement)
            .field("announcement_timer", &self.announcement_timer)
            .field("announce_pending", &self.announce_pending)
            .field("activation", &self.activation)
            .finish_non_exhaustive()
    }
}

impl AgentButton {
    /// Creates an enabled button.
    pub fn new(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            content: None,
            focus: cx.focus_handle().tab_stop(true),
            disabled: false,
            fieldset_disabled: false,
            focusable_when_disabled: false,
            pending: false,
            running: false,
            error: None,
            action: None,
            action_debug: None,
            pending_announcement: "Loading".into(),
            announcement_timer: None,
            announce_pending: false,
            activation: None,
        }
    }

    /// Uses custom content while retaining the button's accessible label.
    #[must_use]
    pub fn with_content<E: IntoElement>(
        mut self,
        content: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(move |window, cx| {
            content(window, cx).into_any_element()
        }));
        self
    }

    /// Runs an asynchronous action on activation and keeps the button pending until it settles.
    #[must_use]
    pub fn with_async_action<F>(
        mut self,
        action: impl Fn(&ClickEvent, &mut Window, &mut App) -> F + 'static,
    ) -> Self
    where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.action = Some(ButtonAction::Async(Box::new(move |event, window, cx| {
            Box::pin(action(event, window, cx))
        })));
        self
    }

    /// Runs a synchronous action and exposes its error without entering pending state.
    #[must_use]
    pub fn with_action(
        mut self,
        action: impl Fn(&ClickEvent, &mut Window, &mut App) -> Result<(), SharedString> + 'static,
    ) -> Self {
        self.action = Some(ButtonAction::Sync(Box::new(action)));
        self
    }

    /// Sends action lifecycle changes to a caller-supplied debug sink.
    #[must_use]
    pub fn with_action_debug(mut self, debug: impl Fn(ButtonActionEvent) + 'static) -> Self {
        self.action_debug = Some(Box::new(debug));
        self
    }

    fn debug_action(&self, event: ButtonActionEvent) {
        if let Some(debug) = &self.action_debug {
            debug(event);
        }
    }

    fn record_action_result(&mut self, result: &Result<(), SharedString>) {
        self.error = result.as_ref().err().cloned();
        if let Some(error) = &self.error {
            self.debug_action(ButtonActionEvent::Error(error.clone()));
            if cfg!(debug_assertions) {
                eprintln!("AgentButton {:?}: an action failed: {error}", self.label);
            }
        }
    }

    /// Sets the live announcement for an action still pending after one second.
    /// An empty announcement silences it.
    #[must_use]
    pub fn with_pending_announcement(mut self, message: impl Into<SharedString>) -> Self {
        self.pending_announcement = message.into();
        self
    }

    /// Submits through the supplied native form handler on activation.
    #[must_use]
    pub fn with_submit(
        mut self,
        submit: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.activation = Some(DefaultActivation::Submit(Box::new(submit)));
        self
    }

    /// Opens the URL through the platform on activation and exposes a link role.
    #[must_use]
    pub fn with_link(mut self, url: impl Into<SharedString>) -> Self {
        self.activation = Some(DefaultActivation::Link(url.into()));
        self
    }

    /// Reports externally supplied pending state or an action in flight.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        self.pending || self.running
    }

    /// Returns the last action error. A new activation clears it.
    #[must_use]
    pub fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    fn is_disabled(&self) -> bool {
        self.disabled || self.fieldset_disabled
    }

    fn activate(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_disabled() || self.is_pending() {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if window.default_prevented() {
            return;
        }
        if matches!(self.activation, Some(DefaultActivation::Link(_))) && link_ignores(event) {
            return;
        }
        cx.stop_propagation();
        self.start(event, window, None, cx);
    }

    fn start(
        &mut self,
        event: &ClickEvent,
        window: &mut Window,
        completion: Option<futures_channel::oneshot::Sender<Result<(), String>>>,
        cx: &mut Context<Self>,
    ) {
        self.emit_press(event, cx);
        match &self.action {
            Some(ButtonAction::Sync(action)) => {
                let result = action(event, window, cx);
                self.record_action_result(&result);
                if let Some(done) = completion {
                    let _ = done.send(result.map_err(|error| error.to_string()));
                }
            }
            Some(ButtonAction::Async(action)) => {
                let future = action(event, window, cx);
                self.running = true;
                self.debug_action(ButtonActionEvent::Pending(true));
                self.sync_pending_announcement(cx);
                cx.spawn(async move |button, cx| {
                    let result = future.await;
                    let _ = button.update(cx, |button, cx| {
                        button.running = false;
                        button.debug_action(ButtonActionEvent::Pending(false));
                        button.record_action_result(&result);
                        button.sync_pending_announcement(cx);
                        cx.notify();
                    });
                    if let Some(done) = completion {
                        let _ = done.send(result.map_err(|error| error.to_string()));
                    }
                })
                .detach();
            }
            None => {}
        }
        cx.notify();
        if let Some(activation) = &self.activation {
            activation.run(event, window, cx);
        }
    }

    fn emit_press(&mut self, event: &ClickEvent, cx: &mut Context<Self>) {
        if self.error.take().is_some() {
            self.debug_action(ButtonActionEvent::ErrorCleared);
        }
        cx.emit(Pressed(event.clone()));
    }

    /// Suppresses activation and optionally retains the button's tab stop.
    pub fn set_disabled(&mut self, disabled: bool, keep_focusable: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.focusable_when_disabled = keep_focusable;
        cx.notify();
    }

    /// Suppresses further activation while the consumer's action is pending.
    pub fn set_pending(&mut self, pending: bool, cx: &mut Context<Self>) {
        self.pending = pending;
        self.sync_pending_announcement(cx);
        cx.notify();
    }

    fn sync_pending_announcement(&mut self, cx: &mut Context<Self>) {
        if !self.is_pending() {
            self.announcement_timer = None;
            self.announce_pending = false;
        } else if self.announcement_timer.is_none() && !self.pending_announcement.is_empty() {
            let delay = cx
                .background_executor()
                .timer(std::time::Duration::from_secs(1));
            self.announcement_timer = Some(cx.spawn(async move |button, cx| {
                delay.await;
                let _ = button.update(cx, |button, cx| {
                    button.announce_pending = true;
                    cx.notify();
                });
            }));
        }
    }
}

impl EventEmitter<Pressed> for AgentButton {}

impl Focusable for AgentButton {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AgentButton {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fieldset_disabled = crate::field::set_disables(&crate::kernel::Scope::current());
        let content = match &self.content {
            Some(content) => content(window, cx),
            None => self.label.clone().into_any_element(),
        };
        let mut element = div()
            .id("button")
            .role(Role::Button)
            .aria_label(self.label.clone())
            .child(content);
        if !self.is_disabled() || self.focusable_when_disabled {
            element = element.track_focus(&self.focus);
        }
        if self.is_disabled() || self.is_pending() {
            element = element
                .a11y_synthetic_children(|tree| mark_disabled(tree.parent_node()))
                .aria_description("Unavailable");
        }
        if let Some(activation) = &self.activation {
            element = element.role(activation.role());
        }
        if self.is_pending() {
            let announcement = self
                .announce_pending
                .then(|| self.pending_announcement.clone());
            element = element
                .aria_description("Pending")
                .a11y_synthetic_children(move |tree| {
                    let button = tree.parent_node();
                    mark_disabled(button);
                    button.set_busy();
                    if let Some(message) = announcement {
                        let mut status = gpui::accesskit::Node::new(Role::Status);
                        status.set_label(message.as_str());
                        status.set_live(gpui::accesskit::Live::Polite);
                        status.set_live_atomic();
                        tree.push_child(tree.synthetic_node_id("pending-status"), status);
                    }
                });
        } else if let Some(error) = &self.error {
            element = element.aria_description(error.clone());
        }
        element.on_click(cx.listener(Self::activate))
    }
}

impl Control for AgentButton {
    fn name(&self) -> (&str, &str) {
        ("button", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State::default();
        state
            .properties
            .insert("disabled".into(), self.is_disabled().into());
        let pending = self.is_pending();
        state.properties.insert("pending".into(), pending.into());
        if !pending && !self.is_disabled() {
            state.actions.push("press");
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if (action, args) != ("press", &[]) {
            return Err("Expected press without arguments".into());
        }
        if !self.inspect().actions.contains(&"press") {
            return Err("The button is unavailable for agent activation".into());
        }
        if self.action.is_some() || self.activation.is_some() {
            return Err("This button requires a window".into());
        }
        self.emit_press(
            &ClickEvent::Keyboard(gpui::KeyboardClickEvent {
                button: KeyboardButton::Enter,
                ..Default::default()
            }),
            cx,
        );
        Ok(())
    }
    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        if action != "press" || !args.is_empty() || self.is_disabled() || self.is_pending() {
            return Err("Button cannot be pressed".into());
        }
        let event = ClickEvent::Keyboard(gpui::KeyboardClickEvent {
            button: KeyboardButton::Enter,
            ..Default::default()
        });
        if self.action.is_none() {
            self.start(&event, window, None, cx);
            return Ok(None);
        }
        let (send, receive) = futures_channel::oneshot::channel();
        self.start(&event, window, Some(send), cx);
        Ok(Some(cx.spawn(async move |_, _| {
            receive
                .await
                .map_err(|_| "Button action was cancelled".to_owned())?
        })))
    }
}
