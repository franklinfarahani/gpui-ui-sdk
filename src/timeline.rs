//! Upstream `components/timeline/timeline.ts`.
//! Compose `Timeline::new()` with items and their marker, connector, time,
//! title and description. GPUI parts supply native focus and accessibility.
//! Layout uses typed indices and counts in place of CSS custom properties.

use std::{cell::Cell, collections::HashMap, rc::Rc};

use gpui::{
    App, KeyDownEvent, SharedString, Window,
    accesskit::{AriaCurrent, Role},
};

use crate::{
    focus::{
        RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions, create_roving_focus,
    },
    kernel::{
        Attrs, Controller, Focusable, PartContext, Primitive, PrimitiveContext, PrimitiveInstance,
        PropKind, PropSchema, Scope, Selects, SlotDefinition, SlotFactory, StatePatch,
        create_controller, selects,
    },
    navigation::Orientation,
    parts::{PartElement, PartSpec, Root, RootPart},
};

/// The axis along which arrow keys move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimelineOrientation {
    /// Left and right.
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and down.
    #[default]
    #[doc(alias = "vertical")]
    Vertical,
}

/// Where an event stands in a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineStatus {
    /// An event that is done.
    #[doc(alias = "complete")]
    Complete,
    /// The current event.
    #[doc(alias = "current")]
    Current,
    /// An event still to come.
    #[doc(alias = "upcoming")]
    Upcoming,
}

/// Timeline root options.
#[derive(Clone, Debug)]
pub struct TimelineOptions {
    /// Axis along which the events run.
    pub orientation: TimelineOrientation,
    /// Whether navigation wraps.
    pub r#loop: bool,
    /// Whether to present events as a feed.
    pub feed: bool,
    /// Whether the feed is loading or changing events.
    pub busy: bool,
    /// External focus handle.
    pub controller: Option<TimelineController>,
    /// Enable diagnostics.
    pub debug: bool,
    /// Whether horizontal navigation uses right-to-left reading order.
    pub rtl: bool,
}

impl Default for TimelineOptions {
    fn default() -> Self {
        Self {
            orientation: TimelineOrientation::Vertical,
            r#loop: true,
            feed: false,
            busy: false,
            controller: None,
            debug: false,
            rtl: false,
        }
    }
}

/// The root's render state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineState {
    /// The axis along which the events run.
    pub orientation: TimelineOrientation,
    /// Whether the events are a feed.
    pub feed: bool,
    /// Whether the feed is busy.
    pub busy: bool,
}

/// Identifies an event and its status.
#[derive(Clone, Debug, Default)]
pub struct TimelineItemProps {
    /// The controller's focus target. An empty value generates a key.
    pub value: SharedString,
    /// The event's status.
    pub status: Option<TimelineStatus>,
}

/// The event state seen by its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineItemState {
    /// Event status.
    pub status: Option<TimelineStatus>,
    /// The timeline's axis.
    pub orientation: TimelineOrientation,
    /// Zero-based position among currently bound items.
    pub index: usize,
    /// Number of currently bound items.
    pub count: usize,
}

/// Persistent timeline state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineStore {
    root: TimelineState,
    stop: Option<SharedString>,
    order: Vec<SharedString>,
    text: HashMap<(SharedString, &'static str), SharedString>,
}

/// The timeline's focus API.
#[derive(Debug)]
pub struct TimelineApi {
    roving: RovingFocus<TimelineItemProps>,
    bindings_pending: Cell<bool>,
}

/// Timeline primitive definition.
pub type TimelinePrimitive = TimelineApi;

/// Focus handle for an attached timeline.
#[derive(Clone, Debug, Default)]
pub struct TimelineController(Controller<TimelineApi>);

/// Makes a controller to pass to a timeline.
#[must_use]
#[doc(alias = "createTimelineController")]
pub fn create_timeline_controller() -> TimelineController {
    TimelineController(create_controller())
}

impl TimelineController {
    /// Focuses the named event, or the current tab stop.
    pub fn focus(&self, value: Option<SharedString>, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.for_action("focus") {
            instance.focus(value, window, cx);
        }
    }
}

