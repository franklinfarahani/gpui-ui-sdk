//! Upstream `components/tabs/tabs.ts`. Compose `Tabs` with a `TabsList`, tabs and panels.
//! Panel visibility uses native part presence and the tab stop uses native focus handles.

mod binding;
pub use binding::TabsBinding;

use crate::{
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, SlotDefinition,
        create_change, create_controller,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{
    AnyElement, App, IntoElement, Pixels, SharedString, Window, accesskit::Role, point, px,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

/// Orientation of the tabs and their keyboard navigation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsOrientation {
    /// Left and right arrow keys.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and down arrow keys.
    #[doc(alias = "vertical")]
    Vertical,
}

/// The direction of a selection change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsDirection {
    /// The selection did not move in a known direction.
    #[default]
    #[doc(alias = "none")]
    None,
    /// Towards the left.
    #[doc(alias = "left")]
    Left,
    /// Towards the right.
    #[doc(alias = "right")]
    Right,
    /// Towards the top.
    #[doc(alias = "up")]
    Up,
    /// Towards the bottom.
    #[doc(alias = "down")]
    Down,
}

/// Whether focusing a tab activates it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsActivation {
    /// Arrow keys select the tab they focus.
    #[default]
    Automatic,
    /// A press selects the focused tab.
    Manual,
}

/// Why selection changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsValueChangeReason {
    /// A tab was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Arrow or boundary navigation moved focus.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// Application search revealed a retained panel.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// The selected tab was removed.
    #[doc(alias = "item-removed")]
    ItemRemoved,
    /// A controller or API requested selection.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides for controller writes.
pub type TabsChangeOptions = ChangeOptions<TabsValueChangeReason>;
type Interaction = EventDetails<TabsValueChangeReason, InputEvent>;
type Details = ChangeDetails<TabsValueChangeReason, InputEvent>;
type Callback = Rc<dyn Fn(&Option<SharedString>, &mut Details, &mut Window, &mut App)>;

/// Options for a tabs root.
#[derive(Clone)]
pub struct TabsOptions {
    /// Controlled value. The inner option allows selecting no tab.
    pub value: Option<Option<SharedString>>,
    /// Explicit initial value. Omit to select the first enabled tab.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<Option<SharedString>>,
    /// Receives a cancelable value change.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Callback>,
    /// Direction of the list.
    pub orientation: TabsOrientation,
    /// Whether keyboard focus selects tabs.
    pub activation: TabsActivation,
    /// Mirror horizontal arrows when the surrounding application reads right to left.
    /// GPUI has no inherited writing direction.
    pub rtl: bool,
    /// Wraps arrow key movement.
    pub r#loop: bool,
    /// Retains a closed panel so application search can reveal it.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: bool,
    /// An external controller.
    pub controller: Option<TabsController>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl Default for TabsOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            on_value_change: None,
            orientation: TabsOrientation::Horizontal,
            activation: TabsActivation::Automatic,
            rtl: false,
            r#loop: true,
            hidden_until_found: false,
            controller: None,
            debug: false,
        }
    }
}

impl std::fmt::Debug for TabsOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TabsOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("orientation", &self.orientation)
            .field("activation", &self.activation)
            .field("rtl", &self.rtl)
            .field("loop", &self.r#loop)
            .field("hidden_until_found", &self.hidden_until_found)
            .finish_non_exhaustive()
    }
}

/// State of the tabs root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabsState {
    /// Selected tab value.
    pub value: Option<SharedString>,
    /// List orientation.
    pub orientation: TabsOrientation,
    /// Direction of the most recent selection.
    pub direction: TabsDirection,
}

/// Props of a tab.
#[derive(Clone, Debug, Default)]
pub struct TabsTabProps {
    /// Identifies the associated panel.
    pub value: SharedString,
    /// Stops selection without removing the tab from keyboard navigation.
    pub disabled: bool,
}

/// State of a tab.
#[derive(Clone, Debug, Default)]
pub struct TabsTabState {
    /// Whether the tab is selected.
    pub selected: bool,
    /// Whether selection is disabled.
    pub disabled: bool,
}

/// Props of a tab panel.
#[derive(Clone, Debug, Default)]
pub struct TabsPanelProps {
    /// Value of its associated tab.
    pub value: SharedString,
    /// Keep child parts mounted when hidden.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Overrides retention for application search on this panel.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: Option<bool>,
    /// Retains the outgoing panel for its native animation. GPUI has no CSS animation inspector.
    pub exit_duration: Duration,
}

