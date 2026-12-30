//! Upstream `components/navigation-menu/navigation-menu.ts`.
//! Compose a `NavigationMenu` with a list, keyed item triggers and content.
//! Native popup layers replace DOM portals.

mod binding;

pub use binding::NavigationMenuBinding;

use crate::{
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable as PartFocus, InputEvent, PartContext, Primitive, PrimitiveContext, Scope,
        SlotDefinition, create_change, create_controller,
    },
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
    platform::{
        Align, Anchor, LayerDismissReason, PositionOptions, PositionProps, Side, bind_popup_layer,
        compute_placement, snap_origin,
    },
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Empty,
    GlobalElementId, InspectorElementId, LayoutId, Pixels, Point, SharedString, Style, Task,
    Window, accesskit::Role, deferred, div, prelude::*, px, size,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::Duration,
};

const PANEL_TRANSITION: Duration = Duration::from_millis(150);

/// Why the open panel changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationMenuValueChangeReason {
    /// An application search revealed a retained panel.
    #[doc(alias = "find-in-page")]
    FindInPage,
    /// The pointer entered another trigger.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// A trigger was activated.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// Escape was pressed.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// A close control was activated.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The pointer was pressed outside.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// Focus left the navigation menu.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// A link was chosen.
    #[doc(alias = "link-press")]
    LinkPress,
    /// The outer menu closed.
    #[doc(alias = "parent-close")]
    ParentClose,
    /// The caller requested a change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides for an imperative value change.
pub type NavigationMenuChangeOptions = ChangeOptions<NavigationMenuValueChangeReason>;
type Interaction = EventDetails<NavigationMenuValueChangeReason, InputEvent>;
type Details = ChangeDetails<NavigationMenuValueChangeReason, InputEvent>;
type Listener = Rc<dyn Fn(&Option<SharedString>, &mut Details, &mut Window, &mut App)>;
type Complete = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// Options for a navigation menu.
#[derive(Clone)]
pub struct NavigationMenuOptions {
    /// Controlled open value. The inner option explicitly closes the menu.
    pub value: Option<Option<SharedString>>,
    /// Initially open item.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Receives a cancelable open-value proposal.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener>,
    /// Runs after an accepted open or close, including controlled updates.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Complete>,
    /// Delay before opening on hover.
    pub delay: Duration,
    /// Delay after leaving both trigger and content.
    #[doc(alias = "closeDelay")]
    pub close_delay: Duration,
    /// Opens when the pointer rests on a trigger.
    #[doc(alias = "openOnHover")]
    pub open_on_hover: bool,
    /// Closes when a link is activated without modifiers.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
    /// Orientation of the top-level trigger and link list.
    pub orientation: NavigationMenuOrientation,
    /// Reading direction for the native arrow keys and panel placement.
    pub rtl: bool,
    /// A controller that attaches to the mounted root.
    pub controller: Option<NavigationMenuController>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl Default for NavigationMenuOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: None,
            on_value_change: None,
            on_open_change_complete: None,
            delay: Duration::from_millis(50),
            close_delay: Duration::from_millis(50),
            open_on_hover: true,
            close_on_select: true,
            orientation: NavigationMenuOrientation::Horizontal,
            rtl: false,
            controller: None,
            debug: false,
        }
    }
}

impl std::fmt::Debug for NavigationMenuOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavigationMenuOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("delay", &self.delay)
            .field("close_delay", &self.close_delay)
            .field("open_on_hover", &self.open_on_hover)
            .field("close_on_select", &self.close_on_select)
            .field("orientation", &self.orientation)
            .field("controller", &self.controller)
            .finish_non_exhaustive()
    }
}

/// Render state of the root landmark.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavigationMenuState {
    /// The open item.
    pub value: Option<SharedString>,
    /// Whether any panel is open.
    pub open: bool,
    /// Top-level orientation.
    pub orientation: NavigationMenuOrientation,
    /// Whether this root is inside another menu's panel.
    pub nested: bool,
}

/// Item properties.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuItemProps {
    /// Identifies this item to triggers and panels.
    pub value: Option<SharedString>,
}

/// Item render state.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuItemState {
    /// Whether the item's panel is open.
    pub open: bool,
}

/// Trigger properties.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuTriggerProps {
    /// Overrides the parent item's key.
    pub value: Option<SharedString>,
    /// Keeps the trigger from opening.
    pub disabled: bool,
}

/// Trigger render state.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuTriggerState {
    /// Whether the trigger's panel is open.
    pub open: bool,
    /// Whether this trigger can be activated.
    pub disabled: bool,
}

/// Link properties.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuLinkProps {
    /// Marks the current page.
    pub current: bool,
    /// Overrides the root's link-close behavior.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: Option<bool>,
}

/// Link render state.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuLinkState {
    /// Whether the link represents the current page.
    pub current: bool,
}

/// Indicator properties.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuIndicatorProps {
    /// Follows a hovered trigger instead of the open one.
    #[doc(alias = "followHover")]
    pub follow_hover: bool,
}

type Instance = crate::kernel::PrimitiveInstance<NavigationMenuApi>;

/// Adapter-provided information about a nested menu.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuInternalOptions {
    /// Parent root and the panel key containing this root, if nested.
    pub parent: Option<(Weak<Instance>, SharedString)>,
}

/// The navigation menu primitive.
pub type NavigationMenuPrimitive = NavigationMenuApi;

/// Operations shared by the root's parts and controller.
#[derive(Debug)]
pub struct NavigationMenuApi {
    context: PrimitiveContext<Self>,
    value: Change<Option<SharedString>, (), Option<SharedString>>,
    internal: RefCell<NavigationMenuInternalOptions>,
    children: RefCell<Vec<Weak<Instance>>>,
    last_child_notification: RefCell<Option<SharedString>>,
    motion: Cell<Option<NavigationMenuMotion>>,
    last_open: Cell<bool>,
    pending_focus: RefCell<Option<SharedString>>,
    hover: RefCell<Option<SharedString>>,
    hover_opened_value: RefCell<Option<SharedString>>,
    timer: RefCell<Option<Task<()>>>,
    panels: RefCell<Weak<PanelFrame>>,
    shown: RefCell<Option<SharedString>>,
    trigger_order: RefCell<Vec<SharedString>>,
    exiting: RefCell<HashMap<SharedString, PanelExit>>,
    exit_order: Cell<usize>,
    waiting_for_close: Cell<bool>,
}

#[derive(Debug)]
struct PanelExit {
    motion: Option<NavigationMenuMotion>,
    order: usize,
    _remove: Task<()>,
}

impl Primitive for NavigationMenuApi {
    const NAME: &'static str = "navigation-menu";
    type Options = NavigationMenuOptions;
    type State = Option<SharedString>;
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
        options
            .value
            .clone()
            .unwrap_or_else(|| options.default_value.clone())
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let options = context.options();
        let value = create_change(
            context.store().clone(),
            (),
            |value| value,
            |value, next| *value = next,
        );
        value.sync(options.value.clone());
        Self {
            context: context.clone(),
            last_open: Cell::new(value.get().is_some()),
            last_child_notification: RefCell::new(value.get()),
            pending_focus: RefCell::default(),
            value,
            internal: RefCell::default(),
            children: RefCell::default(),
            motion: Cell::default(),
            hover: RefCell::default(),
            hover_opened_value: RefCell::default(),
            timer: RefCell::default(),
            panels: RefCell::default(),
            shown: RefCell::default(),
            trigger_order: RefCell::default(),
            exiting: RefCell::default(),
            exit_order: Cell::new(0),
            waiting_for_close: Cell::new(false),
        }
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let previous = self.get_value();
        self.value.sync(context.options().value.clone());
        let current = self.get_value();
        if current != previous {
            if *self.hover_opened_value.borrow() != current {
                self.hover_opened_value.take();
            }
            if *self.pending_focus.borrow() != current {
                self.pending_focus.take();
            }
        }
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

impl NavigationMenuApi {
    /// The primitive's option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, Number, String, Value};
        crate::kernel::PropSchema::default()
            .with("value", String)
            .with("defaultValue", String)
            .with("onValueChange", Callback)
            .with("onOpenChangeComplete", Callback)
            .with("delay", Number)
            .with("closeDelay", Number)
            .with("openOnHover", Boolean)
            .with("closeOnSelect", Boolean)
            .with("orientation", String)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    /// Native slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(NavigationMenuPart::slot())
            .slot(NavigationMenuListPart::slot())
            .slot(NavigationMenuItemPart::slot())
            .slot(NavigationMenuTriggerPart::slot())
            .slot(NavigationMenuContentPart::slot())
            .slot(NavigationMenuLinkPart::slot())
            .slot(NavigationMenuLinkIconPart::slot())
            .slot(NavigationMenuViewportPart::slot())
            .slot(NavigationMenuIndicatorPart::slot())
    }

