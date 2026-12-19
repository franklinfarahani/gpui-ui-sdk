//! Native pressable controls, disclosures, and pagination.

use crate::{
    agent::{Control, State, item_index},
    controls::{
        Accordion as AccordionModel, AccordionMode, Disclosure, Pagination as PageModel,
        PaginationItem,
    },
    navigation::{Item, NavigationKey, Orientation, RovingFocus},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, IntoElement, KeyDownEvent, KeyboardButton, Render, Role, SharedString,
    Stateful, Toggled, Window, div, prelude::*, px, rgb,
};

use serde_json::{Value, json};

type Panel = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

use std::{future::Future, pin::Pin, rc::Rc};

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

enum DefaultActivation {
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

    fn run(&self, event: &ClickEvent, window: &mut Window, cx: &mut App) {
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

/// A proposed state change that can be canceled before it is applied.
#[derive(Debug)]
pub struct ChangeRequest<'a, T> {
    /// Proposed value or change event.
    pub next: &'a T,
    /// Input that triggered the request, when applicable.
    pub source: Option<&'a ClickEvent>,
    canceled: bool,
}

impl<T> ChangeRequest<'_, T> {
    /// Rejects the proposed change and its default activation.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// Reports whether a handler has already rejected this request.
    #[must_use]
    pub fn is_canceled(&self) -> bool {
        self.canceled
    }

    fn allows(
        handler: Option<&ChangeHandler<T>>,
        next: &T,
        source: Option<&ClickEvent>,
        cx: &mut App,
    ) -> bool {
        let mut request = ChangeRequest {
            next,
            source,
            canceled: false,
        };
        if let Some(handler) = handler {
            handler(&mut request, cx);
        }
        !request.canceled
    }
}

type PageHref = Box<dyn Fn(usize) -> SharedString>;

type ChangeHandler<T> = Box<dyn Fn(&mut ChangeRequest<'_, T>, &mut App)>;

fn mark_disabled(node: &mut gpui::accesskit::Node) {
    node.set_disabled();
    node.remove_action(gpui::AccessibleAction::Click);
}

fn pressable(
    cx: &App,
    id: impl Into<ElementId>,
    label: SharedString,
    focus: Option<&FocusHandle>,
    disabled: bool,
) -> Stateful<Div> {
    let palette = crate::theme::Palette::get(cx);
    let element = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(gpui::transparent_black());
    let element = match focus {
        Some(focus) => element
            .track_focus(focus)
            .focus(|style| style.border_color(rgb(palette.accent))),
        None => element,
    };
    if disabled {
        element
            .a11y_synthetic_children(|tree| mark_disabled(tree.parent_node()))
            .aria_description("Unavailable")
            .text_color(rgb(palette.muted))
    } else {
        element
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette.highlight)))
    }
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

/// A native focusable action with optional pending and disabled states.
pub struct Button {
    label: SharedString,
    content: Option<Panel>,
    focus: FocusHandle,
    disabled: bool,
    focusable_when_disabled: bool,
    pending: bool,
    running: bool,
    error: Option<SharedString>,
    action: Option<ButtonAction>,
    action_debug: Option<Box<dyn Fn(ButtonActionEvent)>>,
    pending_announcement: SharedString,
    announcement_timer: Option<gpui::Task<()>>,
    announce_pending: bool,
    activation: Option<DefaultActivation>,
}

impl std::fmt::Debug for Button {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Button")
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

impl Button {
    /// Creates an enabled button.
    pub fn new(label: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            content: None,
            focus: cx.focus_handle().tab_stop(true),
            disabled: false,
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
                eprintln!("Button {:?}: an action failed: {error}", self.label);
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

    fn activate(&mut self, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled || self.is_pending() {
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

impl EventEmitter<Pressed> for Button {}

impl Focusable for Button {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Button {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.content {
            Some(content) => content(window, cx),
            None => self.label.clone().into_any_element(),
        };
        let mut element = pressable(
            cx,
            "button",
            self.label.clone(),
            (!self.disabled || self.focusable_when_disabled).then_some(&self.focus),
            self.disabled || self.is_pending(),
        )
        .child(content);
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

/// The visual and accessible press state of a standalone toggle.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ToggleState {
    /// Unpressed.
    #[default]
    Off,
    /// Pressed.
    On,
    /// Partially pressed. Activating chooses On.
    Mixed,
}

impl ToggleState {
    fn decorate(self, palette: crate::theme::Palette, element: Stateful<Div>) -> Stateful<Div> {
        match self {
            Self::Off => element.aria_toggled(Toggled::False),
            Self::On => element
                .aria_toggled(Toggled::True)
                .bg(rgb(palette.highlight)),
            Self::Mixed => element
                .aria_toggled(Toggled::Mixed)
                .bg(rgb(palette.highlight)),
        }
    }
}

/// A user changed the toggle's pressed state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ToggleChanged(pub ToggleState);

/// A pressable button that switches between on and off.
pub struct Toggle {
    label: SharedString,
    state: ToggleState,
    disabled: bool,
    focusable_when_disabled: bool,
    focus: FocusHandle,
    on_change: Option<ChangeHandler<ToggleChanged>>,
    controlled: bool,
}

impl std::fmt::Debug for Toggle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toggle")
            .field("label", &self.label)
            .field("state", &self.state)
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .field("focus", &self.focus)
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

impl Toggle {
    /// Creates a toggle with the supplied initial state.
    pub fn new(label: impl Into<SharedString>, state: ToggleState, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            state,
            disabled: false,
            focusable_when_disabled: false,
            focus: cx.focus_handle().tab_stop(true),
            on_change: None,
            controlled: false,
        }
    }

    /// Intercepts requested changes. In controlled mode, the owner applies the new value.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&mut ChangeRequest<'_, ToggleChanged>, &mut App) + 'static,
    ) -> Self {
        self.controlled = controlled;
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Returns its current pressed state.
    #[must_use]
    pub fn state(&self) -> ToggleState {
        self.state
    }

    /// Updates the pressed state programmatically.
    pub fn set_state(&mut self, state: ToggleState, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }

    /// Proposes an imperative change. A no-op, disabled toggle or veto returns false.
    pub fn set_pressed(&mut self, pressed: bool, cx: &mut Context<Self>) -> bool {
        let next = if pressed {
            ToggleState::On
        } else {
            ToggleState::Off
        };
        next != self.state && self.request_state(next, None, cx)
    }

    /// A mixed toggle becomes pressed on first activation.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.set_pressed(self.state != ToggleState::On, cx)
    }

    fn request_state(
        &mut self,
        state: ToggleState,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled {
            return false;
        }
        if state == self.state {
            return true;
        }
        let change = ToggleChanged(state);
        if !ChangeRequest::allows(self.on_change.as_ref(), &change, source, cx) {
            return false;
        }
        if !self.controlled {
            self.set_state(state, cx);
            cx.emit(change);
        }
        true
    }

    /// Suppresses activation and optionally retains the toggle's tab stop.
    pub fn set_disabled(&mut self, disabled: bool, keep_focusable: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.focusable_when_disabled = keep_focusable;
        cx.notify();
    }
}

impl EventEmitter<ToggleChanged> for Toggle {}

impl Focusable for Toggle {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Toggle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let element = self
            .state
            .decorate(
                crate::theme::Palette::get(cx),
                pressable(
                    cx,
                    "toggle",
                    self.label.clone(),
                    (!self.disabled || self.focusable_when_disabled).then_some(&self.focus),
                    self.disabled,
                ),
            )
            .child(self.label.clone());
        element.on_click(cx.listener(|this, source, window, cx| {
            if window.default_prevented() {
                return;
            }
            cx.stop_propagation();
            let state = if this.state == ToggleState::On {
                ToggleState::Off
            } else {
                ToggleState::On
            };
            if !this.request_state(state, Some(source), cx) {
                window.prevent_default();
            }
        }))
    }
}

/// A keyed command or toggle in a keyboard-navigable group.
pub struct GroupItem {
    key: SharedString,
    label: SharedString,
    content: Option<Panel>,
    separator_before: bool,
    disabled: bool,
    focusable_when_disabled: bool,
    activation: Option<DefaultActivation>,
    on_pressed_change: Option<ChangeHandler<ToggleChanged>>,
    toolbar_input: Option<gpui::Entity<crate::text::Input>>,
}

impl std::fmt::Debug for GroupItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupItem")
            .field("key", &self.key)
            .field("label", &self.label)
            .field("separator_before", &self.separator_before)
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .field("activation", &self.activation)
            .field("toolbar_input", &self.toolbar_input)
            .finish_non_exhaustive()
    }
}

impl GroupItem {
    /// Creates a group item with a unique key and accessible text.
    pub fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            content: None,
            separator_before: false,
            disabled: false,
            focusable_when_disabled: true,
            activation: None,
            on_pressed_change: None,
            toolbar_input: None,
        }
    }

    /// Renders a native text field when this item belongs to a toolbar.
    /// The toolbar owns its disabled and read-only state.
    #[must_use]
    pub fn with_toolbar_input(mut self, input: gpui::Entity<crate::text::Input>) -> Self {
        self.toolbar_input = Some(input);
        self
    }

    /// Intercepts the item's change before the parent group's change handler.
    #[must_use]
    pub fn with_on_pressed_change(
        mut self,
        handler: impl Fn(&mut ChangeRequest<'_, ToggleChanged>, &mut App) + 'static,
    ) -> Self {
        self.on_pressed_change = Some(Box::new(handler));
        self
    }

    /// Uses custom content and retains the accessible item label.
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

    /// Opens a native link when activated as a toolbar item.
    #[must_use]
    pub fn with_link(mut self, url: impl Into<SharedString>) -> Self {
        self.activation = Some(DefaultActivation::Link(url.into()));
        self
    }

    /// Runs a native form submit handler when activated as a toolbar item.
    #[must_use]
    pub fn with_submit(
        mut self,
        submit: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.activation = Some(DefaultActivation::Submit(Box::new(submit)));
        self
    }

    /// Places a structural separator before this command when used in a toolbar.
    #[must_use]
    pub fn separator_before(mut self) -> Self {
        self.separator_before = true;
        self
    }

    /// Disables activation and optionally skips the item in a toolbar.
    /// Toggle groups always keep disabled items reachable.
    #[must_use]
    pub fn disabled(mut self, keep_focusable: bool) -> Self {
        self.disabled = true;
        self.focusable_when_disabled = keep_focusable;
        self
    }
}

#[derive(Debug)]
struct Group {
    items: Vec<GroupItem>,
    handles: Vec<FocusHandle>,
    navigation: RovingFocus,
    remembered: Option<usize>,
    disabled: bool,
}

impl Group {
    fn new(items: Vec<GroupItem>, cx: &mut App) -> Self {
        let handles = items.iter().map(|_| cx.focus_handle()).collect();
        Self {
            items,
            handles,
            remembered: None,
            disabled: false,
            navigation: RovingFocus {
                orientation: Orientation::Horizontal,
                wrap: true,
                rtl: false,
            },
        }
    }

    fn disabled(&self, index: usize) -> bool {
        self.disabled || self.items[index].disabled
    }

