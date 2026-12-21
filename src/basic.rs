//! Native pressable controls and disclosures.

use crate::{
    agent::{Control, State, item_index},
    controls::{Accordion as AccordionModel, AccordionMode},
    navigation::{Item, NavigationKey},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, EventEmitter, FocusHandle, Focusable,
    IntoElement, KeyDownEvent, KeyboardButton, Render, Role, SharedString, Stateful, Window, div,
    prelude::*,
};

use serde_json::{Value, json};

type Panel = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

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

type ChangeHandler<T> = Box<dyn Fn(&mut ChangeRequest<'_, T>, &mut App)>;

fn mark_disabled(node: &mut gpui::accesskit::Node) {
    node.set_disabled();
    node.remove_action(gpui::AccessibleAction::Click);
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

// Agent controls are registered before their parts render, so their focus
// handle belongs to the registered entity.
fn disclosure_agent_trigger(
    id: impl Into<ElementId>,
    label: SharedString,
    focus: Option<&FocusHandle>,
    disabled: bool,
) -> Stateful<Div> {
    let mut trigger = div().id(id).role(Role::Button).aria_label(label);
    if let Some(focus) = focus {
        trigger = trigger.track_focus(focus);
    }
    if disabled {
        trigger = trigger
            .a11y_synthetic_children(|tree| mark_disabled(tree.parent_node()))
            .aria_description("Unavailable");
    }
    trigger
}

/// A user opened or closed a collapsible.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CollapsibleChanged(pub bool);

/// A focusable trigger and a body shown only while open.
pub struct Collapsible {
    label: SharedString,
    open: bool,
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
            .field("open", &self.open)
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
            open,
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
        self.open
    }

    /// Opens or closes the panel programmatically.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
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
        let trigger =
            disclosure_agent_trigger("trigger", self.label.clone(), Some(&self.focus), disabled)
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
                    if pressed
                        && !window.default_prevented()
                        && !event.keystroke.modifiers.modified()
                    {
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
                    if !this.disabled {
                        crate::disclosure::focus_pressed_trigger(Some(&this.focus), window, cx);
                    }
                    if !this.request_open(!this.is_open(), Some(source), cx) {
                        window.prevent_default();
                    }
                }));
        crate::collapsible::Collapsible::new()
            .id("collapsible")
            .render(move |props, _, _, _| {
                props
                    .apply(div().flex().flex_col())
                    .role(Role::Group)
                    .a11y_synthetic_children(move |tree| {
                        if disabled {
                            tree.parent_node().set_disabled();
                        }
                    })
            })
            .open(open)
            .disabled(disabled)
            .child(trigger)
            .children((open || self.keep_mounted).then(|| {
                crate::collapsible::CollapsiblePanel::new()
                    .keep_mounted(self.keep_mounted)
                    .child((self.body)(window, cx))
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
        let Some(model) = self.next_item_value(item.key.clone(), open) else {
            return false;
        };
        self.request_open_items(model, None, cx)
    }

    fn next_item_value(
        &self,
        key: SharedString,
        open: bool,
    ) -> Option<AccordionModel<SharedString>> {
        crate::accordion::next_value(
            self.open_items().to_vec(),
            key,
            open,
            self.mode == AccordionMode::Multiple,
            self.mode != (AccordionMode::Single { collapsible: false }),
        )
        .map(|value| self.model_with(value))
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
        if self.trigger_disabled(index) {
            return false;
        }
        let key = self.items[index].key.clone();
        let Some(model) = self.next_item_value(key.clone(), !self.model.is_open(&key)) else {
            return false;
        };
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
        let items_allow_change =
            crate::accordion::open_changes(self.open_items(), model.open_items()).all(
                |(key, open)| {
                    let handler = self
                        .items
                        .iter()
                        .find(|item| &item.key == key)
                        .and_then(|item| item.on_open_change.as_ref());
                    ChangeRequest::allows(handler, &CollapsibleChanged(open), source, cx)
                },
            );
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
        crate::accordion::Accordion::new()
            .id("accordion")
            .render(|props, _, _, _| props.apply(div().flex().flex_col()).role(Role::Group))
            .aria_label(self.name.clone())
            .value(self.open_items().iter().cloned())
            .multiple(self.mode == AccordionMode::Multiple)
            .collapsible(self.mode != (AccordionMode::Single { collapsible: false }))
            .disabled(self.disabled)
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let open = self.model.is_open(&item.key);
                let disabled = self.trigger_disabled(index);
                let trigger = disclosure_agent_trigger(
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
                crate::accordion::AccordionItem::new()
                    .value(item.key.clone())
                    .disabled(item.disabled)
                    .child(crate::accordion::AccordionHeader::new().child(trigger))
                    .children((open || item.keep_mounted).then(|| {
                        crate::accordion::AccordionPanel::new()
                            .keep_mounted(item.keep_mounted)
                            .aria_label(item.label.clone())
                            .child((item.body)(window, cx))
                    }))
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "basic")))]
mod tests {
    use super::*;
    use crate::{
        button::{AgentButton, Pressed},
        separator::{Separator, SeparatorOrientation},
    };
    use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualContext, VisualTestContext};
    use std::{cell::RefCell, rc::Rc};

    mod parity_tests {
        include!("basic/parity_tests.rs");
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
    fn async_button_reports_failure_then_retries_and_submits_once_per_press(
        cx: &mut TestAppContext,
    ) {
        use std::{cell::Cell, time::Duration};

        let submissions = Rc::new(Cell::new(0));
        let delay = Duration::from_secs(1);
        let app = cx.clone();
        let (button, visual) = cx.add_window_view(|_, cx| {
            let attempts = Cell::new(0);
            AgentButton::new("Save", cx)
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
    fn button_activates_once_and_pending_suppresses_activation(cx: &mut TestAppContext) {
        let (button, cx) = cx.add_window_view(|_, cx| AgentButton::new("Run", cx));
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
    fn separator_has_no_keyboard_stop(cx: &mut TestAppContext) {
        struct Separators(FocusHandle);
        impl Render for Separators {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(Separator::new().id("visible"))
                    .child(
                        Separator::new()
                            .id("decorative")
                            .orientation(SeparatorOrientation::Vertical)
                            .decorative(true),
                    )
                    .child(div().id("after").track_focus(&self.0))
            }
        }
        let (view, cx) = cx.add_window_view(|_, cx| Separators(cx.focus_handle().tab_stop(true)));
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, cx| assert!(view.read(cx).0.is_focused(window)));
    }
}