    /// Reads the current open value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.value.get()
    }

    /// Whether a panel is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.get_value().is_some()
    }

    fn check_children(&self, window: &mut Window, cx: &mut App) {
        let current = self.get_value();
        // A controlled child can decline to close. Only a new parent
        // selection warrants another request, even across repeated renders.
        if self.last_child_notification.replace(current.clone()) == current {
            return;
        }
        let children: Vec<_> = self
            .children
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for child in children {
            let parent = child.internal.borrow().parent.clone();
            if let Some((owner, key)) = parent
                && owner
                    .upgrade()
                    .is_some_and(|owner| std::ptr::eq(owner.api(), self))
                && !self.open(&key)
                && child.is_open()
            {
                child.close(
                    EventDetails {
                        reason: NavigationMenuValueChangeReason::ParentClose,
                        event: None,
                        source: crate::kernel::ChangeSource::Programmatic,
                    },
                    window,
                    cx,
                );
            }
        }
    }

    fn open(&self, key: &SharedString) -> bool {
        self.get_value().as_ref() == Some(key)
    }

    fn disabled(&self, key: &SharedString) -> bool {
        self.context
            .parts()
            .get("trigger", key)
            .and_then(|trigger| trigger.props::<NavigationMenuTriggerProps>())
            .is_some_and(|props| props.disabled)
    }

    /// Requests a value, which may close the menu.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.request_value(value, how, None, window, cx)
    }

    fn request_value(
        &self,
        value: Option<SharedString>,
        how: Interaction,
        focus_panel: Option<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if value.as_ref().is_some_and(|key| {
            self.context.parts().get("trigger", key).is_none() || self.disabled(key)
        }) {
            return false;
        }
        let options = self.context.options();
        let hover_opened_value = match how.reason {
            NavigationMenuValueChangeReason::TriggerHover => value.clone(),
            _ => None,
        };
        let accepted = self.value.request_with_effect(
            value,
            how,
            |value, details| {
                if let Some(callback) = &options.on_value_change {
                    callback(value, details, window, cx);
                }
            },
            || {
                self.hover_opened_value.replace(hover_opened_value);
                self.pending_focus.replace(focus_panel);
            },
        );
        if accepted {
            self.context.notify(cx);
            self.check_children(window, cx);
        }
        accepted
    }

    /// Requests closing the panel.
    pub fn close(&self, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
        self.set_value(None, how, window, cx)
    }

    /// Focuses a trigger, defaulting to the open trigger or first enabled trigger.
    pub fn focus(&self, key: Option<&str>, window: &mut Window, cx: &mut App) {
        let parts = self.context.parts();
        let key = key
            .map(|key| SharedString::from(key.to_owned()))
            .or_else(|| self.get_value());
        let trigger = key.and_then(|key| parts.get("trigger", &key)).or_else(|| {
            parts
                .all("trigger")
                .into_iter()
                .find(|trigger| !self.disabled(trigger.key()))
        });
        if let Some(trigger) = trigger {
            trigger.focus().focus(window, cx);
        }
    }

    fn focus_panel(&self, key: &str, window: &mut Window, cx: &mut App) {
        if let Some(content) = self.context.parts().get("content", key) {
            let focus = self.panel_links(key, window);
            focus.first().unwrap_or(&content).focus().focus(window, cx);
        }
    }

    fn panel_links(&self, key: &str, window: &Window) -> Vec<Rc<crate::kernel::PartHandle>> {
        let parts = self.context.parts();
        let Some(content) = parts.get("content", key) else {
            return Vec::new();
        };
        let mut links = parts.all("link");
        links.retain(|link| content.focus().contains(link.focus(), window));
        crate::kernel::in_document_order(&mut links);
        links
    }

    fn trigger_key(
        &self,
        part: &Rc<crate::kernel::PartHandle>,
        is_trigger: bool,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let options = self.context.options();
        let (inline_start, inline_end) = if options.rtl {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let (back, forward, open) = match options.orientation {
            NavigationMenuOrientation::Horizontal => (inline_start, inline_end, "down"),
            NavigationMenuOrientation::Vertical => ("up", "down", inline_end),
        };
        let stroke = event.keystroke.key.as_str();
        let key = part.key();
        if stroke == "tab" && is_trigger && self.open(key) {
            self.focus_panel(key, window, cx);
        } else if stroke == open && is_trigger && !self.disabled(key) {
            if !self.open(key) {
                self.request_value(
                    Some(key.clone()),
                    EventDetails {
                        reason: NavigationMenuValueChangeReason::TriggerPress,
                        event: Some(InputEvent::Key(event.clone())),
                        source: crate::kernel::ChangeSource::Keyboard,
                    },
                    Some(key.clone()),
                    window,
                    cx,
                );
            } else {
                self.focus_panel(key, window, cx);
            }
        } else {
            let registry = self.context.parts();
            let mut tabs: Vec<_> = registry
                .all("trigger")
                .into_iter()
                .filter(|item| !self.disabled(item.key()))
                .chain(
                    registry
                        .all("link")
                        .into_iter()
                        .filter(|item| item.key().starts_with("top:")),
                )
                .collect();
            // GPUI can retain a focus node for a display-none child.
            tabs.retain(|tab| {
                tab.focus().is_rendered(window)
                    && tab.bounds().is_some_and(|bounds| !bounds.is_empty())
            });
            crate::kernel::in_document_order(&mut tabs);
            let Some(current) = tabs.iter().position(|item| Rc::ptr_eq(item, part)) else {
                return;
            };
            let index = match stroke {
                "home" => 0,
                "end" => tabs.len() - 1,
                _ if stroke == back => current.saturating_sub(1),
                _ if stroke == forward => (current + 1).min(tabs.len() - 1),
                _ => return,
            };
            tabs[index].focus().focus(window, cx);
        }
        window.prevent_default();
        cx.stop_propagation();
    }
    fn panel_key(
        &self,
        key: &SharedString,
        link: &Rc<crate::kernel::PartHandle>,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let links = self.panel_links(key, window);
        let Some(index) = links.iter().position(|item| Rc::ptr_eq(item, link)) else {
            return;
        };
        let (inline_start, inline_end) = if self.context.options().rtl {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let stroke = event.keystroke.key.as_str();
        let next = match stroke {
            "home" => 0,
            "end" => links.len() - 1,
            "up" => index.saturating_sub(1),
            "down" => (index + 1).min(links.len() - 1),
            _ if stroke == inline_start => index.saturating_sub(1),
            _ if stroke == inline_end => (index + 1).min(links.len() - 1),
            _ => return,
        };
        links[next].focus().focus(window, cx);
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn schedule_hover(
    part: &Rc<crate::kernel::PrimitiveInstance<NavigationMenuApi>>,
    value: Option<SharedString>,
    delay: Duration,
    window: &mut Window,
    cx: &mut App,
) {
    let weak = Rc::downgrade(part);
    let timer = cx.background_executor().timer(delay);
    let task = window.spawn(cx, async move |cx| {
        timer.await;
        let Some(api) = weak.upgrade() else {
            return;
        };
        let _ = cx.update(|window, cx| {
            api.set_value(
                value,
                EventDetails {
                    reason: NavigationMenuValueChangeReason::TriggerHover,
                    event: None,
                    source: crate::kernel::ChangeSource::Mouse,
                },
                window,
                cx,
            );
        });
    });
    part.timer.replace(Some(task));
}

/// Orientation of the navigation list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NavigationMenuOrientation {
    /// Items line up horizontally.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Items line up vertically.
    #[doc(alias = "vertical")]
    Vertical,
}

/// Direction of a panel transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NavigationMenuMotion {
    /// The panel enters from the end of the navigation list.
    #[doc(alias = "from-end")]
    FromEnd,
    /// The panel enters from the start of the navigation list.
    #[doc(alias = "from-start")]
    FromStart,
    /// The panel exits toward the end of the navigation list.
    #[doc(alias = "to-end")]
    ToEnd,
    /// The panel exits toward the start of the navigation list.
    #[doc(alias = "to-start")]
    ToStart,
}

type Part<Props> = PartContext<NavigationMenuApi, Props>;

/// Implementation of the navigation landmark.
#[derive(Debug)]
pub struct NavigationMenuPart;
impl PartSpec for NavigationMenuPart {
    type Primitive = NavigationMenuApi;
    type Props = ();
    type State = NavigationMenuState;
    fn slot() -> SlotDefinition<NavigationMenuApi, (), NavigationMenuState> {
        SlotDefinition::new("root", |_, part: &Part<()>| {
            let value = part.instance.get_value();
            NavigationMenuState {
                open: value.is_some(),
                value,
                orientation: part.instance.context.options().orientation,
                nested: part.instance.internal.borrow().parent.is_some(),
            }
        })
        .role(Role::Navigation)
    }
}
impl RootPart for NavigationMenuPart {
    fn rendered(
        api: &Rc<crate::kernel::PrimitiveInstance<NavigationMenuApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let parent = scope.find::<ContentOwner>().and_then(|owner| {
            let parent = scope.find::<Instance>()?;
            let mut children = parent.children.borrow_mut();
            children.retain(|child| child.strong_count() > 0);
            let child = Rc::downgrade(api);
            if !children.iter().any(|member| member.ptr_eq(&child)) {
                children.push(child);
            }
            Some((Rc::downgrade(&parent), owner.0.clone()))
        });
        api.internal
            .replace(NavigationMenuInternalOptions { parent });
        api.check_children(window, cx);
        let current = api.get_value();
        if let Some(current) = &current {
            api.exiting.borrow_mut().remove(current);
        }
        let previous = api.shown.take();
        if previous != current {
            let triggers = api.trigger_order.borrow();
            let index =
                |key: Option<&SharedString>| triggers.iter().position(|item| Some(item) == key);
            let motion = match (index(previous.as_ref()), index(current.as_ref())) {
                (Some(a), Some(b)) if a < b => Some(NavigationMenuMotion::FromEnd),
                (Some(a), Some(b)) if a > b => Some(NavigationMenuMotion::FromStart),
                _ => None,
            };
            api.motion.set(motion);
        }
        if let Some(previous) = previous.filter(|previous| Some(previous) != current.as_ref()) {
            let motion = current.as_ref().and_then(|_| match api.motion.get() {
                Some(NavigationMenuMotion::FromStart) => Some(NavigationMenuMotion::ToEnd),
                Some(NavigationMenuMotion::FromEnd) => Some(NavigationMenuMotion::ToStart),
                _ => None,
            });
            let timer = cx.background_executor().timer(PANEL_TRANSITION);
            let weak = Rc::downgrade(api);
            let key = previous.clone();
            let remove = window.spawn(cx, async move |cx| {
                timer.await;
                let _ = cx.update(|window, cx| {
                    if let Some(api) = weak.upgrade() {
                        api.exiting.borrow_mut().remove(&key);
                        api.context.notify(cx);
                        let all_gone = api.exiting.borrow().is_empty();
                        if all_gone
                            && api.waiting_for_close.replace(false)
                            && let Some(complete) =
                                api.context.options().on_open_change_complete.clone()
                        {
                            complete(false, window, cx);
                        }
                    }
                });
            });
            let order = api.exit_order.get();
            api.exit_order.set(order.wrapping_add(1));
            api.exiting.borrow_mut().insert(
                previous,
                PanelExit {
                    motion,
                    order,
                    _remove: remove,
                },
            );
        }
        let open = api.is_open();
        let was_open = api.last_open.replace(open);
        if open != was_open {
            let waiting = !open && !api.exiting.borrow().is_empty();
            api.waiting_for_close.set(waiting);
            if !waiting
                && let Some(complete) = api.context.options().on_open_change_complete.clone()
            {
                window.defer(cx, move |window, cx| complete(open, window, cx));
            }
        }
    }
    fn extra(api: &Rc<Instance>) -> Option<AnyElement> {
        let frame = Rc::new(PanelFrame::default());
        api.panels.replace(Rc::downgrade(&frame));
        Some(NavigationPanels(frame).into_any_element())
    }
}

/// An unstyled navigation landmark with expandable panels.
pub type NavigationMenu = Root<NavigationMenuPart>;

impl NavigationMenu {
    /// Creates a navigation menu with options.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: NavigationMenuOptions) -> Self {
        Self::make(options)
    }

    /// Creates a closed navigation menu.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self::make(NavigationMenuOptions::default())
    }
}