    fn candidates(&self, toolbar: bool) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                (!toolbar || !self.disabled(index) || item.focusable_when_disabled).then_some(index)
            })
            .collect()
    }

    fn tab_stop(&self, candidates: &[usize], preferred: Option<usize>) -> Option<usize> {
        let position = |index| candidates.iter().position(|item| item == index);
        let items: Vec<_> = candidates
            .iter()
            .map(|&index| Item {
                label: String::new(),
                disabled: self.disabled(index),
            })
            .collect();
        RovingFocus::tab_stop(
            &items,
            self.remembered.as_ref().and_then(position),
            preferred.as_ref().and_then(position),
        )
        .map(|index| candidates[index])
    }

    fn root(&self, id: &'static str, role: Role, name: SharedString) -> Stateful<Div> {
        let element = div().id(id).role(role).aria_label(name).flex().gap_1();
        match self.navigation.orientation {
            Orientation::Vertical => element
                .flex_col()
                .aria_orientation(gpui::Orientation::Vertical),
            Orientation::Horizontal => element.aria_orientation(gpui::Orientation::Horizontal),
            Orientation::Both => element,
        }
    }

    fn item(
        &self,
        index: usize,
        focusable: bool,
        stop: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        let item = &self.items[index];
        let content = match &item.content {
            Some(content) => content(window, cx),
            None => item.label.clone().into_any_element(),
        };
        pressable(
            cx,
            ("item", index),
            item.label.clone(),
            focusable.then_some(&self.handles[index].clone().tab_stop(stop)),
            self.disabled(index),
        )
        .child(content)
    }

    fn navigate(&self, candidates: &[usize], index: usize, event: &KeyDownEvent) -> Option<usize> {
        let current = candidates
            .iter()
            .position(|&candidate| candidate == index)?;
        let items = vec![Item::default(); candidates.len()];
        self.navigation
            .navigate(&items, current, arrow_key(event)?)
            .map(|next| candidates[next])
    }

    fn focus(&mut self, index: usize, window: &mut Window, cx: &mut App) {
        self.remembered = Some(index);
        self.handles[index].focus(window, cx);
    }
}

fn arrow_key(event: &KeyDownEvent) -> Option<NavigationKey> {
    if event.keystroke.modifiers.modified() {
        return None;
    }
    Some(match event.keystroke.key.as_str() {
        "left" => NavigationKey::Left,
        "right" => NavigationKey::Right,
        "up" => NavigationKey::Up,
        "down" => NavigationKey::Down,
        "home" => NavigationKey::Home,
        "end" => NavigationKey::End,
        _ => return None,
    })
}

/// A user changed the set of pressed item keys, in presentation order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToggleGroupChanged(pub Vec<SharedString>);

/// Exclusive or independent toggles with a single roving tab stop.
pub struct ToggleGroup {
    name: SharedString,
    group: Group,
    selection: AccordionModel<SharedString>,
    empty_focus: FocusHandle,
    on_change: Option<ChangeHandler<ToggleGroupChanged>>,
    controlled: bool,
}

impl std::fmt::Debug for ToggleGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToggleGroup")
            .field("name", &self.name)
            .field("group", &self.group)
            .field("selection", &self.selection)
            .field("empty_focus", &self.empty_focus)
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

impl ToggleGroup {
    /// Creates a named group. Its item keys must be unique.
    pub fn new(
        name: impl Into<SharedString>,
        items: Vec<GroupItem>,
        multiple: bool,
        allow_empty: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mode = if multiple {
            AccordionMode::Multiple
        } else {
            AccordionMode::Single {
                collapsible: allow_empty,
            }
        };
        Self {
            name: name.into(),
            group: Group::new(items, cx),
            selection: AccordionModel::new(mode),
            empty_focus: cx.focus_handle(),
            on_change: None,
            controlled: false,
        }
    }

    /// Intercepts requested changes. In controlled mode, the owner applies the new value.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&mut ChangeRequest<'_, ToggleGroupChanged>, &mut App) + 'static,
    ) -> Self {
        self.controlled = controlled;
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Sets arrow-key orientation, wrapping, and horizontal direction.
    pub fn set_navigation(&mut self, navigation: RovingFocus, cx: &mut Context<Self>) {
        self.group.navigation = navigation;
        cx.notify();
    }

    /// Disables activation while keeping items keyboard reachable.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.group.disabled = disabled;
        cx.notify();
    }

    /// Returns pressed items in presentation order, followed by values without an item.
    #[must_use]
    pub fn pressed(&self) -> Vec<SharedString> {
        self.ordered_values(&self.selection)
    }

    fn ordered_values(&self, selection: &AccordionModel<SharedString>) -> Vec<SharedString> {
        self.group
            .items
            .iter()
            .filter(|item| selection.is_open(&item.key))
            .map(|item| item.key.clone())
            .chain(
                selection
                    .open_items()
                    .iter()
                    .filter(|key| !self.group.items.iter().any(|item| item.key == **key))
                    .cloned(),
            )
            .collect()
    }

    /// Replaces the owner's values, preserving keys without an item in their supplied order.
    pub fn set_values(
        &mut self,
        keys: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.selection.set_open_items(keys);
        cx.notify();
    }

    /// Replaces the pressed keys and ignores unrecognized keys.
    pub fn set_pressed(
        &mut self,
        keys: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.selection.set_open_items(
            keys.into_iter()
                .filter(|key| self.group.items.iter().any(|item| item.key == *key)),
        );
        cx.notify();
    }

    fn request_toggle(
        &mut self,
        index: usize,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut selection = self.selection.clone();
        if self.group.disabled(index) || !selection.toggle(self.group.items[index].key.clone()) {
            return false;
        }
        self.request_selection(selection, source.map(|_| index), source, cx)
    }

    fn request_selection(
        &mut self,
        selection: AccordionModel<SharedString>,
        clicked_index: Option<usize>,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let change = ToggleGroupChanged(self.ordered_values(&selection));
        if change.0 == self.pressed() {
            return true;
        }
        let items_allow_change = self.group.items.iter().enumerate().all(|(index, item)| {
            if clicked_index.is_some_and(|clicked| clicked != index) {
                return true;
            }
            let pressed = selection.is_open(&item.key);
            if pressed == self.selection.is_open(&item.key) {
                return true;
            }
            let change = ToggleChanged(if pressed {
                ToggleState::On
            } else {
                ToggleState::Off
            });
            ChangeRequest::allows(item.on_pressed_change.as_ref(), &change, source, cx)
        });
        if !items_allow_change
            || !ChangeRequest::allows(self.on_change.as_ref(), &change, source, cx)
        {
            return false;
        }
        if !self.controlled {
            self.selection = selection;
            cx.emit(change);
            cx.notify();
        }
        true
    }

    fn stop(&self) -> Option<usize> {
        let preferred = self
            .group
            .items
            .iter()
            .enumerate()
            .position(|(index, item)| {
                !self.group.disabled(index) && self.selection.is_open(&item.key)
            });
        self.group
            .tab_stop(&self.group.candidates(false), preferred)
    }
}

impl EventEmitter<ToggleGroupChanged> for ToggleGroup {}

impl Focusable for ToggleGroup {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.stop()
            .map(|index| self.group.handles[index].clone())
            .unwrap_or_else(|| self.empty_focus.clone())
    }
}

impl Render for ToggleGroup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stop = self.stop();
        self.group
            .root("toggle-group", Role::Group, self.name.clone())
            .tab_group()
            .children(self.group.items.iter().enumerate().map(|(index, item)| {
                let state = if self.selection.is_open(&item.key) {
                    ToggleState::On
                } else {
                    ToggleState::Off
                };
                let element = state
                    .decorate(
                        crate::theme::Palette::get(cx),
                        self.group
                            .item(index, true, stop == Some(index), window, cx),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if let Some(target) =
                            this.group
                                .navigate(&this.group.candidates(false), index, event)
                        {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.group.focus(target, window, cx);
                            cx.notify();
                        }
                    }));
                element.on_click(cx.listener(move |this, source, window, cx| {
                    if window.default_prevented() {
                        return;
                    }
                    cx.stop_propagation();
                    if !this.request_toggle(index, Some(source), cx) {
                        window.prevent_default();
                    }
                    this.group.focus(index, window, cx);
                    cx.notify();
                }))
            }))
    }
}

/// A toolbar command was activated.
#[derive(Clone, Debug)]
pub struct ToolbarPressed {
    /// The command's key.
    pub key: SharedString,
    /// The interaction that activated it.
    pub source: ClickEvent,
}

/// A node in a toolbar. Every command shares one roving tab stop.
#[derive(Debug)]
pub enum ToolbarItem {
    /// A pressable command or link.
    Command(GroupItem),
    /// A structural separator across the toolbar's orientation.
    Separator,
    /// An exclusive selection whose segments share the toolbar's tab stop.
    Segmented {
        /// Accessible name of the radio group.
        label: SharedString,
        /// Segments in presentation order. Their keys must be unique within the toolbar.
        items: Vec<GroupItem>,
        /// The initially checked segment's key, if any.
        selected: Option<SharedString>,
    },
    /// An accessible group whose disabled state applies to all descendants.
    Group {
        /// Accessible group name.
        label: SharedString,
        /// Whether descendant activation is disabled.
        disabled: bool,
        /// Nodes in presentation and keyboard order.
        items: Vec<ToolbarItem>,
    },
}

#[derive(Debug)]
enum ToolbarNode {
    Command(usize),
    Separator,
    Group(SharedString, bool, Vec<Self>),
    Segmented(SharedString, bool, Vec<Self>),
}

impl ToolbarNode {
    fn collect(
        nodes: Vec<ToolbarItem>,
        disabled: bool,
        commands: &mut Vec<GroupItem>,
        inherited_disabled: &mut Vec<bool>,
        segment_groups: &mut Vec<Option<usize>>,
        selections: &mut Vec<Option<SharedString>>,
    ) -> Vec<Self> {
        nodes
            .into_iter()
            .map(|node| match node {
                ToolbarItem::Command(mut command) => {
                    command.disabled |= disabled;
                    let index = commands.len();
                    commands.push(command);
                    inherited_disabled.push(disabled);
                    segment_groups.push(None);
                    Self::Command(index)
                }
                ToolbarItem::Separator => Self::Separator,
                ToolbarItem::Group {
                    label,
                    disabled: group_disabled,
                    items,
                } => Self::Group(
                    label,
                    disabled || group_disabled,
                    Self::collect(
                        items,
                        disabled || group_disabled,
                        commands,
                        inherited_disabled,
                        segment_groups,
                        selections,
                    ),
                ),
                ToolbarItem::Segmented {
                    label,
                    items,
                    selected,
                } => {
                    let group = selections.len();
                    selections
                        .push(selected.filter(|key| items.iter().any(|item| item.key == *key)));
                    let start = commands.len();
                    let nodes = Self::collect(
                        items.into_iter().map(ToolbarItem::Command).collect(),
                        disabled,
                        commands,
                        inherited_disabled,
                        segment_groups,
                        selections,
                    );
                    segment_groups[start..].fill(Some(group));
                    Self::Segmented(label, disabled, nodes)
                }
            })
            .collect()
    }
}

/// A named, oriented set of commands with a roving tab stop.
#[derive(Debug)]
pub struct Toolbar {
    name: SharedString,
    group: Group,
    nodes: Vec<ToolbarNode>,
    inherited_disabled: Vec<bool>,
    segment_groups: Vec<Option<usize>>,
    selections: Vec<Option<SharedString>>,
    focus_observers: Vec<gpui::Subscription>,
    empty_focus: FocusHandle,
}

