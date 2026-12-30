//! Upstream `components/collapsible/collapsible.ts`. Compose `Collapsible::new()` with a trigger and panel.
//! GPUI uses native focus handles and application search in place of HTML IDs and browser find.

use crate::{
    disclosure::{PendingReason, create_pending_reason, focus_pressed_trigger},
    kernel::{
        Attrs, Change, ChangeDetails, ChangeReason, ChangeSource, Controller, EventDetails,
        Focusable, InputEvent, Primitive, PrimitiveContext, PropKind, PropSchema, Scope,
        SlotDefinition, SlotFactory, StatePatch, create_change, create_controller,
    },
    motion::{PanelBinding, PanelOpening, PanelOptions, bind_panel},
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{AnyElement, App, Entity, IntoElement, Role, SharedString, Window};
use std::{cell::RefCell, rc::Rc};

/// Why a disclosure changed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CollapsibleOpenChangeReason {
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
pub struct CollapsibleChangeOptions {
    /// The reason for the change.
    pub reason: Option<CollapsibleOpenChangeReason>,
    /// The event behind the change.
    pub event: Option<InputEvent>,
}

type Changed = Rc<dyn Fn(bool, &mut ChangeDetails<CollapsibleOpenChangeReason, InputEvent>)>;
type Completed = Rc<dyn Fn(bool)>;

/// Settings for the collapsible.
#[derive(Clone, Default)]
pub struct CollapsibleOptions {
    /// Controlled open state.
    pub open: Option<bool>,
    /// Initial uncontrolled open state.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Whether presses are disabled.
    pub disabled: bool,
    /// Requests permission to change the open state.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<Changed>,
    /// Reports settled open state.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Completed>,
    /// Controls the collapsible from outside the root.
    pub controller: Option<CollapsibleController>,
    /// Enables diagnostics.
    pub debug: bool,
    form_disabled: bool,
}

impl std::fmt::Debug for CollapsibleOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CollapsibleOptions")
            .field("open", &self.open)
            .field("default_open", &self.default_open)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// State exposed to a collapsible part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollapsibleState {
    /// Whether the panel is open.
    pub open: bool,
    /// Whether the trigger ignores presses.
    pub disabled: bool,
}

/// The panel's state.
pub type CollapsiblePanelState = CollapsibleState;
/// The trigger's state.
pub type CollapsibleTriggerState = CollapsibleState;
/// The trigger takes no options.
pub type CollapsibleTriggerProps = ();

/// Settings for a panel.
#[derive(Clone, Copy, Debug, Default)]
pub struct CollapsiblePanelProps {
    /// Native height transition, in place of a CSS transition on the panel.
    /// The unstyled default is immediate.
    pub motion: Option<crate::motion::PresenceMotion>,
    /// Keep the closed panel mounted.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Retain a closed panel so app search can reveal it.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: bool,
}

/// The core collapsible primitive.
#[derive(Debug)]
pub struct CollapsiblePrimitive;

impl CollapsiblePrimitive {
    /// The primitive option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        CollapsibleApi::schema()
    }
    /// The primitive slot definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<CollapsibleApi> {
        CollapsibleApi::slots()
    }
}

/// The collapsible's operations.
#[derive(Debug)]
pub struct CollapsibleApi {
    context: PrimitiveContext<Self>,
    pending: Rc<RefCell<PendingReason<PanelOpening>>>,
    opened: Rc<std::cell::Cell<PanelOpening>>,
    panels: RefCell<Option<Entity<PanelBinding>>>,
    control_target: crate::platform::ControlTarget,
    change: Change<CollapsibleState, &'static str, bool>,
}

impl Primitive for CollapsibleApi {
    const NAME: &'static str = "collapsible";
    type Options = CollapsibleOptions;
    type State = CollapsibleState;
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
        visit("open", o.open.is_some(), o.default_open);
    }

    fn state(o: &Self::Options) -> Self::State {
        CollapsibleState {
            open: o.open.unwrap_or(o.default_open),
            disabled: o.disabled || o.form_disabled,
        }
    }
    fn project(o: &Self::Options, _: &Self::State) -> StatePatch<Self::State, &'static str> {
        let mut patch = StatePatch::default();
        if let Some(open) = o.open {
            patch.set("open", |s: &mut CollapsibleState| &mut s.open, open);
        }
        patch.set(
            "disabled",
            |s: &mut CollapsibleState| &mut s.disabled,
            o.disabled || o.form_disabled,
        );
        patch
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let change = create_change(
            context.store().clone(),
            "open",
            |s| &s.open,
            |s, open| s.open = open,
        );
        change.sync(context.options().open);
        let pending = Rc::new(RefCell::new(create_pending_reason(PanelOpening::Animate)));
        let opened = Rc::new(std::cell::Cell::new(PanelOpening::Mount));
        let reason = pending.clone();
        let modes = opened.clone();
        let store = context.store().clone();
        let watch = context.store().subscribe(move |update| {
            let state = store.get();
            if update.previous.open == state.open {
                return;
            }
            let why = reason.borrow_mut().take();
            modes.set(if state.open { why } else { PanelOpening::Mount });
        });
        context.on_destroy(move || drop(watch));
        Self {
            pending,
            opened,
            context: context.clone(),
            change,
            panels: RefCell::default(),
            control_target: Default::default(),
        }
    }
    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let o = context.options();
        self.change.sync(o.open);
        context.store().update(vec!["disabled"], false, |s| {
            s.disabled = o.disabled || o.form_disabled
        });
    }
}