impl TimelineApi {
    /// Focuses the named event, or the current tab stop.
    pub fn focus(&self, value: Option<SharedString>, window: &mut Window, cx: &mut App) {
        self.roving.focus(value, window, cx);
    }

    /// The timeline's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("orientation", PropKind::String)
            .with("loop", PropKind::Boolean)
            .with("feed", PropKind::Boolean)
            .with("busy", PropKind::Boolean)
            .with("controller", PropKind::Value)
    }

    /// The timeline's part definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(TimelineItemPart::slot())
            .slot(TimelineMarkerPart::slot())
            .slot(TimelineConnectorPart::slot())
            .slot(TimelineTimePart::slot())
            .slot(TimelineTitlePart::slot())
            .slot(TimelineDescriptionPart::slot())
    }
}

fn timeline_state(o: &TimelineOptions) -> TimelineState {
    TimelineState {
        orientation: o.orientation,
        feed: o.feed,
        busy: o.busy,
    }
}

impl Primitive for TimelineApi {
    const NAME: &'static str = "timeline";
    type Options = TimelineOptions;
    type State = TimelineStore;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &TimelineOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn state(o: &TimelineOptions) -> TimelineStore {
        TimelineStore {
            root: timeline_state(o),
            stop: None,
            order: Vec::new(),
            text: HashMap::new(),
        }
    }
    fn project(o: &TimelineOptions, _: &TimelineStore) -> StatePatch<TimelineStore, Self::Key> {
        let mut patch = StatePatch::default();
        patch.set(
            "root",
            |s: &mut TimelineStore| &mut s.root,
            timeline_state(o),
        );
        patch
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let read = c.store().clone();
        let write = read.clone();
        let orientation = read.clone();
        let options = c.clone();
        let mut roving = RovingFocusOptions::new(
            "item",
            RovingFocusKey {
                get: Rc::new(move || read.get().stop),
                set: Rc::new(move |stop| {
                    write.update(vec!["stop"], false, |s| s.stop = stop);
                }),
            },
        );
        roving.orientation = Some(Rc::new(move || match orientation.get().root.orientation {
            TimelineOrientation::Horizontal => Orientation::Horizontal,
            TimelineOrientation::Vertical => Orientation::Vertical,
        }));
        roving.r#loop = Some(Rc::new(move || options.options().r#loop));
        roving.preferred = Some(Rc::new(|item: &RovingFocusItem<TimelineItemProps>| {
            item.props.status == Some(TimelineStatus::Current)
        }));
        Self {
            roving: create_roving_focus(roving),
            bindings_pending: Cell::new(false),
        }
    }
}

fn ignore(field: &'static str) -> Selects<TimelineApi, ()> {
    selects(field, field, |_| Vec::new(), |_| serde_json::Value::Null)
}

impl PartSpec for TimelineApi {
    type Primitive = Self;
    type Props = ();
    type State = TimelineState;

    fn slot() -> SlotDefinition<Self, (), TimelineState> {
        let slot = SlotDefinition::<Self, (), _>::new("root", |s: &TimelineStore, _| s.root)
            .roles(&[Role::Feed, Role::List])
            .selects(ignore("stop"))
            .selects(ignore("text"))
            .selects(ignore("order"))
            .attrs(|s, _| Attrs {
                role: Some(if s.root.feed { Role::Feed } else { Role::List }),
                busy: s.root.feed && s.root.busy,
                orientation: Some(match s.root.orientation {
                    TimelineOrientation::Vertical => gpui::Orientation::Vertical,
                    TimelineOrientation::Horizontal => gpui::Orientation::Horizontal,
                }),
                ..Attrs::default()
            });
        #[cfg(debug_assertions)]
        let slot = slot.bind_native(|p, _, cx| {
            if p.instance.get().root.feed
                && crate::kernel::dev::enabled()
                && p.around
                    .find::<crate::parts::HiddenFromAccessibility>()
                    .is_none()
            {
                let id = p.instance.id().clone();
                p.handle.lease().check_name_after_mount(cx, move || {
                    crate::kernel::warn(
                        "Timeline has no accessible name. Add text or an aria-label.",
                        Some((Self::NAME, Some(&id))),
                    );
                });
            }
            crate::kernel::Subscription::new(|| {})
        });
        slot
    }
}