impl Toolbar {
    /// Creates a toolbar with a fixed list of uniquely keyed commands.
    pub fn new(
        name: impl Into<SharedString>,
        items: Vec<GroupItem>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_items(
            name,
            items.into_iter().map(ToolbarItem::Command).collect(),
            cx,
        )
    }

    /// Creates a toolbar with named nested groups, commands, and separators.
    pub fn with_items(
        name: impl Into<SharedString>,
        items: Vec<ToolbarItem>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut commands = Vec::new();
        let mut inherited_disabled = Vec::new();
        let mut segment_groups = Vec::new();
        let mut selections = Vec::new();
        let nodes = ToolbarNode::collect(
            items,
            false,
            &mut commands,
            &mut inherited_disabled,
            &mut segment_groups,
            &mut selections,
        );
        let mut toolbar = Self {
            name: name.into(),
            group: Group::new(commands, cx),
            nodes,
            inherited_disabled,
            segment_groups,
            selections,
            focus_observers: Vec::new(),
            empty_focus: cx.focus_handle(),
        };
        for (index, item) in toolbar.group.items.iter().enumerate() {
            if let Some(input) = &item.toolbar_input {
                toolbar.group.handles[index] = input.read(cx).focus_handle(cx);
                toolbar.sync_input(index, cx);
            }
        }
        toolbar
    }

    /// Reports whether the keyed segment is selected.
    #[must_use]
    pub fn is_segment_selected(&self, key: &str) -> bool {
        self.selections
            .iter()
            .flatten()
            .any(|selected| selected.as_ref() == key)
    }

    fn emit_command(&self, index: usize, source: &ClickEvent, cx: &mut Context<Self>) {
        cx.emit(ToolbarPressed {
            key: self.group.items[index].key.clone(),
            source: source.clone(),
        });
    }

    fn activate_command(
        &mut self,
        index: usize,
        source: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(group) = self.segment_groups[index] {
            let key = &self.group.items[index].key;
            if self.selections[group].as_ref() == Some(key) {
                return;
            }
            self.selections[group] = Some(key.clone());
        }
        self.emit_command(index, source, cx);
        if let Some(activation) = &self.group.items[index].activation {
            activation.run(source, window, cx);
        }
    }

    /// Sets arrow-key orientation, wrapping, and horizontal direction.
    pub fn set_navigation(&mut self, navigation: RovingFocus, cx: &mut Context<Self>) {
        self.group.navigation = navigation;
        cx.notify();
    }

    /// Disables every command and makes focusable fields read only.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.group.disabled != disabled {
            self.group.disabled = disabled;
            for index in 0..self.group.items.len() {
                self.sync_input(index, cx);
            }
            cx.notify();
        }
    }

    /// Updates the availability of a command identified by its key.
    pub fn set_command_disabled(&mut self, key: &str, disabled: bool, cx: &mut Context<Self>) {
        if let Some(index) = self
            .group
            .items
            .iter()
            .position(|item| item.key.as_ref() == key)
        {
            let disabled = disabled || self.inherited_disabled[index];
            if self.group.items[index].disabled != disabled {
                self.group.items[index].disabled = disabled;
                self.sync_input(index, cx);
                cx.notify();
            }
        }
    }

    fn sync_input(&self, index: usize, cx: &mut App) {
        let item = &self.group.items[index];
        if let Some(input) = &item.toolbar_input {
            let disabled = self.group.disabled(index);
            input.update(cx, |input, cx| {
                input.set_disabled(disabled && !item.focusable_when_disabled, cx);
                input.set_read_only(disabled && item.focusable_when_disabled, cx);
            });
        }
    }

    fn separator(&self, id: impl Into<ElementId>) -> Separator {
        let orientation = if self.group.navigation.orientation == Orientation::Vertical {
            gpui::Orientation::Horizontal
        } else {
            gpui::Orientation::Vertical
        };
        Separator::new(id, orientation)
    }

    fn render_nodes(
        &self,
        nodes: &[ToolbarNode],
        candidates: &[usize],
        stop: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut children = Vec::new();
        for (position, node) in nodes.iter().enumerate() {
            match node {
                ToolbarNode::Separator => {
                    children.push(self.separator(("separator", position)).into_any_element())
                }
                ToolbarNode::Group(label, disabled, nodes)
                | ToolbarNode::Segmented(label, disabled, nodes) => {
                    let role = if matches!(node, ToolbarNode::Segmented(..)) {
                        Role::RadioGroup
                    } else {
                        Role::Group
                    };
                    let disabled = *disabled || self.group.disabled;
                    children.push(
                        self.group
                            .root("toolbar-group", role, label.clone())
                            .id(("toolbar-group", position))
                            .a11y_synthetic_children(move |tree| {
                                if disabled {
                                    tree.parent_node().set_disabled();
                                }
                            })
                            .children(self.render_nodes(nodes, candidates, stop, window, cx))
                            .into_any_element(),
                    );
                }
                ToolbarNode::Command(index) => {
                    let index = *index;
                    let item = &self.group.items[index];
                    if item.separator_before {
                        children.push(
                            self.separator(("command-separator", index))
                                .into_any_element(),
                        );
                    }
                    let navigate = cx.listener(move |this, event, window, cx| {
                        if !window.default_prevented()
                            && let Some(target) =
                                this.group
                                    .navigate(&this.group.candidates(true), index, event)
                        {
                            window.prevent_default();
                            cx.stop_propagation();
                            this.group.focus(target, window, cx);
                            if let Some(input) = &this.group.items[target].toolbar_input {
                                let forward = match arrow_key(event) {
                                    Some(NavigationKey::End | NavigationKey::Down) => true,
                                    Some(NavigationKey::Left) => this.group.navigation.rtl,
                                    Some(NavigationKey::Right) => !this.group.navigation.rtl,
                                    _ => false,
                                };
                                input.update(cx, |input, cx| {
                                    let caret = if forward {
                                        input.value().encode_utf16().count()
                                    } else {
                                        0
                                    };
                                    input.set_selected_text_range(caret..caret, window, cx);
                                });
                            }
                            cx.notify();
                        }
                    });
                    if let Some(input) = &item.toolbar_input {
                        self.group.handles[index]
                            .clone()
                            .tab_stop(stop == Some(index));
                        children.push(
                            div()
                                .id(("field", index))
                                .capture_key_down({
                                    let input = input.clone();
                                    let rtl = self.group.navigation.rtl;
                                    move |event, window, cx| {
                                        let field = input.read(cx);
                                        if field.is_composing()
                                            || !match event.keystroke.key.as_str() {
                                                "left" if !rtl => field.caret_at_start(),
                                                "right" if rtl => field.caret_at_start(),
                                                "left" | "right" => field.caret_at_end(),
                                                "home" | "end" => false,
                                                _ => true,
                                            }
                                        {
                                            return;
                                        }
                                        navigate(event, window, cx);
                                    }
                                })
                                .child(input.clone())
                                .into_any_element(),
                        );
                        continue;
                    }
                    let mut element = self
                        .group
                        .item(
                            index,
                            candidates.contains(&index),
                            stop == Some(index),
                            window,
                            cx,
                        )
                        .on_key_down(navigate);
                    if self.segment_groups[index].is_some() {
                        let checked = self.is_segment_selected(&item.key);
                        element = element.role(Role::RadioButton).aria_toggled(checked.into());
                    } else if let Some(activation) = &item.activation {
                        element = element.role(activation.role());
                    }
                    element = element.on_click(cx.listener(
                        move |this, source: &ClickEvent, window, cx| {
                            if window.default_prevented() {
                                return;
                            }
                            cx.stop_propagation();
                            if this.group.disabled(index) {
                                window.prevent_default();
                                return;
                            }
                            let item = &this.group.items[index];
                            if matches!(item.activation, Some(DefaultActivation::Link(_)))
                                && link_ignores(source)
                            {
                                return;
                            }
                            this.group.focus(index, window, cx);
                            this.activate_command(index, source, window, cx);
                            cx.notify();
                        },
                    ));
                    children.push(element.into_any_element());
                }
            }
        }
        children
    }
}

impl EventEmitter<ToolbarPressed> for Toolbar {}

impl Toolbar {
    fn agent_buttons(&self) -> impl Iterator<Item = (usize, &GroupItem)> {
        self.group.items.iter().enumerate().filter(|(index, item)| {
            self.segment_groups[*index].is_none()
                && item.toolbar_input.is_none()
                && !matches!(item.activation, Some(DefaultActivation::Link(_)))
        })
    }

    fn agent_command(&self, action: &str, args: &[Value]) -> Result<usize, String> {
        let ("press", [Value::String(label)]) = (action, args) else {
            return Err("Expected press with the button's text".into());
        };
        let words = |text: &str| {
            crate::fold(text)
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let exact = crate::fold(label);
        let requested = words(label);
        let mut best = None;
        let mut ambiguous = false;
        for (index, item) in self.agent_buttons() {
            let label_words = words(&item.label);
            let rank = if crate::fold(&item.label) == exact {
                0
            } else if !requested.is_empty()
                && format!(" {label_words} ").contains(&format!(" {requested} "))
            {
                1
            } else {
                let mut label = label_words.split_whitespace();
                let mut asked = requested.split_whitespace();
                if label.next() != asked.next()
                    || label.clone().next().is_none()
                    || !label.all(|word| asked.by_ref().any(|part| part == word))
                {
                    continue;
                }
                2
            };
            match best {
                Some((previous, _)) if previous < rank => {}
                Some((previous, _)) if previous == rank => ambiguous = true,
                _ => {
                    best = Some((rank, index));
                    ambiguous = false;
                }
            }
        }
        if ambiguous {
            return Err(format!("More than one toolbar button matches {label:?}"));
        }
        let (_, index) = best.ok_or_else(|| format!("No toolbar button matches {label:?}"))?;
        if self.group.disabled(index) {
            return Err(format!(
                "Toolbar button {:?} is disabled",
                self.group.items[index].label
            ));
        }
        Ok(index)
    }
}

impl Control for Toolbar {
    fn name(&self) -> (&str, &str) {
        ("toolbar", &self.name)
    }

    fn inspect(&self) -> State {
        let buttons: Vec<_> = self
            .agent_buttons()
            .map(|(_, item)| item.label.as_ref())
            .collect();
        let actions: &[_] = if buttons.is_empty() { &[] } else { &["press"] };
        let mut state = agent_state(Value::Null, self.group.disabled, actions);
        if !buttons.is_empty() {
            state.properties.insert("buttons".into(), json!(buttons));
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let index = self.agent_command(action, args)?;
        if self.group.items[index].activation.is_some() {
            return Err("This toolbar button requires a window".into());
        }
        self.emit_command(index, &toolbar_agent_click(), cx);
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        let index = self.agent_command(action, args)?;
        self.activate_command(index, &toolbar_agent_click(), window, cx);
        Ok(None)
    }
}

fn toolbar_agent_click() -> ClickEvent {
    ClickEvent::Keyboard(gpui::KeyboardClickEvent {
        button: KeyboardButton::Enter,
        ..Default::default()
    })
}

impl Focusable for Toolbar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.group
            .tab_stop(&self.group.candidates(true), None)
            .map(|index| self.group.handles[index].clone())
            .unwrap_or_else(|| self.empty_focus.clone())
    }
}