/// State of a panel.
#[derive(Clone, Debug, Default)]
pub struct TabsPanelState {
    /// Whether it is selected.
    pub selected: bool,
    /// Whether the outgoing panel is retained for its exit animation.
    pub exiting: bool,
}

/// State of a tab list.
#[derive(Clone, Debug, Default)]
pub struct TabsListState {
    /// List orientation.
    pub orientation: TabsOrientation,
}

/// Opaque state backing native Tabs subscriptions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabsStore {
    value: Option<SharedString>,
    fallback: bool,
    enabled: Rc<Vec<SharedString>>,
    panels: Rc<HashMap<SharedString, Duration>>,
    exiting: Rc<HashMap<SharedString, Duration>>,
}

impl TabsStore {
    fn sync_value(&mut self, next: Option<SharedString>) {
        let old = std::mem::replace(&mut self.value, next);
        self.update_exits(old.as_ref());
    }

    fn update_exits(&mut self, old: Option<&SharedString>) {
        if self.value.as_ref() == old {
            return;
        }
        if let Some(next) = &self.value {
            Rc::make_mut(&mut self.exiting).remove(next);
        }
        if let Some(old) = old
            && let Some(duration) = self.panels.get(old).filter(|duration| !duration.is_zero())
        {
            Rc::make_mut(&mut self.exiting).insert(old.clone(), *duration);
        }
    }

    fn selected(&self) -> Option<&SharedString> {
        self.value
            .as_ref()
            .or_else(|| self.fallback.then(|| self.enabled.first()).flatten())
    }

    fn stop(&self) -> Option<&SharedString> {
        self.value
            .as_ref()
            .filter(|value| self.enabled.contains(value))
            .or_else(|| self.enabled.first())
    }
}

fn notify_keys<const N: usize>(keys: [Option<&SharedString>; N], notify: &mut dyn FnMut(&str)) {
    for (index, key) in keys.iter().enumerate() {
        if let Some(key) = key
            && !keys[..index].contains(&Some(*key))
        {
            notify(key);
        }
    }
}

fn moved_tabs(before: &TabsStore, after: &TabsStore, notify: &mut dyn FnMut(&str)) -> bool {
    let value = before.selected() != after.selected();
    let stop = before.stop() != after.stop();
    let moved = [
        value.then(|| before.selected()).flatten(),
        value.then(|| after.selected()).flatten(),
        stop.then(|| before.stop()).flatten(),
        stop.then(|| after.stop()).flatten(),
    ];
    notify_keys(moved, notify);
    if Rc::ptr_eq(&before.panels, &after.panels) {
        return false;
    }
    for key in before.panels.keys().chain(after.panels.keys()) {
        if before.panels.contains_key(key) != after.panels.contains_key(key)
            && !moved.contains(&Some(key))
        {
            notify(key);
        }
    }
    false
}

fn moved_panels(before: &TabsStore, after: &TabsStore, notify: &mut dyn FnMut(&str)) -> bool {
    let value = before.selected() != after.selected();
    let moved = [
        value.then(|| before.selected()).flatten(),
        value.then(|| after.selected()).flatten(),
    ];
    notify_keys(moved, notify);
    for key in before.exiting.keys().chain(after.exiting.keys()) {
        if before.exiting.contains_key(key) != after.exiting.contains_key(key)
            && !moved.contains(&Some(key))
        {
            notify(key);
        }
    }
    false
}

/// Implements selection and keyboard focus for tabs.
#[derive(Debug)]
pub struct TabsApi {
    context: PrimitiveContext<Self>,
    value: Change<TabsStore, (), Option<SharedString>>,
    direction: Cell<TabsDirection>,
    hover: RefCell<Option<SharedString>>,
    mounted_keys: RefCell<Vec<SharedString>>,
    labels: RefCell<std::collections::HashMap<SharedString, SharedString>>,
    checked: Cell<bool>,
    observed: RefCell<Option<SharedString>>,
    retained: RefCell<std::collections::HashSet<SharedString>>,
    exit_tasks: RefCell<HashMap<SharedString, gpui::Task<()>>>,
    agent_on: RefCell<Option<SharedString>>,
}

/// The tabs primitive.
pub type TabsPrimitive = TabsApi;