#[derive(Debug)]
struct ItemValue(SharedString);
#[derive(Debug)]
struct ContentOwner(SharedString);

/// Implementation of the navigation item.
#[derive(Debug)]
pub struct NavigationMenuItemPart;
impl PartSpec for NavigationMenuItemPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuItemProps;
    type State = NavigationMenuItemState;
    fn provide(part: &Part<NavigationMenuItemProps>) -> Scope {
        part.around
            .clone()
            .with(Rc::new(ItemValue(item_value(part))))
    }
    fn slot() -> SlotDefinition<NavigationMenuApi, NavigationMenuItemProps, NavigationMenuItemState>
    {
        SlotDefinition::new("item", |_, part: &Part<NavigationMenuItemProps>| {
            NavigationMenuItemState {
                open: part.instance.open(&item_value(part)),
            }
        })
        .key(|props| props.value.clone().unwrap_or_default())
        .role(Role::ListItem)
    }
}

/// An item providing the key for a trigger and panel.
pub type NavigationMenuItem = PartElement<NavigationMenuItemPart>;

fn item_value(part: &Part<NavigationMenuItemProps>) -> SharedString {
    part.props
        .value
        .clone()
        .unwrap_or_else(|| format!("item-{}", part.handle.key()).into())
}

fn inherited_key(value: Option<&SharedString>, scope: &Scope) -> SharedString {
    value
        .cloned()
        .or_else(|| scope.find::<ItemValue>().map(|key| key.0.clone()))
        .unwrap_or_default()
}

/// Render state of the navigation list.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuListState {
    /// Whether the menu has an open panel.
    pub open: bool,
    /// List orientation.
    pub orientation: NavigationMenuOrientation,
}

/// Implementation of the list.
#[derive(Debug)]
pub struct NavigationMenuListPart;
impl PartSpec for NavigationMenuListPart {
    type Primitive = NavigationMenuApi;
    type Props = ();
    type State = NavigationMenuListState;
    fn slot() -> SlotDefinition<NavigationMenuApi, (), NavigationMenuListState> {
        SlotDefinition::new("list", |_, part: &Part<()>| NavigationMenuListState {
            open: part.instance.is_open(),
            orientation: part.instance.context.options().orientation,
        })
        .role(Role::List)
    }
}

/// Container of top-level navigation items.
pub type NavigationMenuList = PartElement<NavigationMenuListPart>;

fn watch_focus<Props: 'static>(
    part: &Part<Props>,
    window: &mut Window,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let api = Rc::downgrade(&part.instance);
    let subscription = window.on_focus_out(part.handle.focus(), cx, move |_, window, cx| {
        let api = api.clone();
        window.defer(cx, move |window, cx| {
            let Some(api) = api.upgrade() else {
                return;
            };
            let parts = api.context.parts();
            let stays_inside = ["trigger", "content", "link"].into_iter().any(|slot| {
                parts
                    .all(slot)
                    .iter()
                    .any(|part| part.focus().contains_focused(window, cx))
            });
            if !stays_inside {
                api.close(
                    EventDetails {
                        reason: NavigationMenuValueChangeReason::FocusOut,
                        event: None,
                        source: crate::kernel::ChangeSource::Keyboard,
                    },
                    window,
                    cx,
                );
            }
        });
    });
    crate::kernel::Subscription::new(move || drop(subscription))
}

/// Implementation of the trigger.
#[derive(Debug)]
pub struct NavigationMenuTriggerPart;
impl PartSpec for NavigationMenuTriggerPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuTriggerProps;
    type State = NavigationMenuTriggerState;
    fn key(props: &Self::Props, scope: &Scope) -> SharedString {
        inherited_key(props.value.as_ref(), scope)
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let weak = Rc::downgrade(&part.instance);
        let key = part.handle.key().clone();
        let disabled = part.props.disabled;
        if disabled && part.instance.hover.borrow().as_ref() == Some(&key) {
            part.instance.hover.take();
            part.instance.timer.take();
        }
        div()
            .id(SharedString::from(format!("nav-trigger-hover-{key}")))
            .child(mount.build(window, cx))
            .on_hover(move |hovered, window, cx| {
                let Some(api) = weak.upgrade() else {
                    return;
                };
                if disabled {
                    return;
                }
                let options = api.context.options();
                if *hovered {
                    api.hover.replace(Some(key.clone()));
                    api.timer.take();
                    if options.open_on_hover {
                        if api.is_open() {
                            api.set_value(
                                Some(key.clone()),
                                EventDetails {
                                    reason: NavigationMenuValueChangeReason::TriggerHover,
                                    event: None,
                                    source: crate::kernel::ChangeSource::Mouse,
                                },
                                window,
                                cx,
                            );
                        } else {
                            schedule_hover(&api, Some(key.clone()), options.delay, window, cx);
                        }
                    }
                } else if api.hover.borrow().as_ref() == Some(&key) {
                    api.hover.take();
                    api.timer.take();
                    if options.open_on_hover && api.open(&key) {
                        schedule_hover(&api, None, options.close_delay, window, cx);
                    }
                }
                api.context.notify(cx);
            })
            .into_any_element()
    }

    fn slot()
    -> SlotDefinition<NavigationMenuApi, NavigationMenuTriggerProps, NavigationMenuTriggerState>
    {
        SlotDefinition::new("trigger", |_, part: &Part<NavigationMenuTriggerProps>| {
            NavigationMenuTriggerState {
                open: part.instance.open(part.handle.key()),
                disabled: part.props.disabled,
            }
        })
        .role(Role::Button)
        .focusable(|_, part| {
            if part.props.disabled {
                PartFocus::No
            } else {
                PartFocus::Tab
            }
        })
        .attrs(|_, part| Attrs {
            expanded: Some(part.instance.open(part.handle.key())),
            disabled: part.props.disabled,
            ..Attrs::default()
        })
        .bind_native(watch_focus)
        .on_key_down(|part, event, window, cx| {
            if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                if !part.props.disabled && !window.default_prevented() && !event.is_held {
                    window.prevent_default();
                    Self::activate(
                        part,
                        Some(InputEvent::Key(event.clone())),
                        crate::kernel::ChangeSource::Keyboard,
                        window,
                        cx,
                    );
                }
                return;
            }
            part.instance
                .trigger_key(&part.handle, true, event, window, cx)
        })
        .press(|part, press, window, cx| {
            if part.props.disabled
                || matches!(press.event, Some(gpui::ClickEvent::Keyboard(click))
                    if click.button == gpui::KeyboardButton::Enter)
            {
                return;
            }
            Self::activate(
                part,
                press.event.cloned().map(InputEvent::Click),
                press.source,
                window,
                cx,
            );
        })
    }
}

impl NavigationMenuTriggerPart {
    fn activate(
        part: &Part<NavigationMenuTriggerProps>,
        event: Option<InputEvent>,
        source: crate::kernel::ChangeSource,
        window: &mut Window,
        cx: &mut App,
    ) {
        part.instance.timer.take();
        let key = part.handle.key();
        let pointer = matches!(
            source,
            crate::kernel::ChangeSource::Mouse | crate::kernel::ChangeSource::Touch
        );
        if pointer
            && part.instance.open(key)
            && part.instance.hover_opened_value.borrow().as_ref() == Some(key)
        {
            part.instance.hover_opened_value.take();
            part.handle.focus().focus(window, cx);
            return;
        }
        let value = (!part.instance.open(key)).then(|| key.clone());
        part.instance.set_value(
            value,
            EventDetails {
                reason: NavigationMenuValueChangeReason::TriggerPress,
                event,
                source,
            },
            window,
            cx,
        );
    }
}

/// Opens the enclosing item's panel.
pub type NavigationMenuTrigger = PartElement<NavigationMenuTriggerPart>;

/// Implementation of the navigation link.
#[derive(Debug)]
pub struct NavigationMenuLinkPart;
impl PartSpec for NavigationMenuLinkPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuLinkProps;
    type State = NavigationMenuLinkState;
    fn key(_: &Self::Props, scope: &Scope) -> SharedString {
        if scope.find::<ContentOwner>().is_some() {
            return SharedString::default();
        }
        scope
            .find::<ItemValue>()
            .map_or_else(SharedString::default, |item| {
                format!("top:{}", item.0).into()
            })
    }
    fn slot() -> SlotDefinition<NavigationMenuApi, NavigationMenuLinkProps, NavigationMenuLinkState>
    {
        SlotDefinition::new("link", |_, part: &Part<NavigationMenuLinkProps>| {
            NavigationMenuLinkState {
                current: part.props.current,
            }
        })
        .focusable(|_, part| {
            if active_link(part) {
                PartFocus::Tab
            } else {
                PartFocus::No
            }
        })
        .attrs(|_, part| Attrs {
            role: active_link(part).then_some(Role::Link),
            current: (active_link(part) && part.props.current)
                .then_some(gpui::accesskit::AriaCurrent::Page),
            ..Attrs::default()
        })
        .bind_native(watch_focus)
        .capture_key_down(|part, event, window, cx| {
            if event.keystroke.key == "space" && part.handle.focus().is_focused(window) {
                window.prevent_default();
                cx.stop_propagation();
            }
        })
        .on_key_down(|part, event, window, cx| {
            if !active_link(part) {
                return;
            }
            if let Some(owner) = part.around.find::<ContentOwner>() {
                part.instance
                    .panel_key(&owner.0, &part.handle, event, window, cx);
            } else {
                part.instance
                    .trigger_key(&part.handle, false, event, window, cx);
            }
        })
        .press(|part, press, window, cx| {
            if !active_link(part) {
                return;
            }
            let modified = press.event.is_some_and(|event| {
                event.modifiers().modified() || matches!(event, gpui::ClickEvent::Mouse(mouse) if mouse.up.button == gpui::MouseButton::Middle)
            });
            if !modified
                && part
                    .props
                    .close_on_select
                    .unwrap_or(part.instance.context.options().close_on_select)
            {
                let api = Rc::downgrade(&part.instance);
                let how = EventDetails {
                        reason: NavigationMenuValueChangeReason::LinkPress,
                        event: press.event.cloned().map(InputEvent::Click),
                        source: press.source,
                };
                window.defer(cx, move |window, cx| {
                    let mut current = api.upgrade();
                    while let Some(api) = current {
                        if api.is_destroyed() {
                            break;
                        }
                        api.close(how.clone(), window, cx);
                        current = api.internal.borrow().parent.as_ref().and_then(|(parent, _)| parent.upgrade());
                    }
                });
            }
        })
    }
}

