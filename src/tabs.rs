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
use gpui::{AnyElement, App, SharedString, Window, accesskit::Role};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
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
}

/// State of a panel.
#[derive(Clone, Debug, Default)]
pub struct TabsPanelState {
    /// Whether it is selected.
    pub selected: bool,
}

/// State of a tab list.
#[derive(Clone, Debug, Default)]
pub struct TabsListState {
    /// List orientation.
    pub orientation: TabsOrientation,
}

/// Implements selection and keyboard focus for tabs.
#[derive(Debug)]
pub struct TabsApi {
    context: PrimitiveContext<Self>,
    value: Change<Option<SharedString>, (), Option<SharedString>>,
    direction: Cell<TabsDirection>,
    hover: RefCell<Option<SharedString>>,
    mounted_keys: RefCell<Vec<SharedString>>,
    labels: RefCell<std::collections::HashMap<SharedString, SharedString>>,
    checked: Cell<bool>,
    observed: RefCell<Option<SharedString>>,
    retained: RefCell<std::collections::HashSet<SharedString>>,
    agent_on: RefCell<Option<SharedString>>,
}

/// The tabs primitive.
pub type TabsPrimitive = TabsApi;

impl Primitive for TabsApi {
    const NAME: &'static str = "tabs";
    type Options = TabsOptions;
    type State = Option<SharedString>;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn state(options: &Self::Options) -> Self::State {
        options
            .value
            .clone()
            .or_else(|| options.default_value.clone())
            .flatten()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            context.store().clone(),
            (),
            |value| value,
            |value, next| *value = next,
        );
        value.sync(context.options().value.clone());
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
            agent_on: RefCell::default(),
        }
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let old = self.value.get();
        let source = self.value.sync(context.options().value.clone());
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

    fn reconcile(&self, window: &mut Window, cx: &mut App) {
        let tabs = self.tabs();
        let keys: Vec<_> = tabs.iter().map(|tab| tab.key().clone()).collect();
        if *self.mounted_keys.borrow() == keys {
            return;
        }
        self.labels
            .borrow_mut()
            .retain(|key, _| self.context.parts().get("tab", key).is_some());
        if keys.is_empty() {
            return;
        }
        self.retained.borrow_mut().retain(|key| keys.contains(key));
        self.mounted_keys.replace(keys.clone());
        let initial = !self.checked.replace(true);
        let value = self.value.get();
        let options = self.context.options();
        if options.value.is_some() || value.as_ref().is_some_and(|key| keys.contains(key)) {
            return;
        }
        if let Some(key) = self.stop() {
            if initial {
                self.context
                    .store()
                    .update(vec![()], false, |value| *value = Some(key));
                self.context.notify(cx);
            } else {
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
        }
    }

    /// Returns the selected tab's value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        let options = self.context.options();
        self.value.get().or_else(|| {
            (options.value.is_none() && options.default_value.is_none())
                .then(|| self.stop())
                .flatten()
        })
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
        if self
            .context
            .props::<TabsTabProps>("tab", &value)
            .is_some_and(|props| props.disabled)
        {
            return false;
        }
        self.set_value(Some(value), how, window, cx)
    }

    /// Focuses the tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(stop) = self
            .stop()
            .and_then(|key| self.context.parts().get("tab", &key))
        {
            stop.focus().focus(window, cx);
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
                tabs.reconcile(window, cx);
                let selected = tabs.get_value();
                if *tabs.observed.borrow() != selected {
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
            selected: part.instance.get_value().as_ref() == Some(&part.props.value),
            disabled: part.props.disabled,
        })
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
            selected: Some(part.instance.get_value().as_ref() == Some(&part.props.value)),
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
        if (part.props.keep_mounted || part.instance.retained.borrow().contains(&part.props.value))
            && part.instance.get_value().as_ref() != Some(&part.props.value)
        {
            return mount.hidden();
        }
        mount.build(window, cx)
    }

    fn slot() -> SlotDefinition<TabsApi, TabsPanelProps, TabsPanelState> {
        SlotDefinition::new("panel", |_, part: &Part<TabsPanelProps>| TabsPanelState {
            selected: part.instance.get_value().as_ref() == Some(&part.props.value),
        })
        .key(|props| props.value.clone())
        .role(Role::TabPanel)
        .present(|_, part| {
            part.props.keep_mounted
                || part.instance.retained.borrow().contains(&part.props.value)
                || part.instance.get_value().as_ref() == Some(&part.props.value)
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
    let source = ChangeOptions {
        reason: None::<ChangeReason>,
        event: options.event.clone(),
    }
    .resolve(ChangeReason::Imperative)
    .source;
    EventDetails {
        reason: options.reason.unwrap_or(TabsValueChangeReason::Imperative),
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