impl Primitive for TabsApi {
    const NAME: &'static str = "tabs";
    type Options = TabsOptions;
    type State = TabsStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(options: &Self::Options) -> Self::State {
        TabsStore {
            value: options
                .value
                .clone()
                .or_else(|| options.default_value.clone())
                .flatten(),
            fallback: options.value.is_none(),
            ..Default::default()
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            context.store().clone(),
            (),
            |state| &state.value,
            |state, next| state.value = next,
        );
        value.sync(context.options().value.clone());
        // A local selection publishes the exit before parts hear the selection.
        // A controlled reply already carries both fields in the owner's write.
        let store = context.store().clone();
        let exits = context.store().subscribe(move |update| {
            if !update.delivered && store.get().value != update.previous.value {
                store.update(vec![()], false, |state| {
                    state.update_exits(update.previous.value.as_ref());
                });
            }
        });
        context.on_destroy(move || drop(exits));
        Self {
            context: context.clone(),
            value,
            direction: Cell::default(),
            hover: RefCell::default(),
            mounted_keys: RefCell::default(),
            labels: RefCell::default(),
            checked: Cell::new(false),
            observed: RefCell::default(),
            retained: RefCell::default(),
            exit_tasks: RefCell::default(),
            agent_on: RefCell::default(),
        }
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let old = self.value.get();
        let controlled = context.options().value.clone();
        let source = self.value.sync_with(controlled, TabsStore::sync_value);
        self.prune_exit_tasks();
        if old != self.value.get() {
            self.panel_change(old, source == Some(crate::kernel::ChangeSource::Agent));
        }
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

impl TabsApi {
    /// The root, list, tab and panel slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(TabsPart::slot())
            .slot(TabsListPart::slot())
            .slot(TabsTabPart::slot())
            .slot(TabsPanelPart::slot())
            .slot(TabsIndicatorPart::slot())
            .slot(TabsTabIconPart::slot())
    }

    /// Option schema for tabs.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        crate::kernel::PropSchema::default()
            .with("value", Value)
            .with("defaultValue", Value)
            .with("onValueChange", Callback)
            .with("orientation", String)
            .with("activation", String)
            .with("loop", Boolean)
            .with("hiddenUntilFound", Boolean)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    fn tabs(&self) -> Vec<Rc<crate::kernel::PartHandle>> {
        self.context.parts().all("tab")
    }

    fn stop(&self) -> Option<SharedString> {
        let enabled = |tab: &&Rc<crate::kernel::PartHandle>| {
            tab.props::<TabsTabProps>()
                .is_some_and(|props| !props.disabled)
        };
        let tabs = self.tabs();
        let value = self.value.get();
        tabs.iter()
            .filter(enabled)
            .find(|tab| Some(tab.key()) == value.as_ref())
            .or_else(|| tabs.iter().find(enabled))
            .map(|tab| tab.key().clone())
    }

    fn keep_panel(&self, props: &TabsPanelProps) -> bool {
        props.keep_mounted
            || props
                .hidden_until_found
                .unwrap_or(self.context.options().hidden_until_found)
            || self.retained.borrow().contains(&props.value)
    }

    fn prune_exit_tasks(&self) {
        let state = self.context.store().get();
        self.exit_tasks
            .borrow_mut()
            .retain(|key, _| state.exiting.contains_key(key));
    }

    fn finish_exit(&self, key: &str, cx: &mut App) {
        self.exit_tasks.borrow_mut().remove(key);
        if self.context.store().update(vec![()], false, |state| {
            Rc::make_mut(&mut state.exiting).remove(key);
        }) {
            self.context.notify(cx);
        }
    }

    // An agent can visit several panels without discarding the person's
    // local edits. Release a retained panel once they leave it themselves.
    fn panel_change(&self, old: Option<SharedString>, agent: bool) {
        if let Some(key) = old {
            if !agent {
                self.retained.borrow_mut().remove(&key);
            } else if self.agent_on.borrow().as_ref() != Some(&key) {
                self.retained.borrow_mut().insert(key);
            }
        }
        self.agent_on
            .replace(if agent { self.value.get() } else { None });
    }

    fn reconcile(&self, window: &mut Window, cx: &mut App) -> bool {
        let tabs = self.tabs();
        let enabled = tabs
            .iter()
            .filter(|tab| {
                tab.props::<TabsTabProps>()
                    .is_some_and(|props| !props.disabled)
            })
            .map(|tab| tab.key().clone())
            .collect::<Vec<_>>();
        let reduce_motion = cx.reduce_motion();
        let panels = self
            .context
            .parts()
            .all("panel")
            .into_iter()
            .filter_map(|panel| {
                let props = panel.props::<TabsPanelProps>()?;
                let duration = if reduce_motion {
                    Duration::ZERO
                } else {
                    props.exit_duration
                };
                Some((panel.key().clone(), duration))
            })
            .collect::<HashMap<_, _>>();
        let options = self.context.options();
        let keys: Vec<_> = tabs.iter().map(|tab| tab.key().clone()).collect();
        let initial = !keys.is_empty() && !self.checked.replace(true);
        let value = self.value.get();
        let pick_initial = initial
            && options.value.is_none()
            && value.as_ref().is_none_or(|key| !keys.contains(key));
        self.context.store().update(vec![()], true, |state| {
            state.fallback = !self.checked.get() && options.value.is_none();
            if pick_initial {
                state.value = enabled.first().cloned();
            }
            if *state.enabled != enabled {
                state.enabled = Rc::new(enabled);
            }
            if *state.panels != panels {
                Rc::make_mut(&mut state.exiting)
                    .retain(|key, _| panels.get(key).is_some_and(|duration| !duration.is_zero()));
                state.panels = Rc::new(panels);
            }
        });
        if pick_initial {
            self.context.notify(cx);
        }
        self.prune_exit_tasks();

        if *self.mounted_keys.borrow() == keys {
            return false;
        }
        self.labels
            .borrow_mut()
            .retain(|key, _| self.context.parts().get("tab", key).is_some());
        self.retained.borrow_mut().retain(|key| keys.contains(key));
        self.mounted_keys.replace(keys.clone());
        if keys.is_empty() {
            return false;
        }
        if !initial
            && options.value.is_none()
            && value.as_ref().is_none_or(|key| !keys.contains(key))
            && let Some(key) = self.stop()
        {
            self.set_value(
                Some(key),
                EventDetails {
                    reason: TabsValueChangeReason::ItemRemoved,
                    event: None,
                    source: crate::kernel::ChangeSource::Programmatic,
                },
                window,
                cx,
            );
        }
        true
    }

    fn reveal(&self, key: &str, window: &mut Window) {
        let parts = self.context.parts();
        let Some(list) = parts.first("list") else {
            return;
        };
        let scroll = list.scroll();
        let max = scroll.max_offset();
        if max == point(px(0.), px(0.)) {
            return;
        }
        let Some(tab) = parts.get("tab", key).and_then(|part| part.bounds()) else {
            return;
        };
        let viewport = scroll.bounds();
        if viewport.is_empty() || tab.is_empty() {
            return;
        }
        let adjustment = |start: Pixels, end: Pixels, edge_start: Pixels, edge_end: Pixels| {
            if start < edge_start {
                edge_start - start
            } else if end > edge_end {
                edge_end - end
            } else {
                px(0.)
            }
        };
        let horizontal = if self.context.options().rtl {
            -adjustment(
                -tab.right(),
                -tab.left(),
                -viewport.right(),
                -viewport.left(),
            )
        } else {
            adjustment(tab.left(), tab.right(), viewport.left(), viewport.right())
        };
        let before = scroll.offset();
        let after = point(
            (before.x + horizontal).clamp(-max.x, px(0.)),
            (before.y + adjustment(tab.top(), tab.bottom(), viewport.top(), viewport.bottom()))
                .clamp(-max.y, px(0.)),
        );
        if after != before {
            scroll.set_offset(after);
            window.refresh();
        }
    }

    /// Returns the selected tab's value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.value.get()
    }