fn active_link(part: &Part<NavigationMenuLinkProps>) -> bool {
    part.around
        .find::<ContentOwner>()
        .is_none_or(|owner| part.instance.open(&owner.0))
}

/// An app-owned navigation link.
pub type NavigationMenuLink = PartElement<NavigationMenuLinkPart>;

/// Link icon properties.
pub type NavigationMenuLinkIconProps = crate::lists::ItemIconProps;
/// Link icon render state.
pub type NavigationMenuLinkIconState = crate::lists::ItemIconState;

/// Implementation of the link icon slot.
#[derive(Debug)]
pub struct NavigationMenuLinkIconPart;
impl PartSpec for NavigationMenuLinkIconPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuLinkIconProps;
    type State = NavigationMenuLinkIconState;
    fn slot()
    -> SlotDefinition<NavigationMenuApi, NavigationMenuLinkIconProps, NavigationMenuLinkIconState>
    {
        crate::lists::icons::item("link-icon")
    }
}
/// An app-supplied icon in a navigation link.
pub type NavigationMenuLinkIcon = PartElement<NavigationMenuLinkIconPart>;

/// Render state of the navigation indicator.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuIndicatorState {
    /// Whether the menu has an open panel.
    pub open: bool,
    /// List orientation.
    pub orientation: NavigationMenuOrientation,
    /// Measured bounds of the target trigger in the window.
    pub bounds: Option<Bounds<Pixels>>,
}

/// Implementation of the indicator.
#[derive(Debug)]
pub struct NavigationMenuIndicatorPart;
impl PartSpec for NavigationMenuIndicatorPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuIndicatorProps;
    type State = NavigationMenuIndicatorState;
    fn slot()
    -> SlotDefinition<NavigationMenuApi, NavigationMenuIndicatorProps, NavigationMenuIndicatorState>
    {
        SlotDefinition::new(
            "indicator",
            |_, part: &Part<NavigationMenuIndicatorProps>| {
                let api = &part.instance;
                let value = part
                    .props
                    .follow_hover
                    .then(|| api.hover.borrow().clone())
                    .flatten()
                    .or_else(|| api.get_value());
                NavigationMenuIndicatorState {
                    open: api.is_open(),
                    orientation: api.context.options().orientation,
                    bounds: value
                        .and_then(|key| api.context.parts().get("trigger", &key))
                        .and_then(|trigger| trigger.bounds()),
                }
            },
        )
    }
}
/// An app-styled navigation indicator.
pub type NavigationMenuIndicator = PartElement<NavigationMenuIndicatorPart>;

/// Panel placement and identity.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuContentProps {
    /// Overrides the enclosing item's value.
    pub value: Option<SharedString>,
    /// Keeps closed content mounted and hidden.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Retain descendants while hidden for application search.
    #[doc(alias = "hiddenUntilFound")]
    pub hidden_until_found: bool,
    /// Preferred side.
    pub side: Option<Side>,
    /// Alignment along the trigger.
    pub align: Option<Align>,
    /// Main-axis gap.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Cross-axis shift.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Margin against the viewport boundary.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Margin on each side of an arrow.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Overrides the trigger anchor.
    pub anchor: Option<Anchor>,
}

/// Panel render state.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuContentState {
    /// Whether the panel is open.
    pub open: bool,
    /// Direction from which a switched panel entered.
    pub motion: Option<NavigationMenuMotion>,
    /// Orientation of the associated list.
    pub orientation: NavigationMenuOrientation,
}

/// Implementation of the content slot.
#[derive(Debug)]
pub struct NavigationMenuContentPart;
impl PartSpec for NavigationMenuContentPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuContentProps;
    type State = NavigationMenuContentState;

    fn key(props: &Self::Props, scope: &Scope) -> SharedString {
        inherited_key(props.value.as_ref(), scope)
    }

    fn provide(part: &Part<NavigationMenuContentProps>) -> Scope {
        part.around
            .clone()
            .with(Rc::new(ContentOwner(part.handle.key().clone())))
    }

    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let part = mount.context();
        let api = &part.instance;
        let key = part.handle.key().clone();
        if !api.open(&key) {
            let exiting = api.exiting.borrow().contains_key(&key);
            let frame = api.panels.borrow().upgrade();
            if exiting && let Some(frame) = frame {
                frame.exits.borrow_mut().push(mount);
                return Empty.into_any_element();
            }
            if part.props.keep_mounted || part.props.hidden_until_found {
                return mount.hidden();
            }
            return mount.build(window, cx);
        }
        if api.pending_focus.borrow().as_ref() == Some(&key) {
            api.pending_focus.take();
            let weak = Rc::downgrade(api);
            let key = key.clone();
            window.defer(cx, move |window, cx| {
                if let Some(api) = weak.upgrade()
                    && api.open(&key)
                    && api
                        .context
                        .parts()
                        .get("trigger", &key)
                        .is_some_and(|trigger| trigger.focus().is_focused(window))
                {
                    api.focus_panel(&key, window, cx);
                }
            });
        }
        let frame = api.panels.borrow().upgrade();
        if let Some(frame) = frame {
            frame.content.replace(Some(mount));
            Empty.into_any_element()
        } else {
            render_panel(mount, None, Vec::new(), window, cx)
        }
    }

    fn slot()
    -> SlotDefinition<NavigationMenuApi, NavigationMenuContentProps, NavigationMenuContentState>
    {
        SlotDefinition::new("content", |_, part: &Part<NavigationMenuContentProps>| {
            NavigationMenuContentState {
                open: part.instance.open(part.handle.key()),
                motion: if part.instance.open(part.handle.key()) {
                    part.instance.motion.get()
                } else {
                    part.instance
                        .exiting
                        .borrow()
                        .get(part.handle.key())
                        .and_then(|exit| exit.motion)
                },
                orientation: part.instance.context.options().orientation,
            }
        })
        .attrs(|_, part| Attrs {
            role: part.instance.open(part.handle.key()).then_some(Role::Group),
            ..Attrs::default()
        })
        .focusable(|_, part| {
            if part.instance.open(part.handle.key()) {
                PartFocus::Programmatic
            } else {
                PartFocus::No
            }
        })
        .present(|_, part| {
            part.instance.open(part.handle.key())
                || part
                    .instance
                    .exiting
                    .borrow()
                    .contains_key(part.handle.key())
        })
        .bind_native(watch_focus)
    }
}

/// Content associated with one navigation item.
pub type NavigationMenuContent = PartElement<NavigationMenuContentPart>;

// The root's last child owns these mounts for just this frame. Content and
// viewport can be declared in either order, and nested roots get their own.
#[derive(Default, Debug)]
struct PanelFrame {
    content: RefCell<Option<Mount<NavigationMenuContentPart>>>,
    exits: RefCell<Vec<Mount<NavigationMenuContentPart>>>,
    viewport: RefCell<Option<Mount<NavigationMenuViewportPart>>>,
}

#[derive(IntoElement)]
struct NavigationPanels(Rc<PanelFrame>);

impl RenderOnce for NavigationPanels {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut exits = self.0.exits.take();
        let active = self.0.content.take();
        if let Some(viewport) = self.0.viewport.take() {
            exits.sort_unstable_by_key(|mount| {
                let part = mount.context();
                part.instance
                    .exiting
                    .borrow()
                    .get(part.handle.key())
                    .map_or(0, |exit| exit.order)
            });
            if let Some(content) = active.or_else(|| exits.pop()) {
                return render_panel(content, Some(viewport), exits, window, cx);
            }
            return viewport.hidden();
        }
        div()
            .children(
                exits
                    .into_iter()
                    .chain(active)
                    .map(|panel| render_panel(panel, None, Vec::new(), window, cx)),
            )
            .into_any_element()
    }
}

