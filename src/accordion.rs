//! Upstream `components/accordion/accordion.ts`. Compose `Accordion::new()` with items and their header, trigger and panel parts.
//! The GPUI part scope ties item parts to their owner. Native focus handles replace HTML IDs.

mod agent;
pub use agent::AccordionAgentBinding;

use crate::{
    disclosure::{PendingReason, bind_panel, create_pending_reason, focus_pressed_trigger},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeReason, Controller, EventDetails, Focusable,
        InputEvent, Primitive, PrimitiveContext, PropKind, PropSchema, PropSpec, Scope, Selects,
        SlotDefinition, SlotFactory, StatePatch, Subscription, create_change, create_controller,
        dispatch, elements, selects,
    },
    motion::{PanelOpening, PanelOptions},
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{AnyElement, App, Role, SharedString, Window};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Why a disclosure changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccordionValueChangeReason {
    /// The trigger was activated.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// Search revealed a closed panel.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// The application requested a change.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides the source of an open change.
#[derive(Clone, Debug, Default)]
pub struct AccordionChangeOptions {
    /// The reason for the change.
    pub reason: Option<AccordionValueChangeReason>,
    /// The event behind the change.
    pub event: Option<InputEvent>,
}

type OpenCallback = Rc<dyn Fn(bool, &mut ChangeDetails<AccordionValueChangeReason, InputEvent>)>;
type ChangeCallback =
    Rc<dyn Fn(&[SharedString], &mut ChangeDetails<AccordionValueChangeReason, InputEvent>)>;

/// Settings for the accordion.
#[derive(Clone)]
pub struct AccordionOptions {
    /// Controlled open item values.
    pub value: Option<Vec<SharedString>>,
    /// Initially open item values.
    #[doc(alias = "defaultValue")]
    pub default_value: Vec<SharedString>,
    /// Options allow more than one open item.
    pub multiple: bool,
    /// The one open item may close in single mode.
    pub collapsible: bool,
    /// All triggers ignore presses.
    pub disabled: bool,
    /// Retain panels when they close.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Retain closed panels for application search.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: bool,
    /// Requests permission to change the open item set.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ChangeCallback>,
    /// Controls the accordion from outside the root.
    pub controller: Option<AccordionController>,
    /// Enables diagnostics.
    pub debug: bool,
    form_disabled: bool,
}
impl Default for AccordionOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: Vec::new(),
            multiple: false,
            collapsible: true,
            disabled: false,
            keep_mounted: false,
            hidden_until_found: false,
            on_value_change: None,
            controller: None,
            debug: false,
            form_disabled: false,
        }
    }
}
impl std::fmt::Debug for AccordionOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccordionOptions")
            .field("value", &self.value)
            .field("multiple", &self.multiple)
            .field("collapsible", &self.collapsible)
            .finish_non_exhaustive()
    }
}

/// State exposed to the root.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccordionState {
    /// Open item values.
    pub value: Vec<SharedString>,
    /// Whether every trigger ignores presses.
    pub disabled: bool,
    /// Whether multiple panels may open.
    pub multiple: bool,
}

/// Properties supplied to one item.
#[derive(Clone, Default)]
pub struct AccordionItemProps {
    /// Stable item value, generated when absent.
    pub value: Option<SharedString>,
    /// The item's trigger ignores presses.
    pub disabled: bool,
    /// Runs before the root callback and may cancel the change.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenCallback>,
    /// Runs after the panel settles.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
}
impl std::fmt::Debug for AccordionItemProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccordionItemProps")
            .field("value", &self.value)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// State exposed to an item and its parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccordionItemState {
    /// Whether this panel is open.
    pub open: bool,
    /// Whether this item's trigger ignores presses.
    pub disabled: bool,
    /// Zero-based traversal index, or -1 for an unmounted item.
    pub index: isize,
}

/// The header takes no properties.
pub type AccordionHeaderProps = ();
/// State exposed to the header.
pub type AccordionHeaderState = AccordionItemState;
/// State exposed to the trigger.
pub type AccordionTriggerState = AccordionItemState;
/// State exposed to the panel.
pub type AccordionPanelState = AccordionItemState;

/// Trigger configuration.
#[derive(Clone, Copy, Debug, Default)]
pub struct AccordionTriggerProps {
    /// Disable this trigger independently of its item.
    pub disabled: bool,
}