    fn shows(&self, key: &SharedString) -> bool {
        if let Some(value) = self.get_value() {
            return &value == key;
        }
        !self.checked.get()
            && self.context.options().value.is_none()
            && self.stop().as_ref() == Some(key)
    }

    /// Proposes a new value, which may be absent.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if let Some(key) = &value
            && self
                .context
                .props::<TabsTabProps>("tab", key)
                .is_some_and(|props| props.disabled)
        {
            return false;
        }
        let options = self.context.options();
        let tabs = self.tabs();
        let old = self.get_value();
        let index = |key: Option<&SharedString>| tabs.iter().position(|tab| Some(tab.key()) == key);
        let direction = match (
            index(old.as_ref()),
            index(value.as_ref()),
            options.orientation,
        ) {
            (Some(a), Some(b), TabsOrientation::Horizontal) if a < b => TabsDirection::Right,
            (Some(a), Some(b), TabsOrientation::Horizontal) if a > b => TabsDirection::Left,
            (Some(a), Some(b), TabsOrientation::Vertical) if a < b => TabsDirection::Down,
            (Some(a), Some(b), TabsOrientation::Vertical) if a > b => TabsDirection::Up,
            _ => TabsDirection::None,
        };
        let agent = how.source == crate::kernel::ChangeSource::Agent;
        if !agent && old == value {
            self.agent_on.take();
        }
        let accepted = self.value.request(value, how, |next, details| {
            if let Some(callback) = &options.on_value_change {
                callback(next, details, window, cx);
            }
            // A subscriber can read panel presence synchronously during the
            // write. Preserve the old panel before the store announces it.
            if !details.canceled() && self.value.get() == old {
                if agent
                    && self.agent_on.borrow().as_ref() != old.as_ref()
                    && let Some(key) = &old
                {
                    self.retained.borrow_mut().insert(key.clone());
                }
                self.direction.set(match (direction, options.rtl) {
                    (TabsDirection::Right, true) => TabsDirection::Left,
                    (TabsDirection::Left, true) => TabsDirection::Right,
                    _ => direction,
                });
            }
        });
        if accepted {
            self.prune_exit_tasks();
            if options.value.is_none() && old != self.value.get() {
                self.panel_change(old, agent);
            }
            self.context.notify(cx);
        }
        accepted
    }

    /// Selects a tab unless it is disabled.
    pub fn select(
        &self,
        value: SharedString,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_value(Some(value), how, window, cx)
    }

    /// Focuses the tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(stop) = self
            .stop()
            .and_then(|key| self.context.parts().get("tab", &key))
        {
            stop.focus().focus(window, cx);
            self.reveal(stop.key(), window);
        }
    }

    fn navigate(&self, key: &str, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let options = self.context.options();
        let tabs = self.tabs();
        let Some(current) = tabs.iter().position(|tab| tab.key().as_ref() == key) else {
            return;
        };
        let direction = match (event.keystroke.key.as_str(), options.rtl) {
            ("left", true) => "right",
            ("right", true) => "left",
            (key, _) => key,
        };
        let index = match (direction, options.orientation) {
            ("home", _) => 0,
            ("end", _) => tabs.len() - 1,
            ("left", TabsOrientation::Horizontal) | ("up", TabsOrientation::Vertical) => {
                current.checked_sub(1).unwrap_or(if options.r#loop {
                    tabs.len() - 1
                } else {
                    current
                })
            }
            ("right", TabsOrientation::Horizontal) | ("down", TabsOrientation::Vertical) => {
                if current + 1 < tabs.len() {
                    current + 1
                } else if options.r#loop {
                    0
                } else {
                    current
                }
            }
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        let tab = &tabs[index];
        tab.focus().focus(window, cx);
        self.reveal(tab.key(), window);
        if options.activation == TabsActivation::Automatic {
            self.select(
                tab.key().clone(),
                EventDetails {
                    reason: TabsValueChangeReason::ListNavigation,
                    event: Some(InputEvent::Key(event.clone())),
                    source: crate::kernel::ChangeSource::Keyboard,
                },
                window,
                cx,
            );
        }
    }
}