fn render_panel(
    mount: Mount<NavigationMenuContentPart>,
    viewport: Option<Mount<NavigationMenuViewportPart>>,
    exits: Vec<Mount<NavigationMenuContentPart>>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let part = mount.context();
    let api = &part.instance;
    let key = part.handle.key().clone();
    let open = api.open(&key);
    if open {
        api.shown.replace(Some(key.clone()));
        let mut triggers = api.context.parts().all("trigger");
        crate::kernel::in_document_order(&mut triggers);
        api.trigger_order.replace(
            triggers
                .into_iter()
                .map(|trigger| trigger.key().clone())
                .collect(),
        );
    }
    let placement = |props: &NavigationMenuContentProps| PositionProps {
        anchor: props.anchor.clone(),
        side: props.side,
        align: props.align,
        side_offset: props.side_offset,
        align_offset: props.align_offset,
        arrow_padding: props.arrow_padding,
        collision_padding: props.collision_padding,
    };
    let positioning = placement(&part.props);
    let viewport_positioning = viewport
        .as_ref()
        .map(|mount| mount.context().props.position())
        .unwrap_or_default();
    let side = match api.context.options().orientation {
        NavigationMenuOrientation::Horizontal => Side::Bottom,
        NavigationMenuOrientation::Vertical => Side::End,
    };
    let options = positioning.options(viewport_positioning.options(PositionOptions {
        side,
        align: Align::Start,
        side_offset: px(4.0),
        ..Default::default()
    }));
    let anchor = positioning
        .anchor
        .or(viewport_positioning.anchor)
        .or_else(|| {
            api.context
                .parts()
                .get("trigger", &key)
                .map(Anchor::Element)
        });
    let weak = Rc::downgrade(api);
    let dismiss = weak.clone();
    let contains = weak.clone();
    let hovered = weak.clone();
    let content = if open {
        mount.build(window, cx)
    } else {
        render_exit(mount, window, cx)
    };
    let exits = exits
        .into_iter()
        .map(|mount| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .child(render_exit(mount, window, cx))
        })
        .collect::<Vec<_>>();
    let content = if let Some(viewport) = viewport {
        viewport
            .child(div().relative().children(exits).child(content))
            .build(window, cx)
    } else {
        div()
            .relative()
            .children(exits)
            .child(content)
            .into_any_element()
    };
    let layer = if !open {
        content
    } else {
        bind_popup_layer(
            "navigation-menu-layer",
            div()
                .id(SharedString::from(format!("nav-content-hover-{key}")))
                .child(content)
                .on_hover(move |inside, window, cx| {
                    if let Some(api) = hovered.upgrade() {
                        api.timer.take();
                        let options = api.context.options();
                        if !inside && options.open_on_hover && api.hover.borrow().is_none() {
                            schedule_hover(&api, None, options.close_delay, window, cx);
                        }
                    }
                }),
            Some(Rc::new(move |point, _, _| {
                contains.upgrade().is_some_and(|api| {
                    api.context.parts().all("trigger").iter().any(|trigger| {
                        trigger
                            .bounds()
                            .is_some_and(|bounds| bounds.contains(&point))
                    })
                })
            })),
            false,
            false,
            false,
            move |reason, event, window, cx| {
                let Some(api) = dismiss.upgrade() else {
                    return;
                };
                let reason = match reason {
                    LayerDismissReason::EscapeKey => NavigationMenuValueChangeReason::EscapeKey,
                    LayerDismissReason::OutsidePress => {
                        NavigationMenuValueChangeReason::OutsidePress
                    }
                    LayerDismissReason::WindowBlur => NavigationMenuValueChangeReason::FocusOut,
                };
                let source = event.as_ref().map_or(
                    crate::kernel::ChangeSource::Programmatic,
                    InputEvent::source,
                );
                if api.close(
                    EventDetails {
                        reason,
                        event,
                        source,
                    },
                    window,
                    cx,
                ) && reason == NavigationMenuValueChangeReason::EscapeKey
                {
                    api.focus(Some(&key), window, cx);
                }
            },
        )
    };
    deferred(PlacedPanel {
        anchor,
        options,
        layer,
    })
    .into_any_element()
}

fn render_exit(
    mount: Mount<NavigationMenuContentPart>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = mount.context().handle.key().clone();
    let id = SharedString::from(format!("navigation-exit-{key}"));
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .child(mount.build(window, cx))
        .child(div().absolute().inset_0().occlude())
        .with_animation(
            ElementId::Name(SharedString::from(format!("navigation-exit-{key}"))),
            Animation::new(PANEL_TRANSITION),
            |panel, progress| panel.opacity(1. - progress),
        )
        .into_any_element()
}

struct PlacedPanel {
    anchor: Option<Anchor>,
    options: PositionOptions,
    layer: AnyElement,
}

impl Element for PlacedPanel {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            position: gpui::Position::Absolute,
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let measured = self.layer.layout_as_root(
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        );
        let anchor = self
            .anchor
            .as_ref()
            .and_then(Anchor::rect)
            .unwrap_or(bounds);
        let viewport = Bounds::new(Point::default(), window.viewport_size());
        let placement = compute_placement(anchor, measured, viewport, &self.options);
        self.layer
            .prepaint_at(snap_origin(placement.origin, window), window, cx);
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.layer.paint(window, cx);
    }
}

/// Placement defaults supplied by a viewport.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuViewportProps {
    /// Preferred side.
    pub side: Option<Side>,
    /// Alignment along the trigger.
    pub align: Option<Align>,
    /// Main-axis gap.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Cross-axis shift.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Margin against the viewport.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Margin for an arrow.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Overrides the active trigger anchor.
    pub anchor: Option<Anchor>,
}
impl NavigationMenuViewportProps {
    fn position(&self) -> PositionProps {
        PositionProps {
            side: self.side,
            align: self.align,
            side_offset: self.side_offset,
            align_offset: self.align_offset,
            collision_padding: self.collision_padding,
            arrow_padding: self.arrow_padding,
            anchor: self.anchor.clone(),
        }
    }
}

/// Viewport render state.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuViewportState {
    /// Whether a panel is open.
    pub open: bool,
    /// List orientation.
    pub orientation: NavigationMenuOrientation,
}

/// Implements the viewport slot.
#[derive(Debug)]
pub struct NavigationMenuViewportPart;
impl PartSpec for NavigationMenuViewportPart {
    type Primitive = NavigationMenuApi;
    type Props = NavigationMenuViewportProps;
    type State = NavigationMenuViewportState;
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        let frame = mount.context().instance.panels.borrow().upgrade();
        if let Some(frame) = frame {
            frame.viewport.replace(Some(mount));
            Empty.into_any_element()
        } else {
            mount.build(window, cx)
        }
    }

    fn slot()
    -> SlotDefinition<NavigationMenuApi, NavigationMenuViewportProps, NavigationMenuViewportState>
    {
        SlotDefinition::new("viewport", |_, part: &Part<NavigationMenuViewportProps>| {
            NavigationMenuViewportState {
                open: part.instance.is_open(),
                orientation: part.instance.context.options().orientation,
            }
        })
    }
}

/// The viewport supplying placement defaults for the panels.
pub type NavigationMenuViewport = PartElement<NavigationMenuViewportPart>;

/// External handle to a mounted navigation menu.
#[derive(Clone, Debug, Default)]
pub struct NavigationMenuController(Controller<NavigationMenuApi>);

/// Creates an external navigation menu controller.
#[must_use]
#[doc(alias = "createNavigationMenuController")]
pub fn create_navigation_menu_controller() -> NavigationMenuController {
    NavigationMenuController(create_controller())
}