impl CollapsibleApi {
    fn schema() -> PropSchema {
        PropSchema::default()
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
            .with("controller", PropKind::Value)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
    }

    /// The registered slots.
    #[must_use]
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(TriggerPart::slot())
            .slot(PanelPart::slot())
    }

    /// The root identity.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    /// Current options.
    #[must_use]
    pub fn options(&self) -> Rc<CollapsibleOptions> {
        self.context.options()
    }

    /// Whether the panel is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.change.get()
    }

    /// Moves focus to the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(trigger) = self.context.element("trigger", None) {
            trigger.focus().focus(window, cx);
        }
    }

    /// Requests a new open state.
    #[doc(alias = "setOpen")]
    pub fn set_open(&self, open: bool, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        if self.is_open() == open {
            return false;
        }
        let reason = options.reason.unwrap_or_default();
        let current = self.options();
        let source = match reason {
            CollapsibleOpenChangeReason::Imperative => ChangeReason::Imperative,
            CollapsibleOpenChangeReason::TriggerPress => ChangeReason::TriggerPress,
            CollapsibleOpenChangeReason::FindInPage => ChangeReason::FindInPage,
        }
        .source(
            options.event.as_ref().map(InputEvent::source),
            Default::default(),
        );
        self.pending
            .borrow_mut()
            .set(if reason == CollapsibleOpenChangeReason::FindInPage {
                PanelOpening::Instant
            } else {
                PanelOpening::Animate
            });
        let accepted = self.change.request(
            open,
            EventDetails {
                reason,
                event: options.event,
                source,
            },
            |open, details| {
                if let Some(callback) = &current.on_open_change {
                    callback(*open, details);
                }
            },
        );
        if accepted {
            self.context.notify(cx);
        } else {
            self.pending.borrow_mut().take();
        }
        accepted
    }

    /// Opens the panel.
    pub fn open(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(true, options, cx)
    }
    /// Closes the panel.
    pub fn close(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(false, options, cx)
    }
    /// Toggles the panel.
    pub fn toggle(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(!self.is_open(), options, cx)
    }
}

/// A handle to the mounted collapsible.
///
/// A GPUI entity containing a clone of this controller can also be tracked
/// with [`crate::agent::Agent::track`] while the disclosure is mounted.
#[derive(Clone, Debug, Default)]
pub struct CollapsibleController(Controller<CollapsibleApi>);

/// Creates a handle to pass to the root.
#[must_use]
#[doc(alias = "createCollapsibleController")]
pub fn create_collapsible_controller() -> CollapsibleController {
    CollapsibleController(create_controller())
}

impl CollapsibleController {
    /// Whether the panel is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_open())
    }
    /// Moves focus to the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(window, cx);
        }
    }
    /// Requests a new open state.
    #[doc(alias = "setOpen")]
    #[must_use]
    pub fn set_open(&self, open: bool, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_open(open, options, cx))
    }
    /// Opens the panel.
    #[must_use]
    pub fn open(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(true, options, cx)
    }
    /// Closes the panel.
    #[must_use]
    pub fn close(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(false, options, cx)
    }
    /// Toggles the panel.
    #[must_use]
    pub fn toggle(&self, options: CollapsibleChangeOptions, cx: &mut App) -> bool {
        self.set_open(!self.is_open(), options, cx)
    }
}

impl CollapsibleApi {
    fn trigger_label(&self) -> Option<SharedString> {
        let trigger = self.context.element("trigger", None)?;
        let label = trigger.accessible_text.borrow().clone();
        (!label.trim().is_empty()).then_some(label)
    }
}

impl crate::agent::Control for CollapsibleController {
    fn name(&self) -> (&str, &str) {
        ("collapsible", "")
    }