type Part<Props> = PartContext<TabsApi, Props>;

/// Root implementation for tabs.
#[derive(Debug)]
pub struct TabsPart;
impl PartSpec for TabsPart {
    type Primitive = TabsApi;
    type Props = ();
    type State = TabsState;

    fn slot() -> SlotDefinition<TabsApi, (), TabsState> {
        SlotDefinition::new("root", |_, part: &Part<()>| TabsState {
            value: part.instance.get_value(),
            orientation: part.instance.context.options().orientation,
            direction: part.instance.direction.get(),
        })
    }
}
impl RootPart for TabsPart {
    fn rendered(
        tabs: &Rc<crate::kernel::PrimitiveInstance<TabsApi>>,
        _: &crate::kernel::Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let tabs = Rc::downgrade(tabs);
        window.defer(cx, move |window, cx| {
            if let Some(tabs) = tabs.upgrade() {
                let registered = tabs.reconcile(window, cx);
                let selected = tabs.get_value();
                let changed = *tabs.observed.borrow() != selected;
                if (registered || changed)
                    && let Some(key) = &selected
                {
                    tabs.reveal(key, window);
                }
                if changed {
                    tabs.observed.replace(selected);
                    if let Some(controller) = &tabs.context.options().controller {
                        controller
                            .1
                            .borrow_mut()
                            .retain(|binding| binding.update(cx, |_, cx| cx.notify()).is_ok());
                    }
                }
            }
        });
    }
}