/// Panel configuration. Absent values inherit from the root.
#[derive(Clone, Copy, Debug, Default)]
pub struct AccordionPanelProps {
    /// Native height transition, in place of a CSS transition on the panel.
    /// The unstyled default is immediate.
    pub motion: Option<crate::motion::PresenceMotion>,
    /// Retain the panel while closed.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: Option<bool>,
    /// Keep the closed panel for application search.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: Option<bool>,
}

/// The core accordion primitive.
#[derive(Debug)]
pub struct AccordionPrimitive;

impl AccordionPrimitive {
    /// The primitive option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        AccordionApi::schema()
    }
    /// The primitive slot definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<AccordionApi> {
        AccordionApi::slots()
    }
}

pub(crate) fn open_changes<'a>(
    old: &'a [SharedString],
    next: &'a [SharedString],
) -> impl Iterator<Item = (&'a SharedString, bool)> {
    let mut seen = std::collections::HashSet::new();
    old.iter().chain(next).filter_map(move |key| {
        let opened = next.contains(key);
        (seen.insert(key) && opened != old.contains(key)).then_some((key, opened))
    })
}

pub(crate) fn next_value(
    mut old: Vec<SharedString>,
    key: SharedString,
    open: bool,
    multiple: bool,
    collapsible: bool,
) -> Option<Vec<SharedString>> {
    if old.contains(&key) == open || (!open && !multiple && !collapsible) {
        return None;
    }
    if open {
        if !multiple {
            old.clear();
        }
        old.push(key);
    } else {
        old.retain(|value| value != &key);
    }
    Some(old)
}

/// Persistent state of the accordion, including the order and presence of bound parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccordionStore {
    root: AccordionState,
    collapsible: bool,
    keep_mounted: bool,
    hidden_until_found: bool,
    items: Vec<SharedString>,
    panels: Vec<SharedString>,
    exiting: Vec<SharedString>,
}

impl AccordionStore {
    fn locked(&self, key: &SharedString) -> bool {
        !self.root.multiple && !self.collapsible && self.root.value.contains(key)
    }

    fn exiting_after(&self, next: &[SharedString]) -> Vec<SharedString> {
        self.panels
            .iter()
            .filter(|key| {
                !next.contains(key) && (self.exiting.contains(key) || self.root.value.contains(key))
            })
            .cloned()
            .collect()
    }
}

/// Operations available to the accordion's parts and controller.
#[derive(Debug)]
pub struct AccordionApi {
    context: PrimitiveContext<Self>,
    pending: Rc<RefCell<PendingReason<Option<Vec<SharedString>>>>>,
    opened: Rc<RefCell<HashMap<SharedString, PanelOpening>>>,
    change: Change<AccordionStore, &'static str, Vec<SharedString>>,
}

impl Primitive for AccordionApi {
    const NAME: &'static str = "accordion";
    type Options = AccordionOptions;
    type State = AccordionStore;
    type Key = &'static str;
    fn options() -> PropSchema {
        Self::schema()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &Self::Options) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|controller| controller.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), !o.default_value.is_empty());
    }

    fn state(o: &Self::Options) -> Self::State {
        AccordionStore {
            root: AccordionState {
                value: o.value.clone().unwrap_or_else(|| o.default_value.clone()),
                disabled: o.disabled || o.form_disabled,
                multiple: o.multiple,
            },
            collapsible: o.collapsible,
            keep_mounted: o.keep_mounted,
            hidden_until_found: o.hidden_until_found,
            ..Default::default()
        }
    }
    fn project(o: &Self::Options, held: &Self::State) -> StatePatch<Self::State, &'static str> {
        let mut patch = StatePatch::default();
        if let Some(value) = &o.value {
            if *value != held.root.value {
                patch.set(
                    "exiting",
                    |s: &mut AccordionStore| &mut s.exiting,
                    held.exiting_after(value),
                );
            }
            patch.set(
                "value",
                |s: &mut AccordionStore| &mut s.root.value,
                value.clone(),
            );
        }
        patch.set(
            "disabled",
            |s: &mut AccordionStore| &mut s.root.disabled,
            o.disabled || o.form_disabled,
        );
        patch.set(
            "multiple",
            |s: &mut AccordionStore| &mut s.root.multiple,
            o.multiple,
        );
        patch.set("collapsible", |s| &mut s.collapsible, o.collapsible);
        patch.set("keepMounted", |s| &mut s.keep_mounted, o.keep_mounted);
        patch.set(
            "hiddenUntilFound",
            |s| &mut s.hidden_until_found,
            o.hidden_until_found,
        );
        patch
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let change = create_change(
            context.store().clone(),
            "value",
            |s| &s.root.value,
            |s, value| s.root.value = value,
        );
        change.sync(context.options().value.clone());
        let pending = Rc::new(RefCell::new(create_pending_reason(None)));
        let opened = Rc::new(RefCell::new(HashMap::new()));
        let reason = pending.clone();
        let modes = opened.clone();
        let store = context.store().clone();
        let watch = context.store().subscribe(move |update| {
            let state = store.get();
            if update.previous.root.value == state.root.value {
                return;
            }
            let search_value = reason.borrow_mut().take();
            let why = if search_value.as_ref() == Some(&state.root.value) {
                PanelOpening::Instant
            } else {
                PanelOpening::Animate
            };
            let mut modes = modes.borrow_mut();
            for (key, open) in open_changes(&update.previous.root.value, &state.root.value) {
                if open {
                    modes.insert(key.clone(), why);
                } else {
                    modes.remove(key);
                }
            }
            drop(modes);
            if !update.delivered {
                let exiting = update.previous.exiting_after(&state.root.value);
                store.update(vec!["exiting"], false, |s| s.exiting = exiting);
            }
        });
        context.on_destroy(move || drop(watch));
        Self {
            pending,
            opened,
            context: context.clone(),
            change,
        }
    }
    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        self.change.sync(context.options().value.clone());
    }
}