impl Render for Toolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.focus_observers.is_empty() {
            self.focus_observers = self
                .group
                .handles
                .iter()
                .enumerate()
                .map(|(index, handle)| {
                    cx.on_focus(handle, window, move |this, _, cx| {
                        if this.group.remembered != Some(index) {
                            this.group.remembered = Some(index);
                            cx.notify();
                        }
                    })
                })
                .collect();
        }
        let candidates = self.group.candidates(true);
        let stop = self.group.tab_stop(&candidates, None);
        self.group
            .root("toolbar", Role::Toolbar, self.name.clone())
            .a11y_synthetic_children({
                let disabled = self.group.disabled;
                move |tree| {
                    if disabled {
                        tree.parent_node().set_disabled();
                    }
                }
            })
            .tab_group()
            .children(self.render_nodes(&self.nodes, &candidates, stop, window, cx))
    }
}

/// A nonfocusable line with optional separator semantics.
#[derive(Debug, IntoElement)]
pub struct Separator {
    id: ElementId,
    orientation: gpui::Orientation,
    decorative: bool,
}

impl Separator {
    /// Creates a structural separator with the given orientation.
    pub fn new(id: impl Into<ElementId>, orientation: gpui::Orientation) -> Self {
        Self {
            id: id.into(),
            orientation,
            decorative: false,
        }
    }

    /// Hides the separator from assistive technology.
    #[must_use]
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }
}

impl gpui::RenderOnce for Separator {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let element = div().id(self.id).bg(rgb(palette.border));
        let element = match self.orientation {
            gpui::Orientation::Horizontal => element.h(px(1.)).w_full(),
            gpui::Orientation::Vertical => element.w(px(1.)).self_stretch(),
        };
        if self.decorative {
            element
        } else {
            element
                .role(Role::Splitter)
                .aria_orientation(self.orientation)
        }
    }
}

/// A user opened or closed a collapsible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollapsibleChanged(pub bool);

/// A focusable trigger and a body shown only while open.
pub struct Collapsible {
    label: SharedString,
    disclosure: Disclosure,
    disabled: bool,
    focus: FocusHandle,
    body: Panel,
    keep_mounted: bool,
    space_down: bool,
    blur: Option<gpui::Subscription>,
    on_change: Option<ChangeHandler<CollapsibleChanged>>,
    controlled: bool,
}

impl std::fmt::Debug for Collapsible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collapsible")
            .field("label", &self.label)
            .field("disclosure", &self.disclosure)
            .field("disabled", &self.disabled)
            .field("focus", &self.focus)
            .field("keep_mounted", &self.keep_mounted)
            .field("space_down", &self.space_down)
            .field("blur", &self.blur)
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

impl Collapsible {
    /// Creates a disclosure. The body factory runs while the panel is open.
    pub fn new<E: IntoElement>(
        label: impl Into<SharedString>,
        open: bool,
        body: impl Fn(&mut Window, &mut App) -> E + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            disclosure: Disclosure { open },
            disabled: false,
            focus: cx.focus_handle().tab_stop(true),
            body: Box::new(move |window, cx| body(window, cx).into_any_element()),
            keep_mounted: false,
            space_down: false,
            blur: None,
            on_change: None,
            controlled: false,
        }
    }

    /// Intercepts requested changes. In controlled mode, the owner applies the new value.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&mut ChangeRequest<'_, CollapsibleChanged>, &mut App) + 'static,
    ) -> Self {
        self.controlled = controlled;
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Retains the panel while closed and hides it from layout and assistive technology.
    #[must_use]
    pub fn keep_mounted(mut self) -> Self {
        self.keep_mounted = true;
        self
    }

    /// Reports whether the panel is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.disclosure.open
    }

    /// Opens or closes the panel programmatically.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.disclosure.open = open;
        cx.notify();
    }

    /// Disables activation while retaining trigger focusability.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.space_down = false;
        cx.notify();
    }

    /// Requests an imperative open or close. Disabling the trigger still permits programmatic changes.
    pub fn change_open(&mut self, open: bool, cx: &mut Context<Self>) -> bool {
        open != self.is_open() && self.request_open(open, None, cx)
    }

    /// Proposes the opposite of the current open state.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.change_open(!self.is_open(), cx)
    }

    fn keyboard_press(
        &mut self,
        button: KeyboardButton,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let source = ClickEvent::Keyboard(gpui::KeyboardClickEvent {
            button,
            ..Default::default()
        });
        if !self.request_open(!self.is_open(), Some(&source), cx) {
            window.prevent_default();
        }
    }

    fn request_open(
        &mut self,
        open: bool,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled && source.is_some() {
            return false;
        }
        if open == self.is_open() {
            return true;
        }
        let change = CollapsibleChanged(open);
        if !ChangeRequest::allows(self.on_change.as_ref(), &change, source, cx) {
            return false;
        }
        if !self.controlled {
            self.set_open(open, cx);
            cx.emit(change);
        }
        true
    }
}

impl EventEmitter<CollapsibleChanged> for Collapsible {}

impl Focusable for Collapsible {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Collapsible {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.blur.is_none() {
            self.blur = Some(cx.on_blur(&self.focus.clone(), window, |this, _, _| {
                this.space_down = false;
            }));
        }
        let open = self.is_open();
        let disabled = self.disabled;
        let trigger = pressable(
            cx,
            "trigger",
            self.label.clone(),
            Some(&self.focus),
            disabled,
        )
        .aria_expanded(open)
        .child(self.label.clone())
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers.modified()
                || window.default_prevented()
                || !this.focus.is_focused(window)
            {
                return;
            }
            match event.keystroke.key.as_str() {
                "enter" => {
                    if !event.is_held {
                        this.keyboard_press(KeyboardButton::Enter, window, cx);
                    }
                }
                "space" => {
                    if !event.is_held {
                        this.space_down = !this.disabled;
                    }
                }
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
        }))
        .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, window, cx| {
            if event.keystroke.key != "space" || !this.focus.is_focused(window) {
                return;
            }
            let pressed = std::mem::take(&mut this.space_down);
            if pressed && !window.default_prevented() && !event.keystroke.modifiers.modified() {
                this.keyboard_press(KeyboardButton::Space, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
        }))
        .on_click(cx.listener(|this, source, window, cx| {
            if matches!(source, ClickEvent::Keyboard(_)) || window.default_prevented() {
                return;
            }
            cx.stop_propagation();
            if !this.request_open(!this.is_open(), Some(source), cx) {
                window.prevent_default();
            }
        }));
        div()
            .id("collapsible")
            .role(Role::Group)
            .a11y_synthetic_children(move |tree| {
                if disabled {
                    tree.parent_node().set_disabled();
                }
            })
            .flex()
            .flex_col()
            .child(trigger)
            .children((open || self.keep_mounted).then(|| {
                let panel = div()
                    .id("panel")
                    .role(Role::Group)
                    .a11y_synthetic_children(move |tree| {
                        let node = tree.parent_node();
                        if disabled {
                            mark_disabled(node);
                        }
                        if !open {
                            node.set_hidden();
                        }
                    })
                    .child((self.body)(window, cx));
                if open { panel } else { panel.hidden() }
            }))
    }
}

/// A keyed disclosure panel in an accordion.
pub struct AccordionItem {
    key: SharedString,
    label: SharedString,
    disabled: bool,
    body: Panel,
    keep_mounted: bool,
    on_open_change: Option<ChangeHandler<CollapsibleChanged>>,
}

impl std::fmt::Debug for AccordionItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccordionItem")
            .field("key", &self.key)
            .field("label", &self.label)
            .field("disabled", &self.disabled)
            .field("keep_mounted", &self.keep_mounted)
            .finish_non_exhaustive()
    }
}

impl AccordionItem {
    /// Creates a panel whose body factory runs while the panel is open.
    pub fn new<E: IntoElement>(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        body: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            disabled: false,
            body: Box::new(move |window, cx| body(window, cx).into_any_element()),
            keep_mounted: false,
            on_open_change: None,
        }
    }

    /// Keeps the panel body in the element tree when closed, hidden from display and focus.
    #[must_use]
    pub fn keep_mounted(mut self, keep: bool) -> Self {
        self.keep_mounted = keep;
        self
    }

    /// Intercepts the item's change before the parent group's change handler.
    #[must_use]
    pub fn with_on_open_change(
        mut self,
        handler: impl Fn(&mut ChangeRequest<'_, CollapsibleChanged>, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Box::new(handler));
        self
    }

    /// Keeps the trigger focusable and prevents user activation.
    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
}

/// A user changed the open panels, in opening order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccordionChanged(pub Vec<SharedString>);

/// A vertical set of disclosure panels supporting exclusive or multiple opening.
pub struct Accordion {
    name: SharedString,
    model: AccordionModel<SharedString>,
    mode: AccordionMode,
    items: Vec<AccordionItem>,
    disabled: bool,
    handles: Vec<FocusHandle>,
    empty_focus: FocusHandle,
    on_change: Option<ChangeHandler<AccordionChanged>>,
    controlled: bool,
}

impl std::fmt::Debug for Accordion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Accordion")
            .field("name", &self.name)
            .field("model", &self.model)
            .field("mode", &self.mode)
            .field("items", &self.items)
            .field("disabled", &self.disabled)
            .field("handles", &self.handles)
            .field("empty_focus", &self.empty_focus)
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

impl Accordion {
    /// Creates an accordion with all panels closed. Item keys must be unique.
    pub fn new(
        name: impl Into<SharedString>,
        items: Vec<AccordionItem>,
        mode: AccordionMode,
        cx: &mut Context<Self>,
    ) -> Self {
        let handles = items
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        Self {
            name: name.into(),
            model: AccordionModel::new(mode),
            mode,
            items,
            handles,
            disabled: false,
            empty_focus: cx.focus_handle(),
            on_change: None,
            controlled: false,
        }
    }