/// Unstyled root for a tab list and its panels.
pub type Tabs = Root<TabsPart>;
impl Tabs {
    /// Creates a tabs root.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: TabsOptions) -> Self {
        Self::make(options)
    }

    /// Creates tabs with default options.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self::make(TabsOptions::default())
    }
}

/// Tab list implementation.
#[derive(Debug)]
pub struct TabsListPart;
impl PartSpec for TabsListPart {
    type Primitive = TabsApi;
    type Props = ();
    type State = TabsListState;

    fn slot() -> SlotDefinition<TabsApi, (), TabsListState> {
        SlotDefinition::new("list", |_, part: &Part<()>| TabsListState {
            orientation: part.instance.context.options().orientation,
        })
        .role(Role::TabList)
        // TabsTabPart calls TabsApi::navigate on the focused tab.
        .keys(&[])
        .scrolls()
        .attrs(|_, part| Attrs {
            orientation: Some(match part.instance.context.options().orientation {
                TabsOrientation::Vertical => gpui::Orientation::Vertical,
                TabsOrientation::Horizontal => gpui::Orientation::Horizontal,
            }),
            ..Default::default()
        })
        .on_mouse_move(|part, event, _, cx| {
            let target = part
                .instance
                .tabs()
                .into_iter()
                .find(|tab| {
                    tab.bounds()
                        .is_some_and(|bounds| bounds.contains(&event.position))
                })
                .map(|tab| tab.key().clone());
            if *part.instance.hover.borrow() != target {
                part.instance.hover.replace(target);
                part.instance.context.notify(cx);
            }
        })
    }
}

/// Container of a tabs widget's tabs.
pub type TabsList = PartElement<TabsListPart>;

/// Tab implementation.
#[derive(Debug)]
pub struct TabsTabPart;
impl PartSpec for TabsTabPart {
    type Primitive = TabsApi;
    type Props = TabsTabProps;
    type State = TabsTabState;

    fn bind(part: &Part<TabsTabProps>, text: SharedString, _: &mut Window, _: &mut App) {
        let mut labels = part.instance.labels.borrow_mut();
        if text.is_empty() {
            labels.remove(part.handle.key());
        } else {
            labels.insert(part.handle.key().clone(), text);
        }
    }