impl AccordionApi {
    fn schema() -> PropSchema {
        PropSchema::default()
            .with("value", PropKind::List)
            .with("defaultValue", PropKind::List)
            .with("onValueChange", PropKind::Callback)
            .with("multiple", PropKind::Boolean)
            .with("collapsible", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
            .with("keepMounted", PropKind::Boolean)
            .with("hiddenUntilFound", PropKind::Boolean)
            .with("controller", PropKind::Value)
    }
    /// Slot definitions.
    #[must_use]
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ItemPart::slot())
            .slot(HeaderPart::slot())
            .slot(TriggerPart::slot())
            .slot(PanelPart::slot())
    }

    /// Root identity.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }
    /// Current options.
    #[must_use]
    pub fn options(&self) -> Rc<AccordionOptions> {
        self.context.options()
    }
    /// Open item values.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.change.get()
    }
    /// Whether an item is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self, value: &str) -> bool {
        self.context
            .store()
            .get()
            .root
            .value
            .iter()
            .any(|key| key.as_ref() == value)
    }
    fn item_props(&self, key: &str) -> Option<Rc<AccordionItemProps>> {
        self.context.props("item", key)
    }
    fn item_disabled(&self, key: &str) -> bool {
        let options = self.options();
        options.disabled
            || options.form_disabled
            || self.item_props(key).is_some_and(|p| p.disabled)
    }
    /// Sets open items. Within single mode only the first proposed item counts.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        mut value: Vec<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        let root = self.options();
        if !root.multiple {
            value.truncate(1);
        }
        let old = self.get_value();
        let reason = options.reason.unwrap_or_default();
        let source = match reason {
            AccordionValueChangeReason::Imperative => ChangeReason::Imperative,
            AccordionValueChangeReason::TriggerPress => ChangeReason::TriggerPress,
            AccordionValueChangeReason::FindInPage => ChangeReason::FindInPage,
        }
        .source(
            options.event.as_ref().map(InputEvent::source),
            Default::default(),
        );
        let details = EventDetails {
            reason,
            event: options.event,
            source,
        };
        for (key, open) in open_changes(&old, &value) {
            if let Some(callback) = self
                .item_props(key)
                .and_then(|props| props.on_open_change.clone())
                && dispatch(&open, details.clone(), |open, details| {
                    callback(*open, details)
                })
            {
                return false;
            }
        }
        self.pending
            .borrow_mut()
            .set((reason == AccordionValueChangeReason::FindInPage).then(|| value.clone()));
        let accepted = self.change.request(value, details, |value, details| {
            if let Some(callback) = &root.on_value_change {
                callback(value, details);
            }
        });
        if accepted {
            self.context.notify(cx);
        } else {
            self.pending.borrow_mut().take();
        }
        accepted
    }

    /// Opens the named item.
    pub fn open(
        &self,
        value: impl Into<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.set_open(value.into(), true, options, cx)
    }
    /// Closes the named item unless it must remain open.
    pub fn close(&self, value: &str, options: AccordionChangeOptions, cx: &mut App) -> bool {
        self.set_open(value.to_owned().into(), false, options, cx)
    }
    fn set_open(
        &self,
        key: SharedString,
        open: bool,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        let root = self.options();
        next_value(self.get_value(), key, open, root.multiple, root.collapsible)
            .is_some_and(|next| self.set_value(next, options, cx))
    }
    /// Toggles an item.
    pub fn toggle(
        &self,
        value: impl Into<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        let key = value.into();
        if self.is_open(&key) {
            self.close(&key, options, cx)
        } else {
            self.open(key, options, cx)
        }
    }
    /// Opens every enabled item in multiple mode.
    #[doc(alias = "openAll")]
    pub fn open_all(&self, options: AccordionChangeOptions, cx: &mut App) -> bool {
        if !self.options().multiple {
            crate::kernel::warn(
                "openAll() needs an accordion with `multiple`.",
                Some((Self::NAME, Some(self.id()))),
            );
            return false;
        }
        let mut next = self.get_value();
        let mut seen = std::collections::HashSet::new();
        next.retain(|key| seen.insert(key.clone()));
        for item in elements(&self.context, "item") {
            if seen.insert(item.key().clone()) && !self.item_disabled(item.key()) {
                next.push(item.key().clone());
            }
        }
        self.set_value(next, options, cx)
    }
    /// Closes all enabled items that may close.
    #[doc(alias = "closeAll")]
    pub fn close_all(&self, options: AccordionChangeOptions, cx: &mut App) -> bool {
        let mut next = self.get_value();
        let state = self.context.store().get();
        next.retain(|value| state.locked(value) || self.item_disabled(value));
        self.set_value(next, options, cx)
    }
    /// Focuses the requested trigger, or the first trigger when no value is given.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        let trigger = if let Some(value) = value {
            self.context.element("trigger", Some(value))
        } else {
            elements(&self.context, "trigger").into_iter().next()
        };
        if let Some(trigger) = trigger {
            trigger.focus().focus(window, cx);
        }
    }

    // GPUI supplies traversal order once every child has joined the frame.
    fn sync_parts(&self) -> bool {
        let keys = |slot| {
            elements(&self.context, slot)
                .iter()
                .map(|part| part.key().clone())
                .collect::<Vec<_>>()
        };
        let panels = keys("panel");
        let mut patch = StatePatch::default();
        let items = keys("item");
        let current = self.context.store().get();
        let reordered = items != current.items;
        patch.set("items", |s: &mut AccordionStore| &mut s.items, items);
        let mut exiting = current.exiting;
        exiting.retain(|key| panels.contains(key));
        patch.set("exiting", |s| &mut s.exiting, exiting);
        patch.set("panels", |s| &mut s.panels, panels);
        self.context.store().set(patch, false);
        reordered
    }

    fn finish_exit(&self, key: &str) {
        self.context.store().update(vec!["exiting"], false, |s| {
            s.exiting.retain(|value| value != key)
        });
    }

    fn item_state(
        &self,
        s: &AccordionStore,
        key: &SharedString,
        own_disabled: bool,
    ) -> AccordionItemState {
        AccordionItemState {
            open: s.root.value.contains(key),
            disabled: own_disabled
                || s.root.disabled
                || self.item_props(key).is_some_and(|p| p.disabled),
            index: s
                .items
                .iter()
                .position(|item| item == key)
                .and_then(|index| isize::try_from(index).ok())
                .unwrap_or(-1),
        }
    }
}