    fn inspect(&self) -> crate::agent::State {
        let Some(api) = self.0.instance() else {
            return Default::default();
        };
        let state = api.get();
        let mut snapshot = crate::agent::State {
            value: state.open.into(),
            properties: [
                ("open".into(), state.open.into()),
                ("disabled".into(), state.disabled.into()),
            ]
            .into(),
            ..Default::default()
        };
        if state.open
            && let Some(label) = api.trigger_label()
        {
            snapshot
                .properties
                .insert("buttons".into(), serde_json::json!([label]));
        }
        if !state.disabled {
            snapshot.actions.push("setOpen");
            if api.context.element("trigger", None).is_some() {
                snapshot.actions.push("press");
            }
        }
        snapshot
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        use serde_json::Value;
        let api = self.0.instance().ok_or("Collapsible is not mounted")?;
        if api.get().disabled {
            return Err("Collapsible is disabled".into());
        }
        let (open, reason) = match (action, args) {
            ("setOpen", [Value::Bool(open)]) => (*open, CollapsibleOpenChangeReason::Imperative),
            ("press", []) if api.context.element("trigger", None).is_some() => {
                (!api.is_open(), CollapsibleOpenChangeReason::TriggerPress)
            }
            ("press", [Value::String(label)]) => {
                let buttons = api.trigger_label().into_iter().map(|name| (name, ()));
                crate::agent::named_button(buttons, label)?.ok_or("Unknown disclosure trigger")?;
                (!api.is_open(), CollapsibleOpenChangeReason::TriggerPress)
            }
            _ => {
                return Err(
                    "Expected setOpen with a boolean or press with an optional trigger name".into(),
                );
            }
        };
        if api.is_open() == open {
            return Ok(());
        }
        let options = CollapsibleChangeOptions {
            reason: Some(reason),
            event: None,
        };
        if !crate::kernel::with_source(ChangeSource::Agent, || api.set_open(open, options, cx)) {
            return Err("Collapsible declined the change".into());
        }
        cx.notify();
        Ok(())
    }
}

impl PartSpec for CollapsibleApi {
    type Primitive = Self;
    type Props = ();
    type State = CollapsibleState;
    fn slot() -> SlotDefinition<Self, (), CollapsibleState> {
        SlotDefinition::new("root", |s: &CollapsibleState, _| *s)
    }
}

impl RootPart for CollapsibleApi {
    fn prepare(o: &mut CollapsibleOptions, scope: &Scope) {
        o.form_disabled = crate::field::set_disables(scope);
    }
}

/// The unstyled collapsible root.
pub type Collapsible = Root<CollapsibleApi>;

impl Collapsible {
    /// Creates a closed collapsible.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }

    /// Provides the controlled open state.
    #[must_use]
    pub fn open(self, open: bool) -> Self {
        self.set(|o| o.open = Some(open))
    }
    /// Sets the initial open state.
    #[must_use]
    #[doc(alias = "defaultOpen")]
    pub fn default_open(self, open: bool) -> Self {
        self.set(|o| o.default_open = open)
    }
    /// Stops the trigger from changing the open state.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|o| o.disabled = disabled)
    }
    /// Supplies the controller.
    #[must_use]
    pub fn controller(self, controller: CollapsibleController) -> Self {
        self.set(|o| o.controller = Some(controller))
    }
    /// Enables debugging.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }
    /// Runs before an open change and may veto it.
    #[must_use]
    #[doc(alias = "onOpenChange")]
    pub fn on_open_change(
        self,
        callback: impl Fn(bool, &mut ChangeDetails<CollapsibleOpenChangeReason, InputEvent>) + 'static,
    ) -> Self {
        self.set(|o| o.on_open_change = Some(Rc::new(callback)))
    }
    /// Runs after the open state settles.
    #[must_use]
    #[doc(alias = "onOpenChangeComplete")]
    pub fn on_open_change_complete(self, callback: impl Fn(bool) + 'static) -> Self {
        self.set(|o| o.on_open_change_complete = Some(Rc::new(callback)))
    }
}

/// Implementation of the trigger slot.
#[derive(Debug)]
pub struct TriggerPart;
/// The focusable collapsible trigger.
pub type CollapsibleTrigger = PartElement<TriggerPart>;
impl CollapsibleTrigger {
    /// Creates a trigger for the nearest root.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created within an enclosing root"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

impl PartSpec for TriggerPart {
    type Primitive = CollapsibleApi;
    type Props = CollapsibleTriggerProps;
    type State = CollapsibleTriggerState;
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let target = mount.context().instance.control_target.clone();
        mount.controls(target).build(window, cx)
    }