    fn slot() -> SlotDefinition<TabsApi, TabsTabProps, TabsTabState> {
        SlotDefinition::new("tab", |_, part: &Part<TabsTabProps>| TabsTabState {
            selected: part.instance.shows(&part.props.value),
            disabled: part.props.disabled,
        })
        .selects(crate::kernel::Selects::reader(
            (),
            "tab-state",
            |part| vec![part.props.value.clone()],
            moved_tabs,
        ))
        .key(|props| props.value.clone())
        .role(Role::Tab)
        .focusable(|_, part| {
            if part.instance.stop().as_ref() == Some(&part.props.value) {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|_, part| Attrs {
            selected: Some(part.instance.shows(&part.props.value)),
            disabled: part.props.disabled,
            ..Attrs::default()
        })
        .on_key_down(|part, event, window, cx| {
            part.instance.navigate(&part.props.value, event, window, cx)
        })
        .press(|part, press, window, cx| {
            part.instance.select(
                part.props.value.clone(),
                EventDetails {
                    reason: TabsValueChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                window,
                cx,
            );
        })
    }
}

/// Pressable tab part.
pub type TabsTab = PartElement<TabsTabPart>;

/// Panel implementation.
#[derive(Debug)]
pub struct TabsPanelPart;
impl PartSpec for TabsPanelPart {
    type Primitive = TabsApi;
    type Props = TabsPanelProps;
    type State = TabsPanelState;

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let key = part.props.value.clone();
        let selected = part.instance.shows(&key);
        let exit_duration = part
            .instance
            .context
            .store()
            .get()
            .exiting
            .get(&key)
            .copied();
        if !selected
            && !cx.reduce_motion()
            && let Some(duration) = exit_duration
        {
            let weak = Rc::downgrade(&part.instance);
            part.instance
                .exit_tasks
                .borrow_mut()
                .entry(key.clone())
                .or_insert_with(|| {
                    let timer = cx.background_executor().timer(duration);
                    window.spawn(cx, async move |cx| {
                        timer.await;
                        let _ = cx.update(|window, cx| {
                            if let Some(owner) = weak.upgrade() {
                                owner.finish_exit(&key, cx);
                                window.refresh();
                            }
                        });
                    })
                });
            return mount.build(window, cx);
        }
        if !selected {
            return if part.instance.keep_panel(&part.props) {
                mount.hidden()
            } else {
                gpui::Empty.into_any_element()
            };
        }
        mount.build_with_tab_stop(window, cx)
    }

    fn slot() -> SlotDefinition<TabsApi, TabsPanelProps, TabsPanelState> {
        use crate::kernel::{PropKind, PropSchema};
        SlotDefinition::new("panel", |state: &TabsStore, part: &Part<TabsPanelProps>| {
            TabsPanelState {
                selected: part.instance.shows(&part.props.value),
                exiting: state.exiting.contains_key(&part.props.value),
            }
        })
        .selects(crate::kernel::Selects::reader(
            (),
            "panel-state",
            |part| vec![part.props.value.clone()],
            moved_panels,
        ))
        .key(|props| props.value.clone())
        .props(
            PropSchema::default()
                .with("value", PropKind::String)
                .with("keepMounted", PropKind::Boolean)
                .with("hiddenUntilFound", PropKind::Boolean),
        )
        .role(Role::TabPanel)
        .focusable(|_, part| {
            if part.instance.shows(&part.props.value) {
                Focusable::Tab
            } else {
                Focusable::No
            }
        })
        .present(|state, part| {
            part.instance.keep_panel(&part.props)
                || state.exiting.contains_key(&part.props.value)
                || part.instance.shows(&part.props.value)
        })
    }
}

/// Content shown when the associated tab is selected.
pub type TabsPanel = PartElement<TabsPanelPart>;

/// Options for the tab indicator.
#[derive(Clone, Debug, Default)]
pub struct TabsIndicatorProps {
    /// Uses the tab under the pointer until the pointer leaves the list.
    #[doc(alias = "followHover")]
    pub follow_hover: bool,
}

/// Geometry and selection direction for an indicator.
#[derive(Clone, Debug, Default)]
pub struct TabsIndicatorState {
    /// List orientation.
    pub orientation: TabsOrientation,
    /// Direction of the last selection.
    pub direction: TabsDirection,
    /// Measured bounds in the window, when the target has laid out.
    pub bounds: Option<gpui::Bounds<gpui::Pixels>>,
}

/// Implements the indicator slot.
#[derive(Debug)]
pub struct TabsIndicatorPart;
impl PartSpec for TabsIndicatorPart {
    type Primitive = TabsApi;
    type Props = TabsIndicatorProps;
    type State = TabsIndicatorState;

    fn slot() -> SlotDefinition<TabsApi, TabsIndicatorProps, TabsIndicatorState> {
        SlotDefinition::new("indicator", |_, part: &Part<TabsIndicatorProps>| {
            let api = &part.instance;
            let key = part
                .props
                .follow_hover
                .then(|| api.hover.borrow().clone())
                .flatten()
                .or_else(|| api.get_value());
            TabsIndicatorState {
                orientation: api.context.options().orientation,
                direction: api.direction.get(),
                bounds: key
                    .and_then(|value| api.context.parts().get("tab", &value))
                    .and_then(|tab| tab.bounds()),
            }
        })
    }
}

/// The indicator of the current tab.
pub type TabsIndicator = PartElement<TabsIndicatorPart>;

/// Props of a tab icon.
pub type TabsTabIconProps = crate::lists::ItemIconProps;
/// Render state of a tab icon.
pub type TabsTabIconState = crate::lists::ItemIconState;

/// Implements the tab icon slot.
#[derive(Debug)]
pub struct TabsTabIconPart;
impl PartSpec for TabsTabIconPart {
    type Primitive = TabsApi;
    type Props = TabsTabIconProps;
    type State = TabsTabIconState;

    fn slot() -> SlotDefinition<TabsApi, TabsTabIconProps, TabsTabIconState> {
        SlotDefinition::new("tab-icon", |_, part: &Part<TabsTabIconProps>| {
            TabsTabIconState {
                mirror: part.props.mirror,
            }
        })
    }
}

/// An app-supplied icon for a tab.
pub type TabsTabIcon = PartElement<TabsTabIconPart>;

/// Slot factory for the tab indicator feature.
#[doc(alias = "tabsIndicator")]
pub const TABS_INDICATOR: fn() -> SlotDefinition<TabsApi, TabsIndicatorProps, TabsIndicatorState> =
    TabsIndicatorPart::slot;

/// Slot factory for the tab icon feature.
#[doc(alias = "tabsItemIcons")]
pub const TABS_ITEM_ICONS: fn() -> SlotDefinition<TabsApi, TabsTabIconProps, TabsTabIconState> =
    TabsTabIconPart::slot;

/// External reference to the mounted tabs.
///
/// The controller exposes choice and focus operations while the primitive
/// instance remains private.
///
/// ```compile_fail
/// use gpui_ui_sdk::tabs::create_tabs_controller;
/// let controller = create_tabs_controller();
/// let primitive = controller.0;
/// ```
#[derive(Clone, Debug, Default)]
pub struct TabsController(
    Controller<TabsApi>,
    Rc<RefCell<Vec<gpui::WeakEntity<TabsBinding>>>>,
);

/// Creates an external tabs controller.
#[must_use]
#[doc(alias = "createTabsController")]
pub fn create_tabs_controller() -> TabsController {
    TabsController(create_controller(), Default::default())
}

impl TabsController {
    /// The tab with native keyboard focus. Manual activation lets this
    /// differ from the selected tab.
    #[must_use]
    pub fn focused_value(&self, window: &Window) -> Option<SharedString> {
        self.0
            .instance()?
            .tabs()
            .into_iter()
            .find(|tab| tab.focus().is_focused(window))
            .map(|tab| tab.key().clone())
    }

    /// Reads the selected value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.0.instance().and_then(|api| api.get_value())
    }

    /// Focuses the active tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(window, cx);
        }
    }

    /// Proposes a value regardless of mounted tabs.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        options: TabsChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_value(value, interaction(options), window, cx))
    }

    /// Selects a tab unless it is disabled.
    pub fn select(
        &self,
        value: SharedString,
        options: TabsChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.select(value, interaction(options), window, cx))
    }
}