/// A handle to the mounted accordion.
#[derive(Clone, Debug, Default)]
pub struct AccordionController(Controller<AccordionApi>);

/// A controller to pass to the root.
#[must_use]
#[doc(alias = "createAccordionController")]
pub fn create_accordion_controller() -> AccordionController {
    AccordionController(create_controller())
}

impl AccordionController {
    /// Open item values.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_value())
    }
    /// Whether an item is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self, value: &str) -> bool {
        self.0.instance().is_some_and(|api| api.is_open(value))
    }
    /// Requests a new set of open items.
    #[doc(alias = "setValue")]
    #[must_use]
    pub fn set_value(
        &self,
        value: Vec<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|api| api.set_value(value, options, cx))
    }
    /// Opens an item.
    pub fn open(
        &self,
        value: impl Into<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("open")
            .is_some_and(|api| api.open(value, options, cx))
    }
    /// Closes an item.
    #[must_use]
    pub fn close(&self, value: &str, options: AccordionChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("close")
            .is_some_and(|api| api.close(value, options, cx))
    }
    /// Toggles an item.
    pub fn toggle(
        &self,
        value: impl Into<SharedString>,
        options: AccordionChangeOptions,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("toggle")
            .is_some_and(|api| api.toggle(value, options, cx))
    }
    /// Opens every enabled item when multiple items may open.
    #[doc(alias = "openAll")]
    #[must_use]
    pub fn open_all(&self, options: AccordionChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("openAll")
            .is_some_and(|api| api.open_all(options, cx))
    }
    /// Closes every enabled item that may close.
    #[doc(alias = "closeAll")]
    #[must_use]
    pub fn close_all(&self, options: AccordionChangeOptions, cx: &mut App) -> bool {
        self.0
            .for_action("closeAll")
            .is_some_and(|api| api.close_all(options, cx))
    }
    /// Focuses the named trigger or the first trigger.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.for_action("focus") {
            api.focus(value, window, cx);
        }
    }
}