impl RootPart for TimelineApi {
    fn rendered(instance: &Rc<PrimitiveInstance<Self>>, _: &Scope, _: &mut Window, cx: &mut App) {
        Self::collect_bindings(instance, cx);
    }
}

impl TimelineApi {
    // The root sees departures. Text parts may also render in a separate view.
    // Publish one snapshot once all of their handles have joined the frame.
    fn collect_bindings(instance: &Rc<PrimitiveInstance<Self>>, cx: &mut App) {
        if instance.bindings_pending.replace(true) {
            return;
        }
        let instance = Rc::downgrade(instance);
        cx.defer(move |_| {
            let Some(instance) = instance.upgrade() else {
                return;
            };
            instance.bindings_pending.set(false);
            instance.roving.check();
            let parts = instance.context().parts();
            let mut order = Vec::new();
            let mut text = HashMap::new();
            for item in crate::kernel::elements(instance.context(), "item") {
                let key = item.key();
                order.push(key.clone());
                for slot in ["title", "time", "description"] {
                    if let Some(part) = parts.get(slot, key).filter(|part| part.is_connected()) {
                        text.insert((key.clone(), slot), part.accessible_text.borrow().clone());
                    }
                }
            }
            let mut patch = StatePatch::default();
            patch.set("order", |s: &mut TimelineStore| &mut s.order, order);
            patch.set("text", |s| &mut s.text, text);
            instance.store().set(patch, false);
        });
    }
}

/// The timeline root.
pub type Timeline = Root<TimelineApi>;

impl Timeline {
    /// Creates a timeline.
    #[must_use]
    #[track_caller]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::make(TimelineOptions::default())
    }

    /// Sets the events' axis.
    #[must_use]
    pub fn orientation(self, orientation: TimelineOrientation) -> Self {
        self.set(|o| o.orientation = orientation)
    }

    /// Sets whether arrow keys wrap.
    #[must_use]
    pub fn r#loop(self, enabled: bool) -> Self {
        self.set(|o| o.r#loop = enabled)
    }

    /// Presents the events as a feed.
    #[must_use]
    pub fn feed(self, enabled: bool) -> Self {
        self.set(|o| o.feed = enabled)
    }

    /// Sets the feed's busy state.
    #[must_use]
    pub fn busy(self, enabled: bool) -> Self {
        self.set(|o| o.busy = enabled)
    }

    /// Attaches an external focus handle.
    #[must_use]
    pub fn controller(self, controller: TimelineController) -> Self {
        self.set(|o| o.controller = Some(controller))
    }

    /// Sets whether the events run right to left on the horizontal axis.
    #[must_use]
    pub fn rtl(self, enabled: bool) -> Self {
        self.set(|o| o.rtl = enabled)
    }
}

struct TimelineOwner {
    root: Rc<PrimitiveInstance<TimelineApi>>,
    key: SharedString,
    status: Option<TimelineStatus>,
}

fn belongs(root: &PrimitiveInstance<TimelineApi>, scope: &Scope) -> Option<Rc<TimelineOwner>> {
    scope.find_where(|owner: &TimelineOwner| std::ptr::eq(root, owner.root.as_ref()))
}

fn event_state(
    s: &TimelineStore,
    key: &SharedString,
    status: Option<TimelineStatus>,
) -> TimelineItemState {
    TimelineItemState {
        status,
        orientation: s.root.orientation,
        index: s
            .order
            .iter()
            .position(|item| item == key)
            .unwrap_or_default(),
        count: s.order.len(),
    }
}

