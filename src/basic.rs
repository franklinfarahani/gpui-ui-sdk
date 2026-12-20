//! Native pressable controls and disclosures.

use crate::{
    agent::{Control, State, item_index},
    button::DefaultActivation,
    controls::{Accordion as AccordionModel, AccordionMode},
    navigation::{Item, NavigationKey, Orientation, RovingNavigation},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, EventEmitter, FocusHandle, Focusable,
    IntoElement, KeyDownEvent, KeyboardButton, Render, Role, SharedString, Stateful, Toggled,
    Window, div, prelude::*, rgb,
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
        }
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
    navigation: RovingNavigation,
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
            navigation: RovingNavigation {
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
        RovingNavigation::tab_stop(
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
    pub fn set_navigation(&mut self, navigation: RovingNavigation, cx: &mut Context<Self>) {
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