impl PartSpec for AccordionApi {
    type Primitive = Self;
    type Props = ();
    type State = AccordionState;
    fn slot() -> SlotDefinition<Self, (), AccordionState> {
        SlotDefinition::new("root", |s: &AccordionStore, _| s.root.clone())
    }
}

impl RootPart for AccordionApi {
    fn rendered(
        instance: &Rc<crate::kernel::PrimitiveInstance<Self>>,
        _: &Scope,
        _: &mut Window,
        cx: &mut App,
    ) {
        let instance = Rc::downgrade(instance);
        cx.defer(move |cx| {
            if let Some(instance) = instance.upgrade()
                && instance.sync_parts()
            {
                instance.context().notify(cx);
            }
        });
    }

    fn prepare(o: &mut AccordionOptions, scope: &Scope) {
        o.form_disabled = crate::field::set_disables(scope);
    }
}

/// The unstyled accordion root.
pub type Accordion = Root<AccordionApi>;
impl Accordion {
    /// Builds an accordion with no panels open.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Supplies the controlled open items.
    #[must_use]
    pub fn value<V: Into<SharedString>>(self, values: impl IntoIterator<Item = V>) -> Self {
        self.set(|o| o.value = Some(values.into_iter().map(Into::into).collect()))
    }
    /// Sets the initially open items.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value<V: Into<SharedString>>(self, values: impl IntoIterator<Item = V>) -> Self {
        self.set(|o| o.default_value = values.into_iter().map(Into::into).collect())
    }
    /// Supplies the controller.
    #[must_use]
    pub fn controller(self, controller: AccordionController) -> Self {
        self.set(|o| o.controller = Some(controller))
    }
    /// Runs before the next open value is accepted.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        callback: impl Fn(&[SharedString], &mut ChangeDetails<AccordionValueChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.set(|o| o.on_value_change = Some(Rc::new(callback)))
    }
    /// Lets multiple panels open.
    #[must_use]
    pub fn multiple(self, value: bool) -> Self {
        self.set(|o| o.multiple = value)
    }
    /// Lets the last open item close in single mode.
    #[must_use]
    pub fn collapsible(self, value: bool) -> Self {
        self.set(|o| o.collapsible = value)
    }
    /// Disables all trigger presses.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|o| o.disabled = value)
    }
    /// Keeps panels mounted when closed.
    #[must_use]
    #[doc(alias = "keepMounted")]
    pub fn keep_mounted(self, value: bool) -> Self {
        self.set(|o| o.keep_mounted = value)
    }
    /// Keeps closed panels available to application search.
    #[must_use]
    #[doc(alias = "hiddenUntilFound")]
    pub fn hidden_until_found(self, value: bool) -> Self {
        self.set(|o| o.hidden_until_found = value)
    }
    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|o| o.debug = value)
    }
}

#[derive(Debug)]
struct ItemScope {
    root: Rc<crate::kernel::PrimitiveInstance<AccordionApi>>,
    key: SharedString,
}

fn owned_item(
    part: &crate::kernel::PrimitiveInstance<AccordionApi>,
    scope: &Scope,
) -> Option<Rc<ItemScope>> {
    scope.find_where(|scope: &ItemScope| std::ptr::eq(part, scope.root.as_ref()))
}