impl NavigationMenuController {
    /// Reads the open value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.0.instance().and_then(|api| api.get_value())
    }
    /// Whether a panel is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.get_value().is_some()
    }
    /// Requests closing the current panel.
    pub fn close(
        &self,
        options: NavigationMenuChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_value(None, options, window, cx)
    }
    /// Moves focus to a trigger.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(value, window, cx);
        }
    }
    /// Requests changing the open value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        options: NavigationMenuChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let source = ChangeOptions {
            reason: None::<ChangeReason>,
            event: options.event.clone(),
        }
        .resolve(ChangeReason::Imperative)
        .source;
        self.0.instance().is_some_and(|api| {
            api.set_value(
                value,
                EventDetails {
                    reason: options
                        .reason
                        .unwrap_or(NavigationMenuValueChangeReason::Imperative),
                    event: options.event,
                    source,
                },
                window,
                cx,
            )
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "navigation_menu")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    struct Example(NavigationMenuOptions, Option<Rc<dyn Fn()>>);

    impl From<NavigationMenuOptions> for Example {
        fn from(options: NavigationMenuOptions) -> Self {
            Self(options, None)
        }
    }

    impl gpui::Render for Example {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            NavigationMenu::with_options(self.0.clone()).child(
                NavigationMenuList::with_props(()).flex().children(
                    [
                        ("products", "Products"),
                        ("docs", "Docs"),
                        ("disabled", "Disabled"),
                    ]
                    .map(|(value, label)| {
                        let on_link = self.1.clone();
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some(value.into()),
                    })
                    .child(
                        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps {
                            disabled: value == "disabled", ..Default::default()
                        })
                            .aria_label(label)
                            .child(label),
                    )
                    .child(
                        NavigationMenuContent::with_props(NavigationMenuContentProps::default())
                            .w(px(150.))
                            .h(px(60.))
                                    .flex()
                                    .flex_col()
                            .child(
                                NavigationMenuLink::with_props(NavigationMenuLinkProps {
                                    current: value == "docs", ..Default::default()
                                })
                                    .aria_label("Read more")
                                            .render(move |mut props, state, _, _| {
                                                let attrs = props.attrs_mut();
                                                let current = state.current && attrs.role == Some(Role::Link);
                                                assert_eq!(attrs.current, current.then_some(gpui::accesskit::AriaCurrent::Page));
                                                props.apply(div().id("app-read-more").on_click(move |event, _, _| {
                                                    if !event.modifiers().modified() && let Some(on_link) = &on_link {
                                                        on_link();
                                                    }
                                                }))
                                            })
                                    .child("Read more"),
                                    )
                                    .child(
                                        NavigationMenuLink::with_props(NavigationMenuLinkProps::default())
                                            .aria_label("API reference")
                                            .child("API reference"),
                            ),
                    )
                    }),
                ),
            )
        }
    }

    #[gpui::test]
    fn search_reveals_a_retained_navigation_panel_without_bypassing_veto(cx: &mut TestAppContext) {
        struct SearchMenu(NavigationMenuOptions, NavigationMenuContentProps);
        impl gpui::Render for SearchMenu {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                NavigationMenu::with_options(self.0.clone()).child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("docs".into()),
                    })
                    .child(NavigationMenuTrigger::with_props(Default::default()).child("Docs"))
                    .child(
                        NavigationMenuContent::with_props(self.1.clone()).child(
                            NavigationMenuLink::with_props(Default::default()).child("Read"),
                        ),
                    ),
                )
            }
        }
        let controller = create_navigation_menu_controller();
        let attempts = Rc::new(Cell::new(0));
        let calls = attempts.clone();
        let (example, cx) = cx.add_window_view(|_, _| {
            SearchMenu(
                NavigationMenuOptions {
                    open_on_hover: false,
                    controller: Some(controller.clone()),
                    on_value_change: Some(Rc::new(move |_, details, _, _| {
                        assert_eq!(details.reason, NavigationMenuValueChangeReason::FindInPage);
                        if calls.replace(calls.get() + 1) == 0 {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                },
                NavigationMenuContentProps::default(),
            )
        });
        crate::testing::settle(cx);
        let api = controller.0.instance().unwrap();
        assert!(api.context.parts().first("link").is_none());
        for (keep, findable) in [
            (true, false),
            (false, false),
            (false, true),
            (false, false),
            (false, true),
        ] {
            example.update(cx, |example, cx| {
                example.1.keep_mounted = keep;
                example.1.hidden_until_found = findable;
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(
                api.context.parts().first("link").is_some(),
                keep || findable
            );
            assert!(!api.is_open());
        }
        for accept in [false, true] {
            cx.update(|window, cx| {
                assert_eq!(
                    controller.set_value(
                        Some("docs".into()),
                        NavigationMenuChangeOptions {
                            reason: Some(NavigationMenuValueChangeReason::FindInPage),
                            event: None
                        },
                        window,
                        cx
                    ),
                    accept
                )
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value().is_some(), accept);
        }
        assert_eq!(attempts.get(), 2);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn reentrant_hover_replaces_keyboard_opening_intent(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let nested = controller.clone();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                controller: Some(controller.clone()),
                open_on_hover: false,
                on_value_change: Some(Rc::new(move |value, details, window, cx| {
                    if value.as_deref() == Some("products")
                        && details.reason == NavigationMenuValueChangeReason::TriggerPress
                    {
                        assert!(nested.set_value(
                            Some("docs".into()),
                            NavigationMenuChangeOptions {
                                reason: Some(NavigationMenuValueChangeReason::TriggerHover),
                                event: None,
                            },
                            window,
                            cx,
                        ));
                    }
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("products"), window, cx));
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some("docs".into()));
        let docs = cx
            .debug_bounds("navigation-menu-trigger-docs")
            .unwrap()
            .center();
        cx.simulate_click(docs, gpui::Modifiers::default());
        assert_eq!(controller.get_value(), Some("docs".into()));

        cx.update(|window, cx| {
            controller.focus(Some("products"), window, cx);
            assert!(controller.set_value(Some("products".into()), Default::default(), window, cx));
        });
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            let trigger = api.context.parts().get("trigger", "products").unwrap();
            assert!(trigger.focus().is_focused(window));
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn a_controlled_override_does_not_inherit_another_panels_hover(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (example, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                value: Some(None),
                controller: Some(controller.clone()),
                open_on_hover: false,
                on_value_change: Some({
                    let requests = requests.clone();
                    Rc::new(move |value, details, _, _| {
                        requests.borrow_mut().push((value.clone(), details.reason));
                    })
                }),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(controller.set_value(
                Some("products".into()),
                NavigationMenuChangeOptions {
                    reason: Some(NavigationMenuValueChangeReason::TriggerHover),
                    event: None,
                },
                window,
                cx,
            ));
        });
        assert_eq!(controller.get_value(), None);
        example.update(cx, |example, cx| {
            example.0.value = Some(Some("docs".into()));
            cx.notify();
        });
        crate::testing::settle(cx);
        let docs = cx
            .debug_bounds("navigation-menu-trigger-docs")
            .unwrap()
            .center();
        cx.simulate_click(docs, gpui::Modifiers::default());
        assert_eq!(controller.get_value(), Some("docs".into()));
        assert_eq!(
            *requests.borrow(),
            [
                (
                    Some("products".into()),
                    NavigationMenuValueChangeReason::TriggerHover,
                ),
                (None, NavigationMenuValueChangeReason::TriggerPress),
            ]
        );
    }

    #[gpui::test]
    fn synchronous_keyboard_echo_preserves_focus_intent(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, cx| {
            let owner = cx.weak_entity();
            Example::from(NavigationMenuOptions {
                value: Some(None),
                controller: Some(controller.clone()),
                on_value_change: Some(Rc::new(move |value, _, _, cx| {
                    owner
                        .update(cx, |view: &mut Example, _| {
                            view.0.value = Some(value.clone());
                            let api = view.0.controller.as_ref().unwrap().0.instance().unwrap();
                            api.set_options(view.0.clone());
                        })
                        .unwrap();
                })),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("products"), window, cx));
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        let api = controller.0.instance().unwrap();
        assert_eq!(api.get_value().as_deref(), Some("products"));
        cx.update(|window, _| {
            assert!(
                api.panel_links("products", window)[0]
                    .focus()
                    .is_focused(window)
            )
        });
    }

    #[gpui::test]
    fn controlled_keyboard_entry_keeps_the_original_focus_intent(cx: &mut TestAppContext) {
        for focus_left in [false, true] {
            let controller = create_navigation_menu_controller();
            let requested = Rc::new(RefCell::new(None));
            let (example, cx) = cx.add_window_view(|_, _| {
                Example::from(NavigationMenuOptions {
                    value: Some(None),
                    controller: Some(controller.clone()),
                    on_value_change: Some({
                        let requested = requested.clone();
                        Rc::new(move |value, _, _, _| {
                            requested.replace(value.clone());
                        })
                    }),
                    ..Default::default()
                })
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| controller.focus(Some("products"), window, cx));
            cx.simulate_keystrokes("down");
            assert_eq!(*requested.borrow(), Some("products".into()));
            assert_eq!(controller.get_value(), None);
            let outside = cx.update(|window, cx| {
                let outside = cx.focus_handle();
                if focus_left {
                    outside.focus(window, cx);
                }
                outside
            });
            example.update(cx, |example, cx| {
                example.0.value = Some(requested.take());
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(controller.get_value(), Some("products".into()));
            cx.update(|window, cx| {
                let api = controller.0.instance().unwrap();
                let link = api
                    .panel_links("products", window)
                    .into_iter()
                    .next()
                    .unwrap();
                assert_eq!(link.focus().is_focused(window), !focus_left);
                assert_eq!(outside.is_focused(window), focus_left);
                assert!(window.focused(cx).is_some());
            });
        }
    }

    #[gpui::test]
    fn native_navigation_arrows_skip_disabled_triggers_and_stop_at_edges(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                controller: Some(controller.clone()),
                rtl: true,
                open_on_hover: false,
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("products"), window, cx));
        cx.simulate_keystrokes("right up");
        assert_eq!(controller.get_value(), None);
        cx.simulate_keystrokes("left left down");
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some("docs".into()));
        cx.simulate_keystrokes("up alt-left shift-left end");
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            let links = api.panel_links("docs", window);
            assert!(links.last().unwrap().focus().is_focused(window));
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(controller.get_value(), None);
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            let trigger = api.context.parts().get("trigger", "docs").unwrap();
            assert!(trigger.focus().is_focused(window));
        });
    }

    #[gpui::test]
    fn navigation_skips_hidden_links_and_leaves_editing_keys_with_the_field(
        cx: &mut TestAppContext,
    ) {
        struct Bar(NavigationMenuController, gpui::FocusHandle);

        impl gpui::Render for Bar {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let section = |name: &'static str| {
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some(name.into()),
                    })
                    .child(NavigationMenuTrigger::with_props(Default::default()).child(name))
                    .child(
                        NavigationMenuContent::with_props(Default::default())
                            .child(NavigationMenuLink::with_props(Default::default()).child("Docs"))
                            .children([Role::CheckBox, Role::Button].map(|role| {
                                NavigationMenuLink::with_props(Default::default()).render(
                                    move |mut props, _, _, _| {
                                        props.attrs_mut().role = Some(role);
                                        props.apply(div().child("Pick"))
                                    },
                                )
                            }))
                            .child(
                                div()
                                    .id("search")
                                    .track_focus(&self.1)
                                    .role(Role::TextInput)
                                    .child("Search"),
                            )
                            .child(
                                NavigationMenuLink::with_props(Default::default()).child("Team"),
                            ),
                    )
                };
                NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.0.clone()),
                    open_on_hover: false,
                    ..Default::default()
                })
                .child(
                    NavigationMenuList::with_props(())
                        .flex()
                        .child(section("Learn"))
                        .child(
                            NavigationMenuItem::with_props(NavigationMenuItemProps {
                                value: Some("blog".into()),
                            })
                            .child(
                                NavigationMenuLink::with_props(Default::default())
                                    .hidden()
                                    .child("Blog"),
                            ),
                        )
                        .child(section("About")),
                )
            }
        }
        let controller = create_navigation_menu_controller();
        let (view, cx) =
            cx.add_window_view(|_, cx| Bar(controller.clone(), cx.focus_handle().tab_stop(true)));
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("Learn"), window, cx));
        cx.simulate_keystrokes("right down");
        crate::testing::settle(cx);
        assert_eq!(controller.get_value().as_deref(), Some("About"));
        let links = cx.update(|window, _| {
            controller
                .0
                .instance()
                .unwrap()
                .panel_links("About", window)
        });
        assert_eq!(links.len(), 4);
        for index in [1, 2] {
            for (stroke, destination) in [
                ("down", index + 1),
                ("right", index + 1),
                ("up", index - 1),
                ("left", index - 1),
                ("home", 0),
                ("end", 3),
            ] {
                cx.update(|window, cx| links[index].focus().focus(window, cx));
                cx.simulate_keystrokes(stroke);
                cx.update(|window, _| {
                    assert!(
                        links[destination].focus().is_focused(window),
                        "{stroke} from {index}"
                    )
                });
            }
        }
        view.update_in(cx, |bar, window, cx| bar.1.focus(window, cx));
        cx.simulate_keystrokes("home right left end up down");
        view.update_in(cx, |bar, window, _| assert!(bar.1.is_focused(window)));
    }

    #[gpui::test]
    fn navigation_trigger_activates_on_enter_down_and_space_up(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let options = NavigationMenuOptions {
            controller: Some(controller.clone()),
            open_on_hover: false,
            on_value_change: Some(Rc::new({
                let proposals = proposals.clone();
                move |value, details, _, _| {
                    proposals
                        .borrow_mut()
                        .push((value.clone(), details.interaction.reason));
                }
            })),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| Example::from(options));
        crate::testing::settle(cx);

        #[cfg(debug_assertions)]
        {
            cx.simulate_accessibility_activation();
            crate::testing::settle(cx);
            cx.update(|window, _| {
                let tree: serde_json::Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
                    node["aria"]["role"] == "Button" && node["aria"]["label"] == "Products"
                }));
            });
        }

        cx.update(|window, cx| controller.focus(Some("products"), window, cx));
        crate::testing::settle(cx);
        cx.update(|window, _| {
            assert!(
                controller
                    .0
                    .instance()
                    .unwrap()
                    .context
                    .parts()
                    .get("trigger", "products")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        let enter = gpui::Keystroke::parse("enter").unwrap();
        cx.simulate_keystrokes("enter");
        crate::testing::settle(cx);
        assert_eq!(
            &*proposals.borrow(),
            &[(
                Some("products".into()),
                NavigationMenuValueChangeReason::TriggerPress
            )],
        );
        assert_eq!(controller.get_value().as_deref(), Some("products"));
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: enter.clone(),
            is_held: true,
            prefer_character_input: false,
        });
        assert_eq!(controller.get_value().as_deref(), Some("products"));
        cx.simulate_event(gpui::KeyUpEvent { keystroke: enter });
        assert_eq!(controller.get_value().as_deref(), Some("products"));

        let space = gpui::Keystroke::parse("space").unwrap();
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: space.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        assert_eq!(controller.get_value().as_deref(), Some("products"));
        cx.simulate_event(gpui::KeyUpEvent { keystroke: space });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), None);
    }

    #[gpui::test]
    fn native_navigation_direct_link_is_an_action_without_a_panel_value(cx: &mut TestAppContext) {
        struct DirectLink {
            controller: NavigationMenuController,
            visits: Rc<Cell<usize>>,
            panel: Option<SharedString>,
        }
        impl gpui::Render for DirectLink {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let visits = self.visits.clone();
                NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.controller.clone()),
                    value: Some(self.panel.clone()),
                    open_on_hover: false,
                    ..Default::default()
                })
                .child(
                    NavigationMenuList::with_props(())
                        .flex()
                        .child(
                            NavigationMenuItem::with_props(NavigationMenuItemProps {
                                value: Some("learn".into()),
                            })
                            .child(
                                NavigationMenuTrigger::with_props(Default::default())
                                    .child("Learn"),
                            )
                            .child(
                                NavigationMenuContent::with_props(Default::default()).child(
                                    NavigationMenuLink::with_props(Default::default())
                                        .child("Guide"),
                                ),
                            ),
                        )
                        .child(
                            NavigationMenuItem::with_props(NavigationMenuItemProps {
                                value: Some("pricing".into()),
                            })
                            .child(
                                NavigationMenuLink::with_props(Default::default())
                                    .aria_label("Pricing")
                                    .on_click(move |_, _, _| visits.set(visits.get() + 1))
                                    .child("Pricing"),
                            ),
                        ),
                )
            }
        }
        let controller = create_navigation_menu_controller();
        let visits = Rc::new(Cell::new(0));
        let (example, cx) = cx.add_window_view(|_, _| DirectLink {
            controller: controller.clone(),
            visits: visits.clone(),
            panel: Some("learn".into()),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(!controller.set_value(Some("pricing".into()), Default::default(), window, cx));
            controller.focus(Some("learn"), window, cx);
        });
        cx.simulate_keystrokes("right");
        assert_eq!(controller.get_value(), Some("learn".into()));
        example.update(cx, |example, cx| {
            example.panel = None;
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            assert!(
                api.context
                    .parts()
                    .get("link", "top:pricing")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        let key = |name: &'static str, cx: &mut gpui::VisualTestContext| {
            let key = gpui::Keystroke::parse(name).unwrap();
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: key.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui::KeyUpEvent { keystroke: key });
        };
        #[cfg(debug_assertions)]
        {
            cx.simulate_accessibility_activation();
            crate::testing::settle(cx);
            cx.update(|window, _| {
                let tree: serde_json::Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
                    node["aria"]["role"] == "Link" && node["aria"]["label"] == "Pricing"
                }));
            });
        }
        key("space", cx);
        assert_eq!(visits.get(), 0);
        key("enter", cx);
        assert_eq!(visits.get(), 1);
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn navigation_control_exposes_and_opens_only_panels(cx: &mut TestAppContext) {
        use crate::agent::Control;
        use serde_json::{Value, json};

        let controller = create_navigation_menu_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                controller: Some(controller.clone()),
                open_on_hover: false,
                on_value_change: Some({
                    let proposals = proposals.clone();
                    Rc::new(move |value, details, _, _| {
                        proposals
                            .borrow_mut()
                            .push((value.clone(), details.interaction.source));
                    })
                }),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let binding = cx.update(|window, cx| {
            cx.new(|_| NavigationMenuBinding::new("Site", &controller, window))
        });
        binding.update(cx, |binding, cx| {
            let state = binding.inspect();
            assert_eq!(state.items, ["Products", "Docs"]);
            assert_eq!(state.choice_labels.unwrap()[0].0, json!("products"));
            for value in [json!("pricing"), json!("disabled"), json!(3)] {
                assert!(binding.apply("setValue", &[value], cx).is_err());
                assert_eq!(binding.inspect().value, Value::Null);
            }
            binding.apply("setValue", &[json!("products")], cx).unwrap();
            assert_eq!(binding.inspect().value, json!("products"));
            binding.apply("setValue", &[json!("docs")], cx).unwrap();
            assert_eq!(binding.inspect().value, json!("docs"));
            binding.apply("setValue", &[Value::Null], cx).unwrap();
            assert_eq!(binding.inspect().value, Value::Null);
        });
        assert_eq!(
            *proposals.borrow(),
            [
                (Some("products".into()), crate::kernel::ChangeSource::Agent),
                (Some("docs".into()), crate::kernel::ChangeSource::Agent),
                (None, crate::kernel::ChangeSource::Agent),
            ]
        );
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn native_navigation_waits_for_hover_and_keeps_the_first_click_open(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        let trigger = cx
            .debug_bounds("navigation-menu-trigger-products")
            .unwrap()
            .center();
        let outside = gpui::point(px(400.), px(400.));
        let clock = cx.executor();
        let mods = gpui::Modifiers::default();
        cx.simulate_mouse_move(trigger, None, mods);
        cx.simulate_mouse_move(outside, None, mods);
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        assert_eq!(controller.get_value(), None);
        cx.simulate_mouse_move(trigger, None, mods);
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(49));
        cx.run_until_parked();
        assert_eq!(controller.get_value(), None);
        clock.advance_clock(Duration::from_millis(1));
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some("products".into()));
        cx.simulate_click(trigger, mods);
        assert_eq!(controller.get_value(), Some("products".into()));
        cx.simulate_keystrokes("down escape");
        assert_eq!(controller.get_value(), None);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn navigation_hover_cancels_when_its_mounted_trigger_is_disabled(cx: &mut TestAppContext) {
        struct Fixture(NavigationMenuOptions, bool);
        impl gpui::Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                NavigationMenu::with_options(self.0.clone()).child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("products".into()),
                    })
                    .child(
                        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps {
                            disabled: self.1,
                            ..Default::default()
                        })
                        .child("Products"),
                    )
                    .child(
                        NavigationMenuContent::with_props(Default::default()).child(
                            NavigationMenuLink::with_props(Default::default())
                                .child("All products"),
                        ),
                    ),
                )
            }
        }
        for (initially_disabled, reenable_early) in [(false, false), (false, true), (true, false)] {
            let controller = create_navigation_menu_controller();
            let (fixture, cx) = cx.add_window_view(|_, _| {
                Fixture(
                    NavigationMenuOptions {
                        delay: Duration::from_millis(200),
                        controller: Some(controller.clone()),
                        ..Default::default()
                    },
                    initially_disabled,
                )
            });
            crate::testing::settle(cx);
            let trigger = cx
                .debug_bounds("navigation-menu-trigger-products")
                .unwrap()
                .center();
            let mods = gpui::Modifiers::default();
            let clock = cx.executor();
            cx.simulate_mouse_move(trigger, None, mods);
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            fixture.update(cx, |fixture, cx| {
                fixture.1 = true;
                cx.notify();
            });
            crate::testing::settle(cx);
            if reenable_early {
                fixture.update(cx, |fixture, cx| {
                    fixture.1 = false;
                    cx.notify();
                });
                crate::testing::settle(cx);
            }
            clock.advance_clock(Duration::from_millis(200));
            crate::testing::settle(cx);
            assert_eq!(controller.get_value(), None);
            fixture.update(cx, |fixture, cx| {
                fixture.1 = false;
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.simulate_click(trigger, mods);
            assert_eq!(controller.get_value(), Some("products".into()));
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn native_navigation_link_dismisses_only_for_plain_activation(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let before_close = Rc::new(Cell::new(None));
        let (_, cx) = cx.add_window_view(|_, _| {
            Example(
                NavigationMenuOptions {
                    default_value: Some("docs".into()),
                    open_on_hover: false,
                    controller: Some(controller.clone()),
                    on_value_change: Some({
                        let proposals = proposals.clone();
                        let controller = controller.clone();
                        Rc::new(move |value, details, _, _| {
                            proposals.borrow_mut().push((
                                value.clone(),
                                details.interaction.reason,
                                controller.is_open(),
                            ));
                        })
                    }),
                    ..Default::default()
                },
                Some({
                    let before_close = before_close.clone();
                    let controller = controller.clone();
                    Rc::new(move || before_close.set(Some(controller.is_open())))
                }),
            )
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(Some("docs"), window, cx));
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, _| {
            serde_json::from_str::<serde_json::Value>(&window.debug_a11y_tree_json().unwrap())
                .unwrap()
        });
        let nodes = tree["nodes"].as_object().unwrap();
        for (label, expected) in [("Products", false), ("Docs", true)] {
            let trigger = nodes
                .values()
                .find(|node| node["aria"]["label"] == label)
                .unwrap();
            assert_eq!(trigger["aria"]["expanded"], expected);
        }
        cx.simulate_keystrokes("down space");
        assert!(proposals.borrow().is_empty());
        let link = cx.debug_bounds("navigation-menu-link").unwrap().center();
        for mods in [
            gpui::Modifiers {
                control: true,
                ..Default::default()
            },
            gpui::Modifiers {
                platform: true,
                ..Default::default()
            },
        ] {
            cx.simulate_click(link, mods);
            assert!(controller.is_open());
        }
        let mods = gpui::Modifiers::default();
        cx.simulate_mouse_down(link, gpui::MouseButton::Middle, mods);
        cx.simulate_mouse_up(link, gpui::MouseButton::Middle, mods);
        assert!(controller.is_open());
        cx.simulate_click(link, mods);
        assert_eq!(before_close.get(), Some(true));
        assert_eq!(
            *proposals.borrow(),
            [(None, NavigationMenuValueChangeReason::LinkPress, true)]
        );
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn navigation_link_does_not_close_after_its_callback_destroys_the_menu(
        cx: &mut TestAppContext,
    ) {
        let controller = create_navigation_menu_controller();
        let destroyed = Rc::new(Cell::new(false));
        let (_, cx) = cx.add_window_view(|_, _| {
            let destroyed = destroyed.clone();
            let target = controller.clone();
            Example(
                NavigationMenuOptions {
                    default_value: Some("docs".into()),
                    open_on_hover: false,
                    controller: Some(controller.clone()),
                    on_value_change: Some(Rc::new(|_, _, _, _| panic!("closed a destroyed menu"))),
                    ..Default::default()
                },
                Some(Rc::new(move || {
                    target.0.instance().unwrap().destroy();
                    destroyed.set(true);
                })),
            )
        });
        crate::testing::settle(cx);
        let link = cx.debug_bounds("navigation-menu-link").unwrap().center();
        cx.simulate_click(link, gpui::Modifiers::default());
        assert!(destroyed.get());
    }

    #[gpui::test]
    fn navigation_viewport_leaves_tab_with_a_composing_editor(cx: &mut TestAppContext) {
        use gpui::{EntityInputHandler as _, Focusable as _};
        struct Bar(
            NavigationMenuController,
            gpui::Entity<crate::text::TextInput>,
        );
        impl gpui::Render for Bar {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.0.clone()),
                    default_value: Some("docs".into()),
                    open_on_hover: false,
                    ..Default::default()
                })
                .child(NavigationMenuViewport::with_props(Default::default()))
                .child(
                    NavigationMenuList::with_props(()).child(
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                            value: Some("docs".into()),
                        })
                        .child(NavigationMenuTrigger::with_props(Default::default()).child("Docs"))
                        .child(
                            NavigationMenuContent::with_props(Default::default())
                                .w(px(160.))
                                .h(px(90.))
                                .child(
                                    NavigationMenuLink::with_props(Default::default())
                                        .child("Read more"),
                                )
                                .child(self.1.clone()),
                        ),
                    ),
                )
            }
        }
        let controller = create_navigation_menu_controller();
        let (view, cx) = cx.add_window_view(|window, cx| {
            Bar(
                controller.clone(),
                cx.new(|cx| crate::text::TextInput::new("Search", window, cx)),
            )
        });
        crate::testing::settle(cx);
        let field = view.read_with(cx, |view, _| view.1.clone());
        field.update_in(cx, |editor, window, cx| {
            editor.focus_handle(cx).focus(window, cx);
            editor.replace_and_mark_text_in_range(None, "未", None, window, cx);
        });
        // The input method sends a candidate key, without committing a tab character.
        cx.simulate_event(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("tab").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        field.update_in(cx, |editor, window, cx| {
            assert!(editor.is_composing());
            assert!(editor.focus_handle(cx).is_focused(window));
        });
        assert!(controller.is_open());
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn viewport_contains_only_the_last_requested_panel(cx: &mut TestAppContext) {
        struct Example(NavigationMenuController);
        impl gpui::Render for Example {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.0.clone()),
                    open_on_hover: false,
                    ..Default::default()
                })
                .child(NavigationMenuViewport::with_props(Default::default()).p(px(8.)))
                .child(NavigationMenuList::with_props(()).flex().children(
                    [("products", 40.), ("docs", 100.)].map(|(value, height)| {
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                            value: Some(value.into()),
                        })
                        .child(NavigationMenuTrigger::with_props(Default::default()).child(value))
                        .child(
                            NavigationMenuContent::with_props(Default::default())
                                .w(px(160.))
                                .h(px(height))
                                .child(value),
                        )
                    }),
                ))
            }
        }
        let controller = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, _| Example(controller.clone()));
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-menu-viewport").is_none());
        cx.update(|window, cx| {
            assert!(!controller.set_value(Some("unknown".into()), Default::default(), window, cx));
            for value in ["products", "docs"] {
                assert!(controller.set_value(Some(value.into()), Default::default(), window, cx));
            }
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some("docs".into()));
        let viewport = cx.debug_bounds("navigation-menu-viewport").unwrap();
        let docs = cx.debug_bounds("navigation-menu-content-docs").unwrap();
        assert!(viewport.origin.y < docs.origin.y);
        assert_eq!(docs.size.height, px(100.));
        assert_eq!(
            viewport.size.height,
            px(116.),
            "viewport {viewport:?}, docs {docs:?}"
        );
        assert!(
            cx.debug_bounds("navigation-menu-content-products")
                .is_none()
        );
        cx.update(|window, cx| {
            assert!(controller.set_value(Some("products".into()), Default::default(), window, cx));
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-exit-docs").is_some());
        let api = controller.0.instance().unwrap();
        assert_eq!(api.motion.get(), Some(NavigationMenuMotion::FromStart));
        assert_eq!(
            api.exiting.borrow()["docs"].motion,
            Some(NavigationMenuMotion::ToEnd)
        );
        assert_eq!(
            cx.debug_bounds("navigation-menu-viewport")
                .unwrap()
                .size
                .height,
            px(56.)
        );
        cx.update(|window, cx| {
            assert!(controller.close(Default::default(), window, cx));
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-exit-products").is_some());
        assert!(cx.debug_bounds("navigation-menu-viewport").is_some());
        cx.executor().advance_clock(PANEL_TRANSITION);
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-menu-viewport").is_none());
        assert!(cx.debug_bounds("navigation-exit-docs").is_none());
        assert!(cx.debug_bounds("navigation-exit-products").is_none());
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn standalone_navigation_panel_remains_during_its_exit(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example::from(NavigationMenuOptions {
                controller: Some(controller.clone()),
                default_value: Some("docs".into()),
                open_on_hover: false,
                ..Default::default()
            })
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-menu-viewport").is_none());
        let open = cx.debug_bounds("navigation-menu-content-docs").unwrap();
        cx.update(|window, cx| {
            assert!(controller.close(Default::default(), window, cx));
        });
        crate::testing::settle(cx);
        assert_eq!(cx.debug_bounds("navigation-exit-docs"), Some(open));
        cx.executor().advance_clock(PANEL_TRANSITION);
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("navigation-menu-content-docs").is_none());
    }

    #[gpui::test]
    fn a_nested_menu_hears_each_change_of_its_current_parent_once(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| Example::from(NavigationMenuOptions::default()));
        cx.update(|window, cx| {
            let factory = crate::kernel::define_primitive::<NavigationMenuApi>();
            let open = NavigationMenuOptions {
                value: Some(Some("guides".into())),
                ..Default::default()
            };
            let first = factory.create("first", open.clone());
            let second = factory.create("second", open.clone());
            let calls = Rc::new(Cell::new(0));
            let child = factory.create(
                "child",
                NavigationMenuOptions {
                    on_value_change: Some({
                        let calls = calls.clone();
                        Rc::new(move |next, details, _, _| {
                            assert!(next.is_none());
                            assert_eq!(
                                details.reason,
                                NavigationMenuValueChangeReason::ParentClose
                            );
                            calls.set(calls.get() + 1);
                            details.cancel();
                        })
                    }),
                    ..open
                },
            );
            for parent in [&first, &second] {
                let scope = Scope::default()
                    .with(parent.clone())
                    .with(Rc::new(ContentOwner("guides".into())));
                NavigationMenuPart::rendered(&child, &scope, window, cx);
            }
            for (parent, expected) in [(&first, 0), (&second, 1)] {
                parent.set_options(NavigationMenuOptions {
                    value: Some(None),
                    ..Default::default()
                });
                NavigationMenuPart::rendered(parent, &Scope::default(), window, cx);
                NavigationMenuPart::rendered(parent, &Scope::default(), window, cx);
                assert_eq!(calls.get(), expected);
                assert!(child.is_open());
            }
        });
    }

    #[gpui::test]
    fn vertical_nested_navigation_closes_with_its_parent(cx: &mut TestAppContext) {
        struct Nested {
            parent: NavigationMenuController,
            child: NavigationMenuController,
        }

        impl gpui::Render for Nested {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let child = NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.child.clone()),
                    orientation: NavigationMenuOrientation::Vertical,
                    open_on_hover: false,
                    ..Default::default()
                })
                .id("child-nav")
                .child(
                    NavigationMenuList::with_props(())
                        .flex()
                        .flex_col()
                        .children(["overlays", "forms"].map(|key| {
                            NavigationMenuItem::with_props(NavigationMenuItemProps {
                                value: Some(key.into()),
                            })
                            .child(NavigationMenuTrigger::with_props(Default::default()).child(key))
                            .child(
                                NavigationMenuContent::with_props(Default::default()).child(
                                    NavigationMenuLink::with_props(Default::default())
                                        .child("First link"),
                                ),
                            )
                        })),
                );
                NavigationMenu::with_options(NavigationMenuOptions {
                    controller: Some(self.parent.clone()),
                    default_value: Some("components".into()),
                    open_on_hover: false,
                    ..Default::default()
                })
                .id("parent-nav")
                .child(
                    NavigationMenuList::with_props(()).child(
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                            value: Some("components".into()),
                        })
                        .child(
                            NavigationMenuTrigger::with_props(Default::default())
                                .child("Components"),
                        )
                        .child(NavigationMenuContent::with_props(Default::default()).child(child)),
                    ),
                )
            }
        }

        let parent = create_navigation_menu_controller();
        let child = create_navigation_menu_controller();
        let (_, cx) = cx.add_window_view(|_, _| Nested {
            parent: parent.clone(),
            child: child.clone(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| child.focus(Some("overlays"), window, cx));
        cx.simulate_keystrokes("down down right");
        crate::testing::settle(cx);
        assert_eq!(child.get_value(), Some("forms".into()));
        let api = child.0.instance().unwrap();
        cx.update(|window, _| {
            assert!(
                api.panel_links("forms", window)[0]
                    .focus()
                    .is_focused(window)
            );
        });
        cx.update(|window, cx| assert!(parent.close(Default::default(), window, cx)));
        crate::testing::settle(cx);
        assert_eq!(parent.get_value(), None);
        assert_eq!(child.get_value(), None);
    }

    #[gpui::test]
    fn escape_requests_close_and_retains_a_vetoed_panel(cx: &mut TestAppContext) {
        let controller = create_navigation_menu_controller();
        let veto = Rc::new(Cell::new(true));
        let options = NavigationMenuOptions {
            controller: Some(controller.clone()),
            on_value_change: Some({
                let veto = veto.clone();
                Rc::new(move |_, details, _, _| {
                    if details.reason == NavigationMenuValueChangeReason::EscapeKey && veto.get() {
                        details.cancel();
                    }
                })
            }),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| Example::from(options));
        cx.run_until_parked();
        cx.update(|window, cx| controller.focus(Some("products"), window, cx));
        crate::testing::settle(cx);
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), Some("products".into()));
        cx.simulate_keystrokes("escape");
        assert!(controller.is_open());
        veto.set(false);
        cx.simulate_keystrokes("escape");
        assert!(!controller.is_open());
    }
}