fn item_keydown(
    p: &PartContext<TimelineApi, TimelineItemProps>,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let modifiers = event.keystroke.modifiers;
    if p.instance.get().root.feed && modifiers == gpui::Modifiers::default() {
        let step = match event.keystroke.key.as_str() {
            "pageup" => Some(-1),
            "pagedown" => Some(1),
            _ => None,
        };
        if let Some(step) = step {
            let items = p.instance.roving.items();
            let next = items
                .iter()
                .position(|item| &item.key == p.handle.key())
                .and_then(|index| index.checked_add_signed(step))
                .and_then(|index| items.get(index));
            if let Some(next) = next {
                window.prevent_default();
                p.instance.focus(Some(next.key.clone()), window, cx);
            }
            return;
        }
    }
    if !modifiers.shift && p.handle.focus().is_focused(window) {
        p.instance.roving.keydown(
            event,
            p.handle.focus(),
            p.instance.options().rtl,
            window,
            cx,
        );
    }
}

// DOM focus reveals the event. GPUI tracks each scroll offset separately.
// Apply the inner displacement before checking a containing viewport.
fn reveal_event(item: &crate::kernel::PartHandle, window: &mut Window) {
    let Some(mut bounds) = item.bounds() else {
        return;
    };
    let path = item.scroll_path.borrow();
    let Some(path) = path.as_ref() else { return };
    for (_, scroll) in path.0.iter().rev() {
        let viewport = scroll.bounds();
        let offset = scroll.offset();
        let start = bounds.origin - viewport.origin - offset;
        let max = scroll.max_offset();
        let reveal = |offset: gpui::Pixels,
                      size,
                      start: gpui::Pixels,
                      length: gpui::Pixels,
                      max| {
            -crate::lists::reveal_in_list(-offset, size, start..start + length, gpui::px(0.), max)
        };
        let target = gpui::point(
            reveal(
                offset.x,
                viewport.size.width,
                start.x,
                bounds.size.width,
                max.x,
            ),
            reveal(
                offset.y,
                viewport.size.height,
                start.y,
                bounds.size.height,
                max.y,
            ),
        );
        if target != offset {
            scroll.set_offset(target);
            bounds.origin += target - offset;
            // Focus enters during draw, when GPUI ignores refresh requests.
            window.on_next_frame(|window, _| window.refresh());
        }
    }
}

/// Core timeline item definition.
#[derive(Debug)]
pub struct TimelineItemPart;

impl PartSpec for TimelineItemPart {
    type Primitive = TimelineApi;
    type Props = TimelineItemProps;
    type State = TimelineItemState;

    fn slot() -> SlotDefinition<TimelineApi, Self::Props, Self::State> {
        SlotDefinition::<TimelineApi, Self::Props, _>::new("item", |s, p| {
            event_state(s, p.handle.key(), p.props.status)
        })
        .roles(&[Role::Article, Role::ListItem])
        .key(|p| p.value.clone())
        .selects(selects(
            "stop",
            "stop",
            |p| vec![p.handle.key().clone(), "null".into()],
            |s| serde_json::json!(s.stop),
        ))
        .selects(Selects::reader(
            "text",
            "text",
            |p| vec![p.handle.key().clone()],
            |before, after, notify| {
                for key in &after.order {
                    if ["title", "time", "description"].iter().any(|slot| {
                        let part = (key.clone(), *slot);
                        before.text.get(&part) != after.text.get(&part)
                    }) {
                        notify(key);
                    }
                }
                false
            },
        ))
        .props(
            PropSchema::default()
                .with("value", PropKind::Id)
                .with("status", PropKind::String),
        )
        .focusable(|_, p| {
            let item = RovingFocusItem {
                key: p.handle.key().clone(),
                props: p.props.clone(),
                el: p.handle.clone(),
            };
            if p.instance.roving.tab_index(&item) == 0 {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|s, p| {
            let key = p.handle.key();
            let position = s.order.iter().position(|item| item == key);
            let description = ["time", "description"]
                .into_iter()
                .filter_map(|slot| s.text.get(&(key.clone(), slot)))
                .map(AsRef::<str>::as_ref)
                .collect::<Vec<_>>()
                .join(", ");
            Attrs {
                role: Some(if s.root.feed {
                    Role::Article
                } else {
                    Role::ListItem
                }),
                label: s.text.get(&(key.clone(), "title")).cloned(),
                description: (!description.is_empty()).then_some(description.into()),
                current: (p.props.status == Some(TimelineStatus::Current))
                    .then_some(AriaCurrent::Step),
                position_in_set: position.filter(|_| s.root.feed).map(|i| i + 1),
                size_of_set: (s.root.feed && position.is_some()).then_some(s.order.len()),
                ..Attrs::default()
            }
        })
        .bind_native(|p, w, c| {
            let binding = p.instance.roving.bind(p.handle.clone(), w, c);
            let handle = Rc::downgrade(&p.handle);
            let reveal = w.on_focus_in(p.handle.focus(), c, move |window, _| {
                if let Some(item) = handle.upgrade() {
                    reveal_event(&item, window);
                }
            });
            crate::kernel::Subscription::new(move || drop((binding, reveal)))
        })
        .on_key_down(item_keydown)
    }

    fn provide(p: &PartContext<TimelineApi, Self::Props>) -> Scope {
        p.around.clone().with(Rc::new(TimelineOwner {
            root: p.instance.clone(),
            key: p.handle.key().clone(),
            status: p.props.status,
        }))
    }
}

/// An event in a timeline.
pub type TimelineItem = PartElement<TimelineItemPart>;

impl TimelineItem {
    /// Creates an event part.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::with_props(TimelineItemProps::default())
    }

    /// Names the event for the controller.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.map_props(|p| p.value = value.into())
    }