fn item_key(scope: &Scope) -> SharedString {
    scope
        .find::<crate::kernel::PrimitiveInstance<AccordionApi>>()
        .and_then(|root| owned_item(&root, scope))
        .map_or_else(SharedString::default, |scope| scope.key.clone())
}

// Standalone kernel bindings have no root render to collect them.
fn bind_part<P>(part: &crate::kernel::PartContext<AccordionApi, P>) -> Option<Subscription> {
    if part.instance.context().parts().rendered(&part.handle) {
        return None;
    }
    part.instance.sync_parts();
    let instance = Rc::downgrade(&part.instance);
    Some(Subscription::new(move || {
        if let Some(instance) = instance.upgrade() {
            instance.sync_parts();
        }
    }))
}

fn item_value<P>() -> Selects<AccordionApi, P> {
    selects(
        "value",
        "value",
        |part| vec![part.handle.key().clone()],
        |s: &AccordionStore| serde_json::json!(s.root.value),
    )
}

fn ignore<P>(field: &'static str) -> Selects<AccordionApi, P> {
    selects(field, field, |_| Vec::new(), |_| serde_json::Value::Null)
}

fn inherited_value() -> PropSchema {
    PropSchema::default().with(
        "value",
        PropSpec::From {
            kind: PropKind::String,
            from: "item",
            required: false,
        },
    )
}

/// Implementation of the item slot.
#[derive(Debug)]
pub struct ItemPart;
/// The owner of an accordion item's parts.
pub type AccordionItem = PartElement<ItemPart>;
impl AccordionItem {
    /// Creates a new item with a generated value.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing accordion"
    )]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Supplies the controlled selection key for this item.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.value = Some(value.into()))
    }
    /// Disables trigger presses for this item.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|p| p.disabled = disabled)
    }
    /// Runs before the item changes its open state.
    #[must_use]
    #[doc(alias = "onOpenChange")]
    pub fn on_open_change(
        self,
        callback: impl Fn(bool, &mut ChangeDetails<AccordionValueChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.map_props(|p| p.on_open_change = Some(Rc::new(callback)))
    }
    /// Runs after the item's panel settles.
    #[must_use]
    #[doc(alias = "onOpenChangeComplete")]
    pub fn on_open_change_complete(self, callback: impl Fn(bool) + 'static) -> Self {
        self.map_props(|p| p.on_open_change_complete = Some(Rc::new(callback)))
    }
}
impl PartSpec for ItemPart {
    type Primitive = AccordionApi;
    type Props = AccordionItemProps;
    type State = AccordionItemState;
    fn key(props: &Self::Props, _: &Scope) -> SharedString {
        props.value.clone().unwrap_or_default()
    }
    fn provide(part: &crate::kernel::PartContext<AccordionApi, Self::Props>) -> Scope {
        part.around.clone().with(Rc::new(ItemScope {
            root: part.instance.clone(),
            key: part.handle.key().clone(),
        }))
    }
    fn slot() -> SlotDefinition<AccordionApi, Self::Props, Self::State> {
        SlotDefinition::<AccordionApi, AccordionItemProps, _>::new("item", |s, p| {
            p.instance.item_state(s, p.handle.key(), p.props.disabled)
        })
        .key(|props| props.value.clone().unwrap_or_default())
        .props(
            PropSchema::default()
                .with("value", PropKind::Id)
                .with("disabled", PropKind::Boolean)
                .with("onOpenChange", PropKind::Callback)
                .with("onOpenChangeComplete", PropKind::Callback),
        )
        .bind(bind_part)
        .selects(item_value())
        .selects(ignore("exiting"))
        .selects(ignore("panels"))
    }
}

/// Implementation of the header slot.
#[derive(Debug)]
pub struct HeaderPart;
/// The accordion header.
pub type AccordionHeader = PartElement<HeaderPart>;