fn interaction(options: TabsChangeOptions) -> Interaction {
    let reason = options.reason.unwrap_or(TabsValueChangeReason::Imperative);
    let common_reason = match reason {
        TabsValueChangeReason::FindInPage => ChangeReason::FindInPage,
        TabsValueChangeReason::Imperative => ChangeReason::Imperative,
        TabsValueChangeReason::ItemPress => ChangeReason::ItemPress,
        TabsValueChangeReason::ItemRemoved => ChangeReason::ItemRemoved,
        TabsValueChangeReason::ListNavigation => ChangeReason::ListNavigation,
    };
    let source = common_reason.source(
        options.event.as_ref().map(InputEvent::source),
        Default::default(),
    );
    EventDetails {
        reason,
        event: options.event,
        source,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tabs")))]
mod tests {
    use super::*;
    use gpui::{ParentElement, TestAppContext};

    struct Example(TabsOptions);

    impl gpui::Render for Example {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Tabs::with_options(self.0.clone())
                .child(
                    TabsList::with_props(()).children(["one", "two", "three"].map(|value| {
                        TabsTab::with_props(TabsTabProps {
                            value: value.into(),
                            disabled: false,
                        })
                        .child(value)
                    })),
                )
                .children(["one", "two", "three"].map(|value| {
                    TabsPanel::with_props(TabsPanelProps {
                        value: value.into(),
                        keep_mounted: false,
                        ..Default::default()
                    })
                    .child(value)
                }))
        }
    }

    #[gpui::test]
    fn manual_navigation_focuses_without_selecting_until_enter(cx: &mut TestAppContext) {
        let controller = create_tabs_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example(TabsOptions {
                controller: Some(controller.clone()),
                default_value: Some(Some("one".into())),
                activation: TabsActivation::Manual,
                ..Default::default()
            })
        });
        cx.run_until_parked();
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(controller.get_value(), Some("one".into()));
        crate::testing::settle(cx);
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(controller.get_value(), Some("two".into()));
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tabs")))]
mod cases;