    /// Intercepts requested changes. In controlled mode, the owner applies the new value.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&mut ChangeRequest<'_, AccordionChanged>, &mut App) + 'static,
    ) -> Self {
        self.controlled = controlled;
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Returns the open panel keys in opening order.
    #[must_use]
    pub fn open_items(&self) -> &[SharedString] {
        self.model.open_items()
    }

    /// Replaces the open keys. Unrecognized keys are ignored.
    pub fn set_open_items(
        &mut self,
        keys: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) {
        let model = self.model_with(keys);
        if model.open_items() != self.model.open_items() {
            self.model = model;
            cx.notify();
        }
    }

    fn model_with(
        &self,
        keys: impl IntoIterator<Item = SharedString>,
    ) -> AccordionModel<SharedString> {
        let mut model = AccordionModel::new(self.mode);
        model.set_open_items(
            keys.into_iter()
                .filter(|key| self.items.iter().any(|item| item.key == *key)),
        );
        model
    }

    /// Proposes a replacement to item handlers and then the group. Returns false for
    /// a veto or unchanged selection. Controlled owners apply requests with [`Self::set_open_items`].
    pub fn change_open_items(
        &mut self,
        keys: impl IntoIterator<Item = SharedString>,
        cx: &mut Context<Self>,
    ) -> bool {
        let model = self.model_with(keys);
        self.request_open_items(model, None, cx)
    }

    /// Requests a specific panel state. Explicit requests can address disabled triggers.
    pub fn change_open(&mut self, key: &str, open: bool, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.items.iter().find(|item| item.key.as_ref() == key) else {
            return false;
        };
        if self.model.is_open(&item.key) == open {
            return false;
        }
        let mut model = self.model.clone();
        model.toggle(item.key.clone()) && self.request_open_items(model, None, cx)
    }

    /// Requests that every enabled panel open in registration order, after those already open.
    pub fn open_all(&mut self, cx: &mut Context<Self>) -> bool {
        if self.mode != AccordionMode::Multiple || self.disabled {
            return false;
        }
        let enabled = self
            .items
            .iter()
            .filter(|item| !item.disabled)
            .map(|item| item.key.clone());
        let model = self.model_with(self.open_items().iter().cloned().chain(enabled));
        self.request_open_items(model, None, cx)
    }

    /// Requests closure of every enabled panel that can collapse.
    pub fn close_all(&mut self, cx: &mut Context<Self>) -> bool {
        if self.disabled || self.mode == (AccordionMode::Single { collapsible: false }) {
            return false;
        }
        let keep = self.open_items().iter().filter(|key| {
            self.items
                .iter()
                .any(|item| item.disabled && item.key == **key)
        });
        let model = self.model_with(keep.cloned());
        self.request_open_items(model, None, cx)
    }

    /// Disables activation while keeping triggers in the tab order.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    fn request_toggle(
        &mut self,
        index: usize,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut model = self.model.clone();
        if self.trigger_disabled(index) || !model.toggle(self.items[index].key.clone()) {
            return false;
        }
        self.request_open_items(model, source, cx)
    }

    fn request_open_items(
        &mut self,
        model: AccordionModel<SharedString>,
        source: Option<&ClickEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.model.open_items() == model.open_items() {
            return false;
        }
        let change = AccordionChanged(model.open_items().to_vec());
        let items_allow_change = self
            .model
            .open_items()
            .iter()
            .filter(|key| !model.is_open(key))
            .map(|key| (key, false))
            .chain(
                model
                    .open_items()
                    .iter()
                    .filter(|key| !self.model.is_open(key))
                    .map(|key| (key, true)),
            )
            .all(|(key, open)| {
                let handler = self
                    .items
                    .iter()
                    .find(|item| &item.key == key)
                    .and_then(|item| item.on_open_change.as_ref());
                ChangeRequest::allows(handler, &CollapsibleChanged(open), source, cx)
            });
        if !items_allow_change
            || !ChangeRequest::allows(self.on_change.as_ref(), &change, source, cx)
        {
            return false;
        }
        if !self.controlled {
            self.model = model;
            cx.emit(change);
            cx.notify();
        }
        true
    }

    fn trigger_disabled(&self, index: usize) -> bool {
        let item = &self.items[index];
        self.disabled
            || item.disabled
            || (self.mode == (AccordionMode::Single { collapsible: false })
                && self.model.is_open(&item.key))
    }
}

impl EventEmitter<AccordionChanged> for Accordion {}

impl Focusable for Accordion {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.handles.first().unwrap_or(&self.empty_focus).clone()
    }
}

impl Render for Accordion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("accordion")
            .role(Role::Group)
            .aria_label(self.name.clone())
            .flex()
            .flex_col()
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let open = self.model.is_open(&item.key);
                let disabled = self.trigger_disabled(index);
                let trigger = pressable(
                    cx,
                    ("trigger", index),
                    item.label.clone(),
                    Some(&self.handles[index]),
                    disabled,
                )
                .aria_expanded(open)
                .child(item.label.clone())
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    let last = this.items.len() - 1;
                    let next = match arrow_key(event) {
                        Some(NavigationKey::Down) => {
                            if index == last {
                                0
                            } else {
                                index + 1
                            }
                        }
                        Some(NavigationKey::Up) => {
                            if index == 0 {
                                last
                            } else {
                                index - 1
                            }
                        }
                        Some(NavigationKey::Home) => 0,
                        Some(NavigationKey::End) => last,
                        _ => return,
                    };
                    window.prevent_default();
                    cx.stop_propagation();
                    this.handles[next].focus(window, cx);
                }));
                let trigger = if disabled {
                    trigger
                } else {
                    trigger.on_click(cx.listener(move |this, source, _, cx| {
                        if !this.trigger_disabled(index) {
                            cx.stop_propagation();
                            this.request_toggle(index, Some(source), cx);
                        }
                    }))
                };
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id(("heading", index))
                            .role(Role::Heading)
                            .aria_level(3)
                            .child(trigger),
                    )
                    .children((open || item.keep_mounted).then(|| {
                        div()
                            .id(("panel", index))
                            .when(open, |d| {
                                d.role(Role::Region).aria_label(item.label.clone())
                            })
                            .when(!open, |d| d.hidden())
                            .child((item.body)(window, cx))
                    }))
            }))
    }
}

/// What caused a page change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageChangeSource {
    /// A numbered page was pressed.
    Page,
    /// The Previous command was pressed.
    Previous,
    /// The Next command was pressed.
    Next,
    /// The First command was pressed.
    First,
    /// The Last command was pressed.
    Last,
    /// A caller set the page.
    Programmatic,
}

/// The displayed page changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageChanged {
    /// The new one-based page.
    pub page: usize,
    /// The command that changed the page.
    pub source: PageChangeSource,
}

/// A native navigation strip for bounded one-based pagination.
pub struct Pagination {
    model: PageModel,
    items: Rc<[PaginationItem]>,
    page_count: usize,
    siblings: usize,
    boundaries: usize,
    disabled: bool,
    show_endpoints: bool,
    label: SharedString,
    previous_focus: FocusHandle,
    on_change: Option<ChangeHandler<PageChanged>>,
    controlled: bool,
    page_href: Option<PageHref>,
}

impl std::fmt::Debug for Pagination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pagination")
            .field("model", &self.model)
            .field("items", &self.items)
            .field("page_count", &self.page_count)
            .field("siblings", &self.siblings)
            .field("boundaries", &self.boundaries)
            .field("disabled", &self.disabled)
            .field("show_endpoints", &self.show_endpoints)
            .field("label", &self.label)
            .field("previous_focus", &self.previous_focus)
            .field("controlled", &self.controlled)
            .finish_non_exhaustive()
    }
}

impl Pagination {
    /// Creates pagination with one sibling and one boundary on either side.
    pub fn new(page: usize, page_count: usize, cx: &mut Context<Self>) -> Self {
        let model = PageModel::new(page, page_count);
        Self {
            model,
            items: model.items(1, 1).into(),
            page_count,
            siblings: 1,
            boundaries: 1,
            disabled: false,
            show_endpoints: false,
            label: "Pagination".into(),
            previous_focus: cx.focus_handle().tab_stop(true),
            on_change: None,
            controlled: false,
            page_href: None,
        }
    }

    /// Creates pagination from an item count and a page size.
    pub fn from_total(page: usize, total: usize, page_size: usize, cx: &mut Context<Self>) -> Self {
        Self::new(page, PageModel::page_count_for(total, page_size), cx)
    }

    /// Returns the rendered range. It shares storage until the range changes.
    #[must_use]
    pub fn items(&self) -> Rc<[PaginationItem]> {
        self.items.clone()
    }

    fn refresh_items(&mut self) {
        let items = self.model.items(self.siblings, self.boundaries);
        if self.items.as_ref() != items {
            self.items = items.into();
        }
    }

    /// Intercepts requested changes. In controlled mode, the owner applies the new value.
    #[must_use]
    pub fn with_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&mut ChangeRequest<'_, PageChanged>, &mut App) + 'static,
    ) -> Self {
        self.controlled = controlled;
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Gives enabled page controls link semantics and opens their URL on accepted activation.
    #[must_use]
    pub fn with_page_links(mut self, href: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.page_href = Some(Box::new(href));
        self
    }

    /// Returns the current one-based page.
    #[must_use]
    pub fn page(&self) -> usize {
        self.model.page()
    }

    /// Returns the number of available pages.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.page_count
    }

    /// Replaces the page count and clamps the current page.
    pub fn set_page_count(&mut self, count: usize, cx: &mut Context<Self>) {
        let old_page = self.page();
        self.page_count = count;
        self.model = PageModel::new(old_page, count);
        self.refresh_items();
        if self.page() != old_page {
            cx.emit(PageChanged {
                page: self.page(),
                source: PageChangeSource::Programmatic,
            });
        }
        cx.notify();
    }

    /// Goes to a page, clamping it to the available range.
    pub fn set_page(&mut self, page: usize, cx: &mut Context<Self>) -> bool {
        let previous = self.page();
        self.go_to(page, PageChangeSource::Programmatic, None, true, cx);
        self.page() != previous
    }

    /// Requests the next page.
    pub fn next_page(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_page(self.model.next_page(), cx)
    }

    /// Requests the previous page.
    pub fn previous_page(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_page(self.model.previous(), cx)
    }

    /// Requests the first page.
    pub fn first_page(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_page(self.model.previous().map(|_| 1), cx)
    }

    /// Requests the last page.
    pub fn last_page(&mut self, cx: &mut Context<Self>) -> bool {
        self.request_page(self.model.next_page().map(|_| self.page_count), cx)
    }

    fn request_page(&mut self, page: Option<usize>, cx: &mut Context<Self>) -> bool {
        page.is_some_and(|page| self.go_to(page, PageChangeSource::Programmatic, None, false, cx))
    }

    /// Configures the range and optional First and Last commands.
    pub fn set_range(
        &mut self,
        siblings: usize,
        boundaries: usize,
        show_endpoints: bool,
        cx: &mut Context<Self>,
    ) {
        self.siblings = siblings;
        self.boundaries = boundaries;
        self.show_endpoints = show_endpoints;
        self.refresh_items();
        cx.notify();
    }

    /// Sets the accessible name of the navigation landmark.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.label = label.into();
        cx.notify();
    }

    /// Disables user activation of every page and step.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    fn go_to(
        &mut self,
        page: usize,
        source: PageChangeSource,
        input: Option<&ClickEvent>,
        owner_write: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut model = self.model;
        if !model.set_page(page) {
            return true;
        }
        let change = PageChanged {
            page: model.page(),
            source,
        };
        if (!owner_write || !self.controlled)
            && !ChangeRequest::allows(self.on_change.as_ref(), &change, input, cx)
        {
            return false;
        }
        if !self.controlled || owner_write {
            self.model = model;
            self.refresh_items();
            cx.emit(change);
            cx.notify();
        }
        true
    }

    fn link(
        &self,
        id: impl Into<ElementId>,
        text: SharedString,
        target: Option<usize>,
        source: PageChangeSource,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let palette = crate::theme::Palette::get(cx);
        let numbered = source == PageChangeSource::Page;
        let name = if numbered {
            format!("Page {text}").into()
        } else {
            text.clone()
        };
        let is_current = numbered && target == Some(self.page());
        let focus = (source == PageChangeSource::Previous).then_some(&self.previous_focus);
        let disabled = self.disabled || target.is_none();
        let element = pressable(cx, id, name, focus, disabled)
            .focusable()
            .tab_index(0)
            .child(text);
        let element = if is_current {
            element
                .aria_description("Current page")
                .a11y_synthetic_children(move |tree| {
                    let node = tree.parent_node();
                    node.set_aria_current(gpui::accesskit::AriaCurrent::Page);
                    if disabled {
                        mark_disabled(node);
                    }
                })
                .bg(rgb(palette.highlight))
        } else {
            element
        };
        let element = if self.page_href.is_some() {
            element.role(Role::Link)
        } else {
            element
        };
        element.on_click(cx.listener(move |this, event, window, cx| {
            if window.default_prevented() {
                return;
            }
            cx.stop_propagation();
            let page = match source {
                PageChangeSource::First => this.model.previous().map(|_| 1),
                PageChangeSource::Previous => this.model.previous(),
                PageChangeSource::Next => this.model.next_page(),
                PageChangeSource::Last => this.model.next_page().map(|_| this.page_count),
                PageChangeSource::Page => target.filter(|&page| page <= this.page_count),
                PageChangeSource::Programmatic => None,
            };
            let Some(page) = page.filter(|_| !this.disabled) else {
                window.prevent_default();
                return;
            };
            if this.page_href.is_some() && link_ignores(event) {
                return;
            }
            if this.go_to(page, source, Some(event), false, cx) {
                if let Some(href) = &this.page_href {
                    cx.open_url(&href(page));
                }
            } else {
                window.prevent_default();
            }
        }))
    }
}