impl AccordionHeader {
    /// Creates a header for the enclosing item.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing item"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
impl PartSpec for HeaderPart {
    type Primitive = AccordionApi;
    type Props = AccordionHeaderProps;
    type State = AccordionHeaderState;
    fn key(_: &Self::Props, around: &Scope) -> SharedString {
        item_key(around)
    }
    fn slot() -> SlotDefinition<AccordionApi, Self::Props, Self::State> {
        SlotDefinition::<AccordionApi, AccordionHeaderProps, _>::new("header", |s, p| {
            p.instance.item_state(s, p.handle.key(), false)
        })
        .requires_scope(|instance, scope| owned_item(instance, scope).is_some())
        .props(inherited_value())
        .selects(item_value())
        .selects(ignore("exiting"))
        .selects(ignore("panels"))
        .role(Role::Heading)
    }
}

/// Implementation of the trigger slot.
#[derive(Debug)]
pub struct TriggerPart;
/// The accordion trigger. Its text names the associated panel.
/// Use `aria_label` on the trigger when its content is nested in a styled element.
pub type AccordionTrigger = PartElement<TriggerPart>;

impl AccordionTrigger {
    /// Creates a trigger for the enclosing item.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing item"
    )]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Disables this trigger.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|p| p.disabled = disabled)
    }
}
impl PartSpec for TriggerPart {
    type Primitive = AccordionApi;
    type Props = AccordionTriggerProps;
    type State = AccordionTriggerState;
    fn key(_: &Self::Props, around: &Scope) -> SharedString {
        item_key(around)
    }
    fn bind(
        part: &crate::kernel::PartContext<AccordionApi, Self::Props>,
        text: SharedString,
        _: &mut Window,
        cx: &mut App,
    ) {
        let text = part.handle.explicit_label.borrow().clone().unwrap_or(text);
        if *part.handle.accessible_text.borrow() != text {
            part.handle.accessible_text.replace(text);
            part.instance.context.notify(cx);
        }
    }
    fn slot() -> SlotDefinition<AccordionApi, Self::Props, Self::State> {
        SlotDefinition::<AccordionApi, AccordionTriggerProps, _>::new("trigger", |s, p| {
            p.instance.item_state(s, p.handle.key(), p.props.disabled)
        })
        .requires_scope(|instance, scope| owned_item(instance, scope).is_some())
        .props(inherited_value().with("disabled", PropKind::Boolean))
        .bind_rendered_text()
        .selects(item_value())
        .selects(ignore("exiting"))
        .selects(selects(
            "panels",
            "panels",
            |part| vec![part.handle.key().clone()],
            |s| serde_json::json!(s.panels),
        ))
        .focusable(|_, _| Focusable::Tab)
        .attrs(|s, p| {
            let key = p.handle.key();
            Attrs {
                role: Some(Role::Button),
                expanded: Some(s.root.value.contains(key)),
                disabled: p.props.disabled
                    || s.root.disabled
                    || p.instance.item_props(key).is_some_and(|item| item.disabled)
                    || s.locked(key),
                ..Default::default()
            }
        })
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key != "enter"
                || event.keystroke.modifiers.modified()
                || !part.handle.focus().is_focused(window)
            {
                return;
            }
            window.prevent_default();
            cx.stop_propagation();
            let key = part.handle.key();
            if !event.is_held && !part.props.disabled && !part.instance.item_disabled(key) {
                part.instance.toggle(
                    key.clone(),
                    AccordionChangeOptions {
                        reason: Some(AccordionValueChangeReason::TriggerPress),
                        event: Some(InputEvent::Key(event.clone())),
                    },
                    cx,
                );
            }
        })
        .press(|p, press, window, cx| {
            let key = p.handle.key();
            if p.props.disabled || p.instance.item_disabled(key) {
                window.prevent_default();
                return;
            }
            focus_pressed_trigger(Some(p.handle.focus()), window, cx);
            crate::kernel::with_source(press.source, || {
                p.instance.toggle(
                    key.clone(),
                    AccordionChangeOptions {
                        reason: Some(AccordionValueChangeReason::TriggerPress),
                        event: press.event.cloned().map(InputEvent::Click),
                    },
                    cx,
                )
            });
        })
    }
}

/// Implementation of the panel slot.
#[derive(Debug)]
pub struct PanelPart;
/// The accordion panel.
pub type AccordionPanel = PartElement<PanelPart>;