    /// Sets the event's process status.
    #[must_use]
    pub fn status(self, status: TimelineStatus) -> Self {
        self.map_props(|p| p.status = Some(status))
    }
}

macro_rules! event_part {
    ($part:ident, $view:ident, $state:ident, $slot:literal, $hidden:literal) => {
        #[doc = concat!("Render state for the timeline ", $slot, ".")]
        pub type $state = TimelineItemState;
        #[doc = concat!("Definition for the timeline ", $slot, ".")]
        #[derive(Debug)]
        pub struct $part;
        impl PartSpec for $part {
            type Primitive = TimelineApi;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<TimelineApi, (), $state> {
                SlotDefinition::<TimelineApi, (), _>::new($slot, |s, p| {
                    let owner = belongs(&p.instance, &p.around);
                    event_state(s, p.handle.key(), owner.and_then(|owner| owner.status))
                })
                .requires_scope(|root, scope| belongs(root, scope).is_some())
                // Index and count replace inherited CSS variables, so a change
                // in order still reaches parts that lay out an event.
                .selects(ignore("stop"))
                .selects(ignore("text"))
                .bind_rendered_text()
                .attrs(|_, _| Attrs {
                    hidden: $hidden,
                    ..Attrs::default()
                })
            }
            fn key(_: &(), scope: &Scope) -> SharedString {
                scope
                    .find::<TimelineOwner>()
                    .map_or_else(SharedString::default, |p| p.key.clone())
            }
            fn bind(
                p: &PartContext<TimelineApi, ()>,
                text: SharedString,
                _: &mut Window,
                cx: &mut App,
            ) {
                if !$hidden && belongs(&p.instance, &p.around).is_some() {
                    p.handle.accessible_text.replace(text);
                    TimelineApi::collect_bindings(&p.instance, cx);
                }
            }
        }
        #[doc = concat!("The timeline ", $slot, " part.")]
        pub type $view = PartElement<$part>;
        impl $view {
            #[doc = concat!("Creates a timeline ", $slot, ".")]
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "the caller identifies the root or its part"
            )]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
    };
}

event_part!(
    TimelineMarkerPart,
    TimelineMarker,
    TimelineMarkerState,
    "marker",
    true
);
event_part!(
    TimelineConnectorPart,
    TimelineConnector,
    TimelineConnectorState,
    "connector",
    true
);
event_part!(
    TimelineTimePart,
    TimelineTime,
    TimelineTimeState,
    "time",
    false
);
event_part!(
    TimelineTitlePart,
    TimelineTitle,
    TimelineTitleState,
    "title",
    false
);
event_part!(
    TimelineDescriptionPart,
    TimelineDescription,
    TimelineDescriptionState,
    "description",
    false
);

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "timeline")))]
mod tests;