impl EventEmitter<PageChanged> for Pagination {}

impl Focusable for Pagination {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.previous_focus.clone()
    }
}

impl Render for Pagination {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use PageChangeSource::{First, Last, Next, Page, Previous};

        div()
            .id("pagination")
            .role(Role::Navigation)
            .aria_label(self.label.clone())
            .a11y_synthetic_children({
                let disabled = self.disabled;
                move |tree| {
                    if disabled {
                        tree.parent_node().set_disabled();
                    }
                }
            })
            .flex()
            .items_center()
            .gap_1()
            .children(self.show_endpoints.then(|| {
                self.link(
                    "first",
                    "First".into(),
                    self.model.previous().map(|_| 1),
                    First,
                    cx,
                )
            }))
            .child(self.link(
                "previous",
                "Previous".into(),
                self.model.previous(),
                Previous,
                cx,
            ))
            .children(self.items.iter().copied().map(|item| {
                match item {
                    PaginationItem::Page(page) => self
                        .link(
                            ("page", page),
                            page.to_string().into(),
                            Some(page),
                            Page,
                            cx,
                        )
                        .into_any_element(),
                    PaginationItem::GapStart | PaginationItem::GapEnd => {
                        div().child("…").into_any_element()
                    }
                }
            }))
            .child(self.link("next", "Next".into(), self.model.next_page(), Next, cx))
            .children(self.show_endpoints.then(|| {
                self.link(
                    "last",
                    "Last".into(),
                    self.model.next_page().map(|_| self.page_count),
                    Last,
                    cx,
                )
            }))
    }
}