impl AccordionPanel {
    /// Creates a panel for the enclosing item.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing item"
    )]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Overrides the root's `keep_mounted` setting.
    #[must_use]
    #[doc(alias = "keepMounted")]
    pub fn keep_mounted(self, value: bool) -> Self {
        self.map_props(|p| p.keep_mounted = Some(value))
    }
    /// Overrides the root's `hidden_until_found` setting.
    #[must_use]
    #[doc(alias = "hiddenUntilFound")]
    pub fn hidden_until_found(self, value: bool) -> Self {
        self.map_props(|p| p.hidden_until_found = Some(value))
    }
}
impl PartSpec for PanelPart {
    type Primitive = AccordionApi;
    type Props = AccordionPanelProps;
    type State = AccordionPanelState;
    fn key(_: &Self::Props, around: &Scope) -> SharedString {
        item_key(around)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let api = &part.instance;
        if owned_item(api, &part.around).is_none() {
            return mount.build(window, cx);
        }
        let key = part.handle.key();
        let open = api.is_open(key);
        let animated = part.props.motion.is_some();
        let motion = part
            .props
            .motion
            .unwrap_or_else(|| crate::motion::PresenceMotion {
                duration: std::time::Duration::ZERO,
                ..Default::default()
            });
        let retain = part
            .props
            .keep_mounted
            .unwrap_or(api.options().keep_mounted)
            || part
                .props
                .hidden_until_found
                .unwrap_or(api.options().hidden_until_found);
        // The panel's state belongs to consecutive renders of this part,
        // including renders where the panel is closed.
        let state_key = gpui::ElementId::Name(
            format!("accordion-panel-state-{:p}", Rc::as_ptr(&part.handle)).into(),
        );
        let panel = window.use_keyed_state(state_key, cx, |_, cx| {
            let target = Rc::downgrade(api);
            let key = key.clone();
            bind_panel(
                open,
                PanelOptions {
                    motion,
                    trigger: api
                        .context
                        .element("trigger", Some(&key))
                        .map(|handle| handle.focus().clone()),
                    on_settled: Some(Rc::new(move |open, _, _| {
                        let Some(instance) = target.upgrade() else {
                            return;
                        };
                        instance.opened.borrow_mut().remove(&key);
                        if !open {
                            instance.finish_exit(&key);
                        }
                        if let Some(callback) = instance
                            .item_props(&key)
                            .and_then(|props| props.on_open_change_complete.clone())
                        {
                            callback(open);
                        }
                    })),
                    ..Default::default()
                },
                cx,
            )
        });
        let panel = panel.read(cx).clone();
        if !open
            && part.handle.focus().contains_focused(window, cx)
            && let Some(trigger) = api.context.element("trigger", Some(key))
        {
            trigger.focus().focus(window, cx);
        }
        panel.update(cx, |panel, cx| {
            panel.set_motion(motion);
            if panel.is_open(cx) != open {
                let mode = if open {
                    api.opened
                        .borrow()
                        .get(key)
                        .copied()
                        .unwrap_or(PanelOpening::Mount)
                } else {
                    PanelOpening::Animate
                };
                panel.set_open(open, mode, window, cx);
            } else if !open
                && panel.phase(cx) == crate::motion::PresencePhase::Hidden
                && api.get().exiting.contains(key)
            {
                // A retained panel can open and close between draws. No
                // transition started, so no settlement callback will run.
                api.finish_exit(key);
            }
        });
        crate::disclosure::render_panel(mount, &panel, retain, animated, window, cx)
    }
    fn slot() -> SlotDefinition<AccordionApi, Self::Props, Self::State> {
        SlotDefinition::<AccordionApi, AccordionPanelProps, _>::new("panel", |s, p| {
            p.instance.item_state(s, p.handle.key(), false)
        })
        .requires_scope(|instance, scope| owned_item(instance, scope).is_some())
        .props(
            inherited_value()
                .with("keepMounted", PropKind::Boolean)
                .with("hiddenUntilFound", PropKind::Boolean),
        )
        .bind(bind_part)
        .selects(item_value())
        .selects(ignore("panels"))
        .selects(selects(
            "exiting",
            "exiting",
            |part| vec![part.handle.key().clone()],
            |s| serde_json::json!(s.exiting),
        ))
        .attrs(|s, part| {
            let label = part
                .instance
                .context
                .element("trigger", Some(part.handle.key()))
                .and_then(|handle| {
                    let text = handle.accessible_text.borrow();
                    (!text.is_empty()).then(|| text.clone())
                });
            Attrs {
                role: Some(Role::Region),
                hidden: !s.root.value.contains(part.handle.key())
                    && !s.exiting.contains(part.handle.key()),
                label,
                ..Default::default()
            }
        })
        .focusable(|_, _| Focusable::Programmatic)
        .present(|o, p| {
            o.root.value.contains(p.handle.key())
                || o.exiting.contains(p.handle.key())
                || p.props.keep_mounted.unwrap_or(o.keep_mounted)
                || p.props.hidden_until_found.unwrap_or(o.hidden_until_found)
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "accordion")))]
mod tests;