    fn bind(
        part: &crate::kernel::PartContext<CollapsibleApi, Self::Props>,
        text: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
        let label = part.handle.explicit_label.borrow().clone().unwrap_or(text);
        part.handle.accessible_text.replace(label);
    }
    fn slot() -> SlotDefinition<CollapsibleApi, (), CollapsibleTriggerState> {
        SlotDefinition::<CollapsibleApi, (), _>::new("trigger", |s, _| *s)
            .bind_rendered_text()
            .focusable(|_, _| Focusable::Tab)
            .attrs(|s, _| Attrs {
                role: Some(Role::Button),
                expanded: Some(s.open),
                disabled: s.disabled,
                ..Default::default()
            })
            .on_key_down(|part, event, window, cx| {
                if window.default_prevented()
                    || event.keystroke.key != "enter"
                    || event.keystroke.modifiers.modified()
                    || !part.handle.focus().is_focused(window)
                {
                    return;
                }
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held && !part.instance.context.store().get().disabled {
                    part.instance.toggle(
                        CollapsibleChangeOptions {
                            reason: Some(CollapsibleOpenChangeReason::TriggerPress),
                            event: Some(InputEvent::Key(event.clone())),
                        },
                        cx,
                    );
                }
            })
            .press(|part, press, window, cx| {
                if part.instance.context.store().get().disabled {
                    window.prevent_default();
                    return;
                }
                focus_pressed_trigger(Some(part.handle.focus()), window, cx);
                crate::kernel::with_source(press.source, || {
                    part.instance.toggle(
                        CollapsibleChangeOptions {
                            reason: Some(CollapsibleOpenChangeReason::TriggerPress),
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
/// The collapsible panel.
pub type CollapsiblePanel = PartElement<PanelPart>;
impl CollapsiblePanel {
    /// Creates a panel removed when closed by default.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created within an enclosing root"
    )]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Retains the panel while closed.
    #[must_use]
    #[doc(alias = "keepMounted")]
    pub fn keep_mounted(self, keep: bool) -> Self {
        self.map_props(|p| p.keep_mounted = keep)
    }
    /// Retains the panel for app search.
    #[must_use]
    #[doc(alias = "hiddenUntilFound")]
    pub fn hidden_until_found(self, keep: bool) -> Self {
        self.map_props(|p| p.hidden_until_found = keep)
    }
}

impl PartSpec for PanelPart {
    type Primitive = CollapsibleApi;
    type Props = CollapsiblePanelProps;
    type State = CollapsiblePanelState;
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let api = &part.instance;
        let open = api.is_open();
        let animated = part.props.motion.is_some();
        let motion = part
            .props
            .motion
            .unwrap_or_else(|| crate::motion::PresenceMotion {
                duration: std::time::Duration::ZERO,
                ..Default::default()
            });
        let retain = part.props.keep_mounted || part.props.hidden_until_found;
        let mut panels = api.panels.borrow_mut();
        if !open && !retain && panels.is_none() {
            return gpui::Empty.into_any_element();
        }
        let panel = panels
            .get_or_insert_with(|| {
                let target = Rc::downgrade(api);
                // A first press binds the panel during the opening. Only an
                // initially visible panel should skip its completion callback.
                bind_panel(
                    open && api.opened.get() == PanelOpening::Mount,
                    PanelOptions {
                        motion,
                        trigger: api
                            .context
                            .element("trigger", None)
                            .map(|handle| handle.focus().clone()),
                        on_settled: Some(Rc::new(move |open, _, _| {
                            if let Some(instance) = target.upgrade()
                                && let Some(callback) =
                                    instance.options().on_open_change_complete.clone()
                            {
                                callback(open);
                            }
                        })),
                        ..Default::default()
                    },
                    cx,
                )
            })
            .clone();
        drop(panels);
        if !open
            && part.handle.focus().contains_focused(window, cx)
            && let Some(trigger) = api.context.element("trigger", None)
        {
            trigger.focus().focus(window, cx);
        }
        panel.update(cx, |panel, cx| {
            panel.set_motion(motion);
            if panel.is_open(cx) != open {
                let mode = if open {
                    api.opened.get()
                } else {
                    PanelOpening::Animate
                };
                panel.set_open(open, mode, window, cx);
            }
        });
        let target = api.control_target.clone();
        crate::disclosure::render_panel(
            mount.controlled_by(target),
            &panel,
            retain,
            animated,
            window,
            cx,
        )
    }
    fn slot() -> SlotDefinition<CollapsibleApi, CollapsiblePanelProps, CollapsiblePanelState> {
        SlotDefinition::<CollapsibleApi, CollapsiblePanelProps, _>::new("panel", |s, _| *s)
            .focusable(|_, _| Focusable::Programmatic)
            .present(|s, part| {
                s.open
                    || part.props.keep_mounted
                    || part.props.hidden_until_found
                    || part.props.motion.is_some()
            })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "collapsible")))]
mod tests;