fn agent_state(value: Value, disabled: bool, actions: &[&'static str]) -> State {
    let mut state = State {
        value,
        actions: if disabled {
            Vec::new()
        } else {
            actions.to_vec()
        },
        ..State::default()
    };
    state.properties.insert("disabled".into(), disabled.into());
    state
}

impl Control for Button {
    fn name(&self) -> (&str, &str) {
        ("button", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = agent_state(Value::Null, self.disabled, &[]);
        let pending = self.is_pending();
        state.properties.insert("pending".into(), pending.into());
        if !pending && !self.disabled {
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
        if action != "press" || !args.is_empty() || self.disabled || self.is_pending() {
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

impl Control for Toggle {
    fn name(&self) -> (&str, &str) {
        ("toggle", &self.label)
    }

    fn inspect(&self) -> State {
        let pressed = match self.state {
            ToggleState::Off => false.into(),
            ToggleState::On => true.into(),
            ToggleState::Mixed => "mixed".into(),
        };
        let mut state = agent_state(pressed, self.disabled, &["setPressed", "toggle"]);
        state
            .properties
            .insert("pressed".into(), state.value.clone());
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let pressed = match (action, args) {
            ("setPressed", [value]) => value.as_bool().ok_or("Expected a boolean pressed state")?,
            ("toggle", []) => self.state != ToggleState::On,
            _ => return Err("Expected setPressed with one value or toggle".into()),
        };
        self.request_state(
            if pressed {
                ToggleState::On
            } else {
                ToggleState::Off
            },
            None,
            cx,
        )
        .then_some(())
        .ok_or_else(|| "Toggle change was refused".into())
    }
}

fn selection_item(choices: &[Item], keys: &[SharedString], value: &Value) -> Result<usize, String> {
    if let Some(key) = value.as_str()
        && let Some(index) = keys.iter().position(|item| item.as_ref() == key)
    {
        return if choices[index].disabled {
            Err("The item is disabled".into())
        } else {
            Ok(index)
        };
    }
    item_index(choices, value)
}

fn selection_model(
    current: &AccordionModel<SharedString>,
    choices: &[Item],
    keys: &[SharedString],
    values: &[Value],
) -> Result<AccordionModel<SharedString>, String> {
    let selected = values
        .iter()
        .map(|value| selection_item(choices, keys, value).map(|index| keys[index].clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut next = current.clone();
    next.set_open_items(selected);
    if choices
        .iter()
        .zip(keys)
        .any(|(choice, key)| choice.disabled && current.is_open(key) != next.is_open(key))
    {
        return Err("The selection would change a disabled item".into());
    }
    Ok(next)
}

impl Control for ToggleGroup {
    fn name(&self) -> (&str, &str) {
        ("toggle-group", &self.name)
    }

    fn inspect(&self) -> State {
        let pressed = self.pressed();
        let mut state = agent_state(
            json!(pressed.iter().map(AsRef::<str>::as_ref).collect::<Vec<_>>()),
            self.group.disabled,
            &["setValue", "toggle"],
        );
        state.items = self
            .group
            .items
            .iter()
            .map(|item| item.label.to_string())
            .collect();
        state.properties.insert(
            "multiple".into(),
            json!(self.selection.mode() == AccordionMode::Multiple),
        );
        state.choice_labels = Some(
            self.group
                .items
                .iter()
                .map(|item| (json!(item.key.as_ref()), item.label.to_string()))
                .collect(),
        );
        let disabled = self
            .group
            .items
            .iter()
            .filter(|item| item.disabled)
            .map(|item| item.key.as_ref())
            .collect::<Vec<_>>();
        if !disabled.is_empty() {
            state
                .properties
                .insert("disabledItems".into(), json!(disabled));
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.group.disabled {
            return Err("The toggle group is disabled".into());
        }
        let keys: Vec<_> = self
            .group
            .items
            .iter()
            .map(|item| item.key.clone())
            .collect();
        let choices: Vec<_> = self
            .group
            .items
            .iter()
            .map(|item| Item {
                label: item.label.to_string(),
                disabled: item.disabled,
            })
            .collect();
        let accepted = match (action, args) {
            ("toggle", [item]) => {
                self.request_toggle(selection_item(&choices, &keys, item)?, None, cx)
            }
            ("setValue", [Value::Array(values)]) => {
                let next = selection_model(&self.selection, &choices, &keys, values)?;
                self.request_selection(next, None, None, cx)
            }
            _ => return Err("Expected toggle with one item or setValue with an array".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Toggle group change was refused".into())
    }
}

impl Control for Collapsible {
    fn name(&self) -> (&str, &str) {
        ("collapsible", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = agent_state(
            self.is_open().into(),
            self.disabled,
            &["setOpen", "open", "close", "toggle"],
        );
        state.properties.insert("open".into(), state.value.clone());
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let open = match (action, args) {
            ("setOpen", [value]) => value.as_bool().ok_or("Expected a boolean open state")?,
            ("open", []) => true,
            ("close", []) => false,
            ("toggle", []) => !self.is_open(),
            _ => return Err("Expected setOpen with one value, open, close, or toggle".into()),
        };
        (!self.disabled && self.request_open(open, None, cx))
            .then_some(())
            .ok_or_else(|| "Collapsible change was refused".into())
    }
}

impl Control for Accordion {
    fn name(&self) -> (&str, &str) {
        ("accordion", &self.name)
    }

    fn inspect(&self) -> State {
        let mut state = agent_state(
            json!(
                self.open_items()
                    .iter()
                    .map(AsRef::<str>::as_ref)
                    .collect::<Vec<_>>()
            ),
            self.disabled,
            &["setValue", "open", "close", "toggle", "closeAll"],
        );
        state.properties.insert(
            "multiple".into(),
            json!(self.mode == AccordionMode::Multiple),
        );
        if !self.disabled && self.mode == AccordionMode::Multiple {
            state.actions.push("openAll");
        }
        if self.mode == (AccordionMode::Single { collapsible: false }) {
            state.actions.retain(|action| *action != "closeAll");
        }
        state.items = self
            .items
            .iter()
            .map(|item| item.label.to_string())
            .collect();
        state.choice_labels = Some(
            self.items
                .iter()
                .map(|item| (json!(item.key.as_ref()), item.label.to_string()))
                .collect(),
        );
        let disabled = self
            .items
            .iter()
            .filter(|item| item.disabled)
            .map(|item| item.key.as_ref())
            .collect::<Vec<_>>();
        if !disabled.is_empty() {
            state
                .properties
                .insert("disabledItems".into(), json!(disabled));
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.disabled {
            return Err("The accordion is disabled".into());
        }
        let keys: Vec<_> = self.items.iter().map(|item| item.key.clone()).collect();
        let choices: Vec<_> = self
            .items
            .iter()
            .map(|item| Item {
                label: item.label.to_string(),
                disabled: item.disabled,
            })
            .collect();
        let accepted = match (action, args) {
            ("openAll", []) if self.mode == AccordionMode::Multiple => {
                self.items
                    .iter()
                    .all(|item| item.disabled || self.model.is_open(&item.key))
                    || self.open_all(cx)
            }
            ("closeAll", []) if self.mode != (AccordionMode::Single { collapsible: false }) => {
                self.items
                    .iter()
                    .all(|item| item.disabled || !self.model.is_open(&item.key))
                    || self.close_all(cx)
            }
            ("open" | "close" | "toggle", [item]) => {
                let index = selection_item(&choices, &keys, item)?;
                let open = self.model.is_open(&keys[index]);
                match action {
                    "open" if open => true,
                    "close" if !open => true,
                    _ => self.request_toggle(index, None, cx),
                }
            }
            ("setValue", [Value::Array(values)]) => {
                let next = selection_model(&self.model, &choices, &keys, values)?;
                next.open_items() == self.open_items() || self.request_open_items(next, None, cx)
            }
            _ => {
                return Err(
                    "Expected a panel action, openAll, closeAll or setValue with an array".into(),
                );
            }
        };
        accepted
            .then_some(())
            .ok_or_else(|| "Accordion change was refused".into())
    }
}

impl Control for Pagination {
    fn name(&self) -> (&str, &str) {
        ("pagination", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = agent_state(self.page().into(), self.disabled, &["setPage"]);
        state.properties.insert("page".into(), self.page().into());
        state
            .properties
            .insert("pageCount".into(), self.page_count.into());
        if self.page_count == 0 {
            state.actions.clear();
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.disabled {
            return Err("Pagination is disabled".into());
        }
        let ("setPage", [value]) = (action, args) else {
            return Err("Expected setPage with one page number".into());
        };
        let page = value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&page| (1..=self.page_count).contains(&page))
            .ok_or("Expected a page number in range")?;
        self.go_to(page, PageChangeSource::Programmatic, None, false, cx)
            .then_some(())
            .ok_or_else(|| "Page change was canceled".into())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "basic")))]
mod tests {
    use super::*;
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualContext, VisualTestContext};
    use std::{cell::RefCell, rc::Rc};

    mod parity_tests {
        include!("basic/parity_tests.rs");
    }

    #[gpui::test]
    fn agent_pagination_respects_veto_and_controlled_owner(cx: &mut TestAppContext) {
        let (pagination, cx) = cx.add_window_view(|_, cx| {
            Pagination::new(1, 5, cx).with_change_handler(true, |change, _| {
                if change.next.page == 2 {
                    change.cancel();
                }
            })
        });
        pagination.update(cx, |pagination, cx| {
            assert!(pagination.apply("setPage", &[json!(2)], cx).is_err());
            assert!(pagination.apply("setPage", &[json!(3)], cx).is_ok());
            assert_eq!(pagination.page(), 1);
            pagination.set_disabled(true, cx);
            assert!(pagination.inspect().actions.is_empty());
            assert!(pagination.apply("setPage", &[json!(3)], cx).is_err());
        });
    }

    fn keys(cx: &mut VisualTestContext, sequence: &'static str) {
        for key in sequence.split_whitespace() {
            cx.simulate_keystrokes(key);
            cx.simulate_event(KeyUpEvent {
                keystroke: Keystroke::parse(key).unwrap(),
            });
        }
    }

    #[gpui::test]
    fn toolbar_agent_presses_buttons_by_text(cx: &mut TestAppContext) {
        use crate::agent::{Access, Agent, Step};

        let (toolbar, visual) = cx.add_window_view(|_, cx| {
            Toolbar::with_items(
                "Format",
                vec![
                    ToolbarItem::Command(GroupItem::new("b", "Bold")),
                    ToolbarItem::Group {
                        label: "Style".into(),
                        disabled: false,
                        items: vec![ToolbarItem::Command(GroupItem::new("i", "Italic"))],
                    },
                ],
                cx,
            )
        });
        let pressed = Rc::new(RefCell::new(Vec::new()));
        let _sub = visual.update(|_, cx| {
            cx.subscribe(&toolbar, {
                let pressed = pressed.clone();
                move |_, event: &ToolbarPressed, _| pressed.borrow_mut().push(event.key.clone())
            })
        });
        let agent = visual.update(|_, cx| cx.new(|_| Agent::new(16)));
        agent.update(visual, |agent, cx| {
            agent.track(&toolbar, Access::Interactive, cx);
            let snapshot = agent.snapshot(cx);
            assert_eq!(
                snapshot[0].state.properties["buttons"],
                json!(["Bold", "Italic"])
            );
            assert_eq!(snapshot[0].state.actions, ["press"]);
            let press = |text| Step {
                target: "Format".into(),
                action: "press".into(),
                args: vec![json!(text)],
            };
            assert!(agent.act(&[press("Italic")], cx).is_ok());
            assert!(agent.act(&[press("i")], cx).is_err());
            toolbar.update(cx, |toolbar, cx| {
                toolbar.set_command_disabled("i", true, cx)
            });
            assert!(agent.act(&[press("Italic")], cx).is_err());
            toolbar.update(cx, |toolbar, cx| toolbar.set_disabled(true, cx));
            assert!(agent.act(&[press("Bold")], cx).is_err());
        });
        assert_eq!(pressed.borrow().as_slice(), [SharedString::from("i")]);
    }

    fn segmented_toolbar(cx: &mut Context<Toolbar>) -> Toolbar {
        Toolbar::with_items(
            "Drawing",
            vec![
                ToolbarItem::Command(GroupItem::new("undo", "Undo")),
                ToolbarItem::Segmented {
                    label: "Tools".into(),
                    items: ["select", "draw", "erase"]
                        .into_iter()
                        .map(|key| GroupItem::new(key, key))
                        .collect(),
                    selected: Some("draw".into()),
                },
                ToolbarItem::Command(GroupItem::new("redo", "Redo")),
            ],
            cx,
        )
    }

    #[gpui::test]
    fn segmented_toolbar_arrows_roam_and_activation_checks(cx: &mut TestAppContext) {
        struct Host {
            toolbar: gpui::Entity<Toolbar>,
            after: FocusHandle,
        }
        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().child(self.toolbar.clone()).child(pressable(
                    cx,
                    "after",
                    "After".into(),
                    Some(&self.after),
                    false,
                ))
            }
        }
        let (host, visual) = cx.add_window_view(|_, cx| Host {
            toolbar: cx.new(segmented_toolbar),
            after: cx.focus_handle().tab_stop(true),
        });
        let (toolbar, after) =
            host.read_with(visual, |host, _| (host.toolbar.clone(), host.after.clone()));
        let handles = toolbar.read_with(visual, |toolbar, _| toolbar.group.handles.clone());
        visual.focus(&toolbar);
        visual.update(|window, cx| {
            assert!(handles[0].is_focused(window));
            window.focus_next(cx);
            assert!(after.is_focused(window));
            window.focus_prev(cx);
            assert!(handles[0].is_focused(window));
        });
        keys(visual, "right");
        visual.update(|window, _| assert!(handles[1].is_focused(window)));
        assert!(toolbar.read_with(visual, |toolbar, _| toolbar.is_segment_selected("draw")));
        keys(visual, "space right right");
        visual.update(|window, _| assert!(handles[3].is_focused(window)));
        assert!(toolbar.read_with(visual, |toolbar, _| toolbar.is_segment_selected("select")));
        keys(visual, "enter right");
        visual.update(|window, _| assert!(handles[4].is_focused(window)));
        assert!(toolbar.read_with(visual, |toolbar, _| toolbar.is_segment_selected("erase")));
        keys(visual, "left");
        assert_eq!(
            toolbar.read_with(visual, |toolbar, cx| toolbar.focus_handle(cx)),
            handles[3]
        );
    }

    #[gpui::test]
    fn disabled_segmented_toolbar_allows_focus_without_activation(cx: &mut TestAppContext) {
        let (toolbar, visual) = cx.add_window_view(|_, cx| {
            let mut toolbar = segmented_toolbar(cx);
            toolbar.set_disabled(true, cx);
            toolbar
        });
        visual.focus(&toolbar);
        keys(visual, "right space enter");
        visual.update(|window, cx| {
            let toolbar = toolbar.read(cx);
            assert!(toolbar.group.handles[1].is_focused(window));
            assert_eq!(toolbar.focus_handle(cx), toolbar.group.handles[1]);
            assert!(toolbar.is_segment_selected("draw"));
        });
    }

    #[gpui::test]
    fn toolbar_first_enabled_item_claims_tab_stop_across_roles(cx: &mut TestAppContext) {
        let (toolbar, visual) = cx.add_window_view(|window, cx| {
            let input = cx
                .new(|cx| crate::text::Input::new("Search", window, cx).with_default_value("café"));
            Toolbar::with_items(
                "Actions",
                vec![
                    ToolbarItem::Group {
                        label: "Unavailable".into(),
                        disabled: true,
                        items: vec![ToolbarItem::Group {
                            label: "Nested".into(),
                            disabled: false,
                            items: vec![ToolbarItem::Command(GroupItem::new(
                                "disabled", "Disabled",
                            ))],
                        }],
                    },
                    ToolbarItem::Command(
                        GroupItem::new("link", "Link").with_link("https://example.com"),
                    ),
                    ToolbarItem::Command(
                        GroupItem::new("field", "Search").with_toolbar_input(input),
                    ),
                ],
                cx,
            )
        });
        toolbar.update(visual, |toolbar, cx| {
            assert_eq!(toolbar.focus_handle(cx), toolbar.group.handles[1]);
            toolbar.set_command_disabled("disabled", false, cx);
            assert_eq!(toolbar.focus_handle(cx), toolbar.group.handles[1]);
        });
        visual.focus(&toolbar);
        keys(visual, "right");
        visual.update(|window, cx| {
            let toolbar = toolbar.read(cx);
            assert!(toolbar.group.handles[2].is_focused(window));
            assert!(
                toolbar.group.items[2]
                    .toolbar_input
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .caret_at_end()
            );
        });
        keys(visual, "right enter");
        visual.update(|window, cx| {
            let toolbar = toolbar.read(cx);
            assert!(toolbar.group.handles[0].is_focused(window));
            assert!(toolbar.group.disabled(0));
        });
    }

    #[gpui::test]
    fn async_button_reports_failure_then_retries_and_submits_once_per_press(
        cx: &mut TestAppContext,
    ) {
        use std::{cell::Cell, time::Duration};

        let submissions = Rc::new(Cell::new(0));
        let delay = Duration::from_secs(1);
        let app = cx.clone();
        let (button, visual) = cx.add_window_view(|_, cx| {
            let attempts = Cell::new(0);
            Button::new("Save", cx)
                .with_submit({
                    let submissions = submissions.clone();
                    move |_, _, _| submissions.set(submissions.get() + 1)
                })
                .with_async_action(move |_, _, cx| {
                    let attempt = attempts.get() + 1;
                    attempts.set(attempt);
                    let timer = cx.background_executor().timer(delay);
                    async move {
                        timer.await;
                        if attempt == 1 {
                            Err("Save failed".into())
                        } else {
                            Ok(())
                        }
                    }
                })
        });
        visual.focus(&button);
        keys(visual, "enter space");
        assert_eq!(submissions.get(), 1);
        assert!(button.read_with(visual, |button, _| button.is_pending()));
        app.executor().advance_clock(delay);
        visual.run_until_parked();
        button.read_with(visual, |button, _| {
            assert!(!button.is_pending());
            assert_eq!(
                button.error().map(SharedString::as_str),
                Some("Save failed")
            );
        });

        keys(visual, "enter");
        assert_eq!(submissions.get(), 2);
        button.read_with(visual, |button, _| {
            assert!(button.is_pending());
            assert!(button.error().is_none());
        });
        app.executor().advance_clock(delay);
        visual.run_until_parked();
        assert!(!button.read_with(visual, |button, _| button.is_pending()));
    }

    #[gpui::test]
    fn nested_toolbar_arrows_cross_groups_and_open_only_enabled_links(cx: &mut TestAppContext) {
        let app = cx.clone();
        let (toolbar, visual) = cx.add_window_view(|_, cx| {
            Toolbar::with_items(
                "Files",
                vec![
                    ToolbarItem::Command(GroupItem::new("start", "Start")),
                    ToolbarItem::Group {
                        label: "Unavailable links".into(),
                        disabled: true,
                        items: vec![ToolbarItem::Command(
                            GroupItem::new("blocked", "Blocked")
                                .with_link("https://example.com/blocked"),
                        )],
                    },
                    ToolbarItem::Separator,
                    ToolbarItem::Group {
                        label: "Available links".into(),
                        disabled: false,
                        items: vec![ToolbarItem::Command(
                            GroupItem::new("help", "Help").with_link("https://example.com/help"),
                        )],
                    },
                ],
                cx,
            )
        });
        visual.focus(&toolbar);
        keys(visual, "right enter");
        assert!(app.opened_url().is_none());
        keys(visual, "right space");
        assert!(app.opened_url().is_none());
        keys(visual, "enter");
        assert_eq!(
            app.opened_url().as_deref(),
            Some("https://example.com/help")
        );
    }

    #[gpui::test]
    fn canceling_a_page_change_stops_link_navigation(cx: &mut TestAppContext) {
        let app = cx.clone();
        let (pagination, visual) = cx.add_window_view(|_, cx| {
            Pagination::new(2, 5, cx)
                .with_page_links(|page| format!("https://example.com/{page}").into())
                .with_change_handler(false, |request, _| {
                    assert_eq!(request.next.page, 1);
                    assert!(request.source.is_some());
                    request.cancel();
                })
        });
        visual.focus(&pagination);
        keys(visual, "enter");
        assert_eq!(
            pagination.read_with(visual, |pagination, _| pagination.page()),
            2
        );
        assert!(app.opened_url().is_none());
    }

    #[gpui::test]
    fn controlled_toggle_requests_a_change_and_waits_for_owner(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (toggle, visual) = cx.add_window_view(|_, cx| {
            Toggle::new("Bold", ToggleState::Off, cx).with_change_handler(true, {
                let requests = requests.clone();
                move |request, _| requests.borrow_mut().push(request.next.0)
            })
        });
        visual.focus(&toggle);
        keys(visual, "enter");
        assert_eq!(*requests.borrow(), [ToggleState::On]);
        assert_eq!(
            toggle.read_with(visual, |toggle, _| toggle.state()),
            ToggleState::Off
        );
        toggle.update(visual, |toggle, cx| toggle.set_state(ToggleState::On, cx));
        keys(visual, "space");
        assert_eq!(*requests.borrow(), [ToggleState::On, ToggleState::Off]);
        assert_eq!(
            toggle.read_with(visual, |toggle, _| toggle.state()),
            ToggleState::On
        );
    }

    #[gpui::test]
    fn button_activates_once_and_pending_suppresses_activation(cx: &mut TestAppContext) {
        let (button, cx) = cx.add_window_view(|_, cx| Button::new("Run", cx));
        let presses = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&button, {
                let presses = presses.clone();
                move |_, event: &Pressed, _| presses.borrow_mut().push(event.0.clone())
            })
        });

        cx.focus(&button);
        keys(cx, "enter");
        button.update(cx, |button, cx| button.set_pending(true, cx));
        keys(cx, "space");
        button.update(cx, |button, cx| button.set_pending(false, cx));
        keys(cx, "space");
        assert_eq!(presses.borrow().len(), 2);
    }

    #[gpui::test]
    fn mixed_toggle_first_becomes_pressed(cx: &mut TestAppContext) {
        let (toggle, cx) = cx.add_window_view(|_, cx| Toggle::new("Bold", ToggleState::Mixed, cx));
        cx.focus(&toggle);
        keys(cx, "space");
        assert_eq!(
            toggle.read_with(cx, |toggle, _| toggle.state()),
            ToggleState::On
        );
        keys(cx, "enter");
        assert_eq!(
            toggle.read_with(cx, |toggle, _| toggle.state()),
            ToggleState::Off
        );
    }

    #[gpui::test]
    fn toggle_group_navigates_disabled_items_and_keeps_required_selection(cx: &mut TestAppContext) {
        let (group, cx) = cx.add_window_view(|_, cx| {
            ToggleGroup::new(
                "Formatting",
                vec![
                    GroupItem::new("a", "A"),
                    GroupItem::new("b", "B").disabled(false),
                    GroupItem::new("c", "C"),
                ],
                false,
                false,
                cx,
            )
        });
        cx.focus(&group);
        keys(cx, "enter right space");
        group.read_with(cx, |group, _| {
            assert_eq!(group.stop(), Some(1));
            assert_eq!(group.pressed(), vec![SharedString::from("a")]);
        });
        keys(cx, "right enter enter");
        assert_eq!(
            group.read_with(cx, |group, _| group.pressed()),
            vec![SharedString::from("c")]
        );
    }

    #[gpui::test]
    fn toolbar_skips_items_with_native_disabled_behavior(cx: &mut TestAppContext) {
        let (toolbar, cx) = cx.add_window_view(|_, cx| {
            Toolbar::new(
                "Edit",
                vec![
                    GroupItem::new("cut", "Cut"),
                    GroupItem::new("copy", "Copy").disabled(false),
                    GroupItem::new("paste", "Paste"),
                ],
                cx,
            )
        });
        let commands = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&toolbar, {
                let commands = commands.clone();
                move |_, event: &ToolbarPressed, _| commands.borrow_mut().push(event.key.clone())
            })
        });
        cx.focus(&toolbar);
        keys(cx, "right enter right space");
        assert_eq!(
            *commands.borrow(),
            vec![SharedString::from("paste"), SharedString::from("cut")]
        );
    }

    #[gpui::test]
    fn collapsible_trigger_toggles_the_body_until_disabled(cx: &mut TestAppContext) {
        let (disclosure, cx) = cx.add_window_view(|_, cx| {
            Collapsible::new("Details", false, |_, _| div().child("Body"), cx)
        });
        cx.focus(&disclosure);
        keys(cx, "enter");
        assert!(disclosure.read_with(cx, |disclosure, _| disclosure.is_open()));
        disclosure.update(cx, |disclosure, cx| disclosure.set_disabled(true, cx));
        keys(cx, "space");
        assert!(disclosure.read_with(cx, |disclosure, _| disclosure.is_open()));
    }

    #[gpui::test]
    fn disclosure_activates_on_enter_down_and_space_up(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (disclosure, cx) =
            cx.add_window_view(|_, cx| {
                Collapsible::new("Details", false, |_, _| div().child("Body"), cx)
                    .with_change_handler(false, {
                        let requests = requests.clone();
                        move |change, _| requests.borrow_mut().push(change.next.0)
                    })
            });
        cx.focus(&disclosure);
        let down = |key, is_held| KeyDownEvent {
            keystroke: Keystroke::parse(key).unwrap(),
            is_held,
            prefer_character_input: false,
        };
        let up = |key| KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        };

        assert!(requests.borrow().is_empty());
        cx.simulate_event(down("enter", false));
        assert_eq!(*requests.borrow(), [true]);
        assert!(disclosure.read_with(cx, |view, _| view.is_open()));
        cx.simulate_event(down("enter", true));
        cx.simulate_event(up("enter"));
        assert_eq!(*requests.borrow(), [true]);

        cx.simulate_event(down("space", false));
        assert_eq!(*requests.borrow(), [true]);
        cx.simulate_event(up("space"));
        assert_eq!(*requests.borrow(), [true, false]);
        assert!(!disclosure.read_with(cx, |view, _| view.is_open()));

        disclosure.update(cx, |view, cx| view.set_disabled(true, cx));
        keys(cx, "enter space");
        assert_eq!(*requests.borrow(), [true, false]);
    }

    #[gpui::test]
    fn controlled_disclosure_waits_for_its_owner(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (disclosure, cx) =
            cx.add_window_view(|_, cx| {
                Collapsible::new("Details", false, |_, _| div().child("Body"), cx)
                    .with_change_handler(true, {
                        let requests = requests.clone();
                        move |change, _| requests.borrow_mut().push(change.next.0)
                    })
            });
        cx.focus(&disclosure);
        keys(cx, "space");
        assert_eq!(*requests.borrow(), [true]);
        assert!(!disclosure.read_with(cx, |view, _| view.is_open()));
        disclosure.update(cx, |view, cx| view.set_open(true, cx));
        assert!(disclosure.read_with(cx, |view, _| view.is_open()));
        assert_eq!(*requests.borrow(), [true]);
    }

    #[gpui::test]
    fn toolbar_moves_tab_stop_when_command_becomes_disabled(cx: &mut TestAppContext) {
        let (toolbar, cx) = cx.add_window_view(|_, cx| {
            Toolbar::new(
                "Edit",
                vec![GroupItem::new("cut", "Cut"), GroupItem::new("copy", "Copy")],
                cx,
            )
        });
        let (cut, copy) = toolbar.read_with(cx, |toolbar, _| {
            (
                toolbar.group.handles[0].clone(),
                toolbar.group.handles[1].clone(),
            )
        });
        assert_eq!(toolbar.read_with(cx, |view, cx| view.focus_handle(cx)), cut);
        toolbar.update(cx, |view, cx| view.set_command_disabled("cut", true, cx));
        assert_eq!(
            toolbar.read_with(cx, |view, cx| view.focus_handle(cx)),
            copy
        );
    }

    #[gpui::test]
    fn accordion_arrows_wrap_and_open_exclusively(cx: &mut TestAppContext) {
        let (accordion, cx) = cx.add_window_view(|_, cx| {
            Accordion::new(
                "Guide",
                vec![
                    AccordionItem::new("start", "Start", |_, _| div().child("First")),
                    AccordionItem::new("finish", "Finish", |_, _| div().child("Last")),
                ],
                AccordionMode::Single { collapsible: false },
                cx,
            )
        });
        cx.focus(&accordion);
        keys(cx, "enter up enter enter");
        accordion.read_with(cx, |accordion, _| {
            assert_eq!(accordion.open_items(), &[SharedString::from("finish")])
        });
    }

    #[gpui::test]
    fn accordion_item_can_veto_closing_when_another_item_opens(cx: &mut TestAppContext) {
        let (accordion, cx) = cx.add_window_view(|_, cx| {
            Accordion::new(
                "Guide",
                vec![
                    AccordionItem::new("start", "Start", |_, _| div()).with_on_open_change(
                        |request, _| {
                            if !request.next.0 {
                                request.cancel();
                            }
                        },
                    ),
                    AccordionItem::new("finish", "Finish", |_, _| div()),
                ],
                AccordionMode::Single { collapsible: true },
                cx,
            )
        });
        cx.focus(&accordion);
        keys(cx, "enter down enter");
        accordion.read_with(cx, |accordion, _| {
            assert_eq!(accordion.open_items(), &[SharedString::from("start")]);
        });
    }

    #[gpui::test]
    fn pagination_keyboard_stops_at_the_boundary(cx: &mut TestAppContext) {
        let (pagination, cx) = cx.add_window_view(|_, cx| Pagination::new(2, 10, cx));
        cx.focus(&pagination);
        keys(cx, "enter enter");
        assert_eq!(
            pagination.read_with(cx, |pagination, _| pagination.page()),
            1
        );
        pagination.update(cx, |pagination, cx| {
            assert!(pagination.set_page(usize::MAX, cx));
            assert_eq!(pagination.page(), 10);
            pagination.set_page_count(3, cx);
            assert_eq!(pagination.page(), 3);
        });
    }

    #[gpui::test]
    fn disabled_pagination_still_accepts_controller_changes(cx: &mut TestAppContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (pagination, cx) = cx.add_window_view(|_, cx| {
            Pagination::new(2, 5, cx)
                .with_page_links(|page| format!("https://example.com/{page}").into())
                .with_change_handler(false, {
                    let requests = requests.clone();
                    move |change, _| requests.borrow_mut().push(*change.next)
                })
        });
        cx.focus(&pagination);
        pagination.update(cx, |view, cx| view.set_disabled(true, cx));
        keys(cx, "enter tab enter tab enter");
        assert_eq!(pagination.read_with(cx, |view, _| view.page()), 2);
        assert!(requests.borrow().is_empty());
        pagination.update(cx, |view, cx| assert!(view.set_page(3, cx)));
        assert_eq!(pagination.read_with(cx, |view, _| view.page()), 3);
        assert_eq!(
            *requests.borrow(),
            [PageChanged {
                page: 3,
                source: PageChangeSource::Programmatic,
            }]
        );
    }

    #[gpui::test]
    fn separator_has_no_keyboard_stop(cx: &mut TestAppContext) {
        struct Separators(FocusHandle);
        impl Render for Separators {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(Separator::new("visible", gpui::Orientation::Horizontal))
                    .child(Separator::new("decorative", gpui::Orientation::Vertical).decorative())
                    .child(div().id("after").track_focus(&self.0))
            }
        }
        let (view, cx) = cx.add_window_view(|_, cx| Separators(cx.focus_handle().tab_stop(true)));
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, cx| assert!(view.read(cx).0.is_focused(window)));
    }
}
