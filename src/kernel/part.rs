//! Upstream `foundation/kernel/part.ts`. Read a declared part with `part_state(&part)`.
//! GPUI gives each persistent handle its focus and scroll state and rebuilds its element every frame.

use gpui::{
    AccessibleAction, AnyElement, App, Bounds, ClickEvent, ElementId, EntityId, FocusHandle,
    InteractiveElement, Interactivity, KeyDownEvent, KeyUpEvent, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Toggled, Window, accesskit::Role,
};
use std::{
    any::Any,
    cell::{Cell, OnceCell, RefCell},
    cmp::Reverse,
    collections::HashMap,
    rc::{Rc, Weak},
};

use super::{
    BaseSlotProps, ChangeSource, Primitive, PrimitiveInstance, PropSchema, Scope, Selects,
    SlotName, Store, StoreUpdate, Subscription, store::Listeners,
};

/// The parts of one instance, in the order they laid out in the current frame.
#[derive(Debug, Default)]
pub struct Parts {
    elements: RefCell<HashMap<(SlotName, SharedString), Rc<PartHandle>>>,
    // An adapter may still have a ref to an unmounted key. A new render
    // must publish to that record without retaining its props here.
    retired: RefCell<HashMap<(SlotName, SharedString), Weak<PartHandle>>>,
    frame: Cell<u64>,
    // A binding can outlive several frames before its first layout. Keep its
    // place relative to later bindings until the tree supplies an order.
    joined: Cell<u64>,
    partial: Cell<bool>,
    refreshed: Cell<bool>,
}

/// The enclosing SDK scrollports, shared by descendants until the next scrollport.
#[derive(Clone, Default)]
pub(crate) struct ScrollPath(pub(crate) Vec<(usize, ScrollHandle)>);

/// What the API needs of a part's element: focus, scrolling and where it is.
pub struct PartHandle {
    key: SharedString,
    pub(crate) explicit_label: RefCell<Option<SharedString>>,
    pub(crate) rendered_text: RefCell<Option<SharedString>>,
    pub(crate) accessible_text: RefCell<SharedString>,
    focus: FocusHandle,
    pub(crate) focus_children: OnceCell<Rc<crate::parts::FocusChildren>>,
    scroll: ScrollHandle,
    pub(crate) scroll_path: RefCell<Option<Rc<ScrollPath>>>,
    bounds: Cell<Option<Bounds<Pixels>>>,
    pub(crate) display_none: Cell<bool>,
    traversal: Cell<(u64, usize)>,
    made: Cell<u64>,
    frame: Cell<Option<u64>>,
    order: Cell<u64>,
    view: Cell<Option<EntityId>>,
    layout: Cell<Option<LayoutId>>,
    lease: RefCell<Weak<Lease>>,
    prepare: RefCell<Option<Prepare>>,
    props: RefCell<Option<Rc<dyn Any>>>,
    props_listeners: RefCell<Listeners<()>>,
    binding: RefCell<Weak<()>>,
    registrations: Cell<usize>,
}

impl std::fmt::Debug for PartHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PartHandle")
            .field("key", &self.key)
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .field("bounds", &self.bounds)
            .field("made", &self.made)
            .field("frame", &self.frame)
            .field("order", &self.order)
            .field("view", &self.view)
            .field("layout", &self.layout)
            .field("lease", &self.lease)
            .finish_non_exhaustive()
    }
}

type Prepare = Box<dyn FnOnce(Bounds<Pixels>, &mut Window)>;

/// Held by a part's element state, which GPUI drops when the part leaves the
/// tree, and keeps while a cached view reuses its last frame.
#[derive(Default)]
pub(crate) struct Lease {
    #[cfg(debug_assertions)]
    pub(crate) key_check: OnceCell<super::dev::KeyCheck>,
    #[cfg(debug_assertions)]
    pub(crate) hidden: Cell<bool>,
    #[cfg(debug_assertions)]
    pub(crate) unnamed: Cell<bool>,
    revision: Cell<u64>,
    binding: RefCell<Option<Subscription>>,
    definition: RefCell<Option<Rc<dyn Any>>>,
}

impl Lease {
    #[cfg(debug_assertions)]
    pub(crate) fn check_name_after_mount(
        self: &Rc<Self>,
        cx: &mut App,
        check: impl FnOnce() + 'static,
    ) {
        let revision = self.revision.get();
        let weak = Rc::downgrade(self);
        cx.defer(move |_| {
            if let Some(lease) = weak.upgrade()
                && lease.revision.get() == revision
                && !lease.hidden.get()
                && lease.unnamed.get()
            {
                check();
            }
        });
    }

    // Registered slots are shared within an instance. Rebind only when a
    // feature replaces the slot, keeping the same lease across normal frames.
    pub(crate) fn bind<P: Primitive, Props: 'static, V: 'static>(
        &self,
        slot: Option<Rc<SlotDefinition<P, Props, V>>>,
        start: impl FnOnce() -> Subscription,
    ) {
        let next = slot.map(|slot| slot as Rc<dyn Any>);
        let same = match (&*self.definition.borrow(), &next) {
            (Some(old), Some(new)) => Rc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if same && self.binding.borrow().is_some() {
            return;
        }
        // Both cleanup and start can synchronously install a newer binding.
        let revision = self.revision.get() + 1;
        self.revision.set(revision);
        self.definition.replace(next);
        drop(self.binding.take());
        if self.revision.get() == revision {
            let binding = start();
            if self.revision.get() == revision {
                self.binding.replace(Some(binding));
            }
        }
    }
}

/// Publishes the props from a committed render (`foundation/kernel/part.ts`).
/// A discarded render leaves existing handlers and listeners untouched.
/// Committing the same props object twice only notifies listeners once.
pub fn commit<Props: 'static>(part: &PartHandle, props: Rc<Props>) {
    let props: Rc<dyn Any> = props;
    if part
        .props
        .borrow()
        .as_ref()
        .is_some_and(|old| Rc::ptr_eq(old, &props))
    {
        return;
    }
    part.props.replace(Some(props));
    let notify = part.props_listeners.borrow().snapshot();
    notify(&());
}

impl PartHandle {
    /// The last committed props of this slot's type.
    #[must_use]
    pub fn props<Props: 'static>(&self) -> Option<Rc<Props>> {
        self.props.borrow().as_ref()?.clone().downcast().ok()
    }

    /// Listens for new committed props until the subscription is dropped.
    pub(crate) fn on_props(&self, listener: impl Fn() + 'static) -> Subscription {
        self.props_listeners
            .borrow_mut()
            .subscribe(move |()| listener())
    }

    /// The part's key, which tells items of one slot apart.
    pub fn key(&self) -> &SharedString {
        &self.key
    }

    /// The part's keyboard focus.
    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The part's scroll position, for a part that scrolls.
    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }

    /// Window bounds from the last time the part laid out.
    pub fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.bounds.get()
    }

    pub(crate) fn set_traversal(&self, draw: u64, order: usize) {
        self.traversal.set((draw, order));
    }

    pub(crate) fn traversal(&self) -> (u64, usize) {
        self.traversal.get()
    }

    pub(crate) fn measure(&self, bounds: Bounds<Pixels>) -> bool {
        self.bounds.replace(Some(bounds)) != Some(bounds)
    }

    pub(crate) fn lease(&self) -> Rc<Lease> {
        let mut held = self.lease.borrow_mut();
        held.upgrade().unwrap_or_else(|| {
            let lease = Rc::new(Lease::default());
            *held = Rc::downgrade(&lease);
            lease
        })
    }

    pub(crate) fn is_connected(&self) -> bool {
        self.is_leased() || self.binding.borrow().strong_count() > 0
    }

    fn is_leased(&self) -> bool {
        self.lease.borrow().strong_count() > 0
    }

    pub(crate) fn set_layout(&self, layout: LayoutId) {
        self.layout.set(Some(layout));
    }

    /// The part's layout in this frame, which has bounds before it prepaints.
    pub(crate) fn layout(&self) -> Option<LayoutId> {
        self.layout.get()
    }

    /// Runs once, with the part's bounds, before what is inside it prepaints,
    /// such as to scroll it.
    pub(crate) fn before_prepaint(
        &self,
        prepare: impl FnOnce(Bounds<Pixels>, &mut Window) + 'static,
    ) {
        self.prepare.replace(Some(Box::new(prepare)));
    }

    pub(crate) fn take_prepare(&self) -> Option<Prepare> {
        self.prepare.take()
    }
}

/// Orders handles by GPUI tree traversal, with the current frame first.
#[doc(alias = "inDocumentOrder")]
pub fn in_document_order(parts: &mut [Rc<PartHandle>]) {
    in_document_order_by(parts, Rc::as_ref);
}

pub(crate) fn in_document_order_by<T>(items: &mut [T], part: impl Fn(&T) -> &PartHandle) {
    items.sort_by_key(|item| {
        let part = part(item);
        (Reverse(part.frame.get()), part.order.get())
    });
}

/// The connected handles for a slot in traversal order. Each exposes its key and props.
/// Name the props type before accessing a field, just as with [`super::PrimitiveContext::props`].
///
/// ```compile_fail,E0282
/// # use gpui_ui_sdk::kernel::{Primitive, PrimitiveContext, elements};
/// fn disabled<P: Primitive>(context: &PrimitiveContext<P>) -> bool {
///     elements(context, "item")[0].props().unwrap().disabled
/// }
/// ```
///
/// ```compile_fail,E0609
/// # use gpui_ui_sdk::kernel::{Primitive, PrimitiveContext, elements};
/// struct Item { disabled: bool }
/// fn disabled<P: Primitive>(context: &PrimitiveContext<P>) -> bool {
///     elements(context, "item")[0].props::<Item>().unwrap().disabeld
/// }
/// ```
#[must_use]
pub fn elements<P: Primitive>(
    context: &super::PrimitiveContext<P>,
    slot: SlotName,
) -> Vec<Rc<PartHandle>> {
    context
        .parts()
        .all(slot)
        .into_iter()
        .filter(|handle| handle.is_connected())
        .collect()
}

impl Parts {
    pub(super) fn lookup(&self, slot: SlotName, key: &str) -> Option<Rc<PartHandle>> {
        self.elements
            .borrow()
            .get(&(slot, key.to_owned().into()))
            .cloned()
    }

    pub(super) fn connected(&self, slot: SlotName, key: Option<&str>) -> Option<Rc<PartHandle>> {
        self.elements
            .borrow()
            .iter()
            .filter(|((name, k), part)| {
                *name == slot && key.is_none_or(|key| key == k.as_ref()) && part.is_connected()
            })
            .min_by_key(|(_, part)| (Reverse(part.frame.get()), part.order.get()))
            .map(|(_, part)| part.clone())
    }

    /// Starts a frame. Parts that left the tree are forgotten.
    pub fn begin_frame(&self) {
        let last = self.frame.get();
        let departed = self
            .elements
            .borrow_mut()
            .extract_if(|_, part| {
                part.layout.set(None);
                !(part.frame.get() == Some(last)
                    || part.made.get() == last
                    || part.is_leased()
                    || part.registrations.get() > 0)
            })
            .collect::<Vec<_>>();
        self.frame.set(last + 1);
        if !departed.is_empty() {
            let mut retired = self.retired.borrow_mut();
            retired.retain(|_, handle| handle.strong_count() > 0);
            for (key, part) in &departed {
                if Rc::strong_count(part) > 1 {
                    // A saved ref can reconnect after a frame sweep.
                    part.frame.set(None);
                    part.view.set(None);
                    part.bounds.set(None);
                    retired.insert(key.clone(), Rc::downgrade(part));
                }
            }
        }
    }

    /// The views that parts rendered in.
    pub(crate) fn views(&self) -> Vec<EntityId> {
        let mut views = Vec::new();
        for part in self.elements.borrow().values() {
            if let Some(view) = part.view.get().filter(|view| !views.contains(view)) {
                views.push(view);
            }
        }
        views
    }

    /// Runs once a frame has drawn. A cached view that skipped it still shows
    /// parts, from options and order that may be old. Returns the views to draw
    /// again, once for each frame the app drew.
    pub(crate) fn finish_frame(&self) -> Vec<EntityId> {
        let mut skipped = Vec::new();
        for part in self.elements.borrow().values() {
            let joined = part.frame.get() == Some(self.frame.get());
            if let Some(view) = part.view.get().filter(|_| !joined && part.is_leased())
                && !skipped.contains(&view)
            {
                skipped.push(view);
            }
        }
        let refresh = !skipped.is_empty() && !self.refreshed.get();
        self.refreshed.set(refresh);
        self.partial.set(refresh);
        if refresh { skipped } else { Vec::new() }
    }

    /// Whether a cached view left its parts out of this frame. They join the next one.
    pub(crate) fn is_partial(&self) -> bool {
        self.partial.get()
    }

    /// The part, made ahead of its first frame when it hasn't rendered yet, so
    /// that focus can go to it.
    pub fn ensure(&self, slot: &'static str, key: &SharedString, cx: &mut App) -> Rc<PartHandle> {
        self.elements
            .borrow_mut()
            .entry((slot, key.clone()))
            .or_insert_with_key(|identity| {
                if let Some(part) = self
                    .retired
                    .borrow_mut()
                    .remove(identity)
                    .and_then(|weak| weak.upgrade())
                {
                    part.made.set(self.frame.get());
                    part.order.set(self.joined.replace(self.joined.get() + 1));
                    return part;
                }
                Rc::new(PartHandle {
                    key: key.clone(),
                    explicit_label: RefCell::default(),
                    rendered_text: RefCell::default(),
                    accessible_text: RefCell::default(),
                    focus: cx.focus_handle(),
                    focus_children: OnceCell::new(),
                    scroll: ScrollHandle::new(),
                    scroll_path: RefCell::default(),
                    bounds: Cell::new(None),
                    display_none: Cell::default(),
                    traversal: Cell::default(),
                    made: Cell::new(self.frame.get()),
                    frame: Cell::new(None),
                    order: Cell::new(self.joined.replace(self.joined.get() + 1)),
                    view: Cell::new(None),
                    layout: Cell::new(None),
                    lease: RefCell::default(),
                    prepare: RefCell::default(),
                    props: RefCell::default(),
                    props_listeners: RefCell::default(),
                    binding: RefCell::default(),
                    registrations: Cell::new(0),
                })
            })
            .clone()
    }

    /// Adds the part to the current frame, after those that joined before it.
    /// Parts without a key are numbered, so a second separator is `separator-2`.
    /// The same key twice is the same part, since a list lays out one of its
    /// rows twice to measure it.
    pub fn join(
        &self,
        slot: &'static str,
        key: &SharedString,
        view: EntityId,
        cx: &mut App,
    ) -> Rc<PartHandle> {
        let mut part = self.ensure(slot, key, cx);
        let mut copy = 1;
        while key.is_empty() && part.frame.get() == Some(self.frame.get()) {
            copy += 1;
            part = self.ensure(slot, &copy.to_string().into(), cx);
        }
        part.frame.set(Some(self.frame.get()));
        part.order.set(self.joined.replace(self.joined.get() + 1));
        part.view.set(Some(view));
        part
    }

    /// The part, if it is in the tree.
    pub fn get(&self, slot: &'static str, key: &str) -> Option<Rc<PartHandle>> {
        let part = self
            .elements
            .borrow()
            .get(&(slot, SharedString::from(key.to_owned())))?
            .clone();
        (self.rendered(&part) || part.is_connected()).then_some(part)
    }

    /// Binding a standalone part does not lay it out in the current frame.
    pub(crate) fn rendered(&self, handle: &PartHandle) -> bool {
        handle.frame.get() == Some(self.frame.get())
    }

    /// Standalone subscriptions can outlive a rendered row or precede its first frame.
    pub(crate) fn registered(&self, slot: SlotName) -> Vec<Rc<PartHandle>> {
        self.elements
            .borrow()
            .iter()
            .filter(|((name, _), handle)| *name == slot && handle.registrations.get() > 0)
            .map(|(_, handle)| handle.clone())
            .collect()
    }

    /// The parts of a slot in the tree, in the order they joined.
    pub fn all(&self, slot: &'static str) -> Vec<Rc<PartHandle>> {
        let frame = self.frame.get();
        let mut parts: Vec<_> = self
            .elements
            .borrow()
            .iter()
            .filter(|((name, _), part)| {
                *name == slot && (part.frame.get() == Some(frame) || part.is_connected())
            })
            .map(|(_, part)| part.clone())
            .collect();
        in_document_order(&mut parts);
        parts
    }

    /// Whether a focus handle belongs to one of the parts.
    pub fn own(&self, focus: &FocusHandle) -> bool {
        self.elements
            .borrow()
            .values()
            .any(|part| part.focus == *focus)
    }

    /// The first part of a slot in the current frame, or in the last one while
    /// none has joined yet. A part can read one that comes after it.
    pub fn first(&self, slot: &'static str) -> Option<Rc<PartHandle>> {
        let recent = self.frame.get().saturating_sub(1);
        self.elements
            .borrow()
            .iter()
            .filter(|((name, _), part)| {
                *name == slot && (part.frame.get() >= Some(recent) || part.is_connected())
            })
            .map(|(_, part)| part)
            .max_by_key(|part| (part.frame.get(), Reverse(part.order.get())))
            .cloned()
    }
}

/// A part's accessibility properties, as plain data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attrs {
    /// The declared accessibility role.
    pub role: Option<Role>,
    /// Native accessibility axis for oriented parts.
    pub orientation: Option<gpui::Orientation>,
    /// The upstream data-slot name, independent of the part key.
    pub slot: Option<SharedString>,
    /// The accessible name.
    pub label: Option<SharedString>,
    /// A longer explanation, after the name.
    pub description: Option<SharedString>,
    /// Minimum, maximum and optional current reading for native range roles.
    pub numeric_range: Option<(f64, f64, Option<f64>)>,
    /// The current value as text.
    pub value: Option<SharedString>,
    /// What shows while there is no value.
    pub placeholder: Option<SharedString>,
    /// Whether the popup or section it controls is open.
    pub expanded: Option<bool>,
    /// Whether it is selected.
    pub selected: Option<bool>,
    /// Whether it is checked.
    pub toggled: Option<Toggled>,
    /// Its place among its siblings, from 1.
    pub position_in_set: Option<usize>,
    /// How many siblings there are.
    pub size_of_set: Option<usize>,
    /// Whether it is the active item of an ancestor that has focus.
    pub active_descendant: bool,
    /// Whether the native accessibility node is unavailable.
    pub disabled: bool,
    /// Whether the control currently exposes a validation error.
    pub invalid: bool,
    /// Whether assistive technology should skip the node.
    pub hidden: bool,
    /// Whether the feed is changing.
    pub busy: bool,
    /// The node's current position in a sequence.
    pub current: Option<gpui::accesskit::AriaCurrent>,
}

/// Everything a slot's functions can read about one part.
#[derive(Debug)]
pub struct PartContext<P: Primitive, Props> {
    /// The instance the part belongs to.
    pub instance: Rc<PrimitiveInstance<P>>,
    /// The part's own props.
    pub props: Rc<Props>,
    /// The part's focus and bounds.
    pub handle: Rc<PartHandle>,
    /// What the elements around the part provide, such as the item it is in.
    pub around: Scope,
}

impl<P: Primitive, Props> Clone for PartContext<P, Props> {
    fn clone(&self) -> Self {
        Self {
            instance: self.instance.clone(),
            props: self.props.clone(),
            handle: self.handle.clone(),
            around: self.around.clone(),
        }
    }
}

impl<P: Primitive, Props: 'static> PartContext<P, Props> {
    // The GPUI listener may have been installed before a subsequent commit.
    fn for_event(&self) -> Self {
        self.instance.api();
        let mut context = self.clone();
        if let Some(props) = self.handle.props() {
            context.props = props;
        }
        context
    }
}

/// A press on a part: a click, a tap, or an assistive technology's activation.
#[derive(Debug)]
pub struct Press<'a> {
    /// The GPUI event, or `None` from assistive technology.
    pub event: Option<&'a ClickEvent>,
    /// How the press was made.
    pub source: ChangeSource,
}

/// Whether a part takes keyboard focus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focusable {
    /// It never takes focus.
    No,
    /// It takes focus from the component, and Tab skips it.
    Programmatic,
    /// Tab reaches it.
    Tab,
}

type PartAdjust<P, Props> = fn(
    &PartContext<P, Props>,
    AccessibleAction,
    Option<&gpui::accesskit::ActionData>,
    &mut Window,
    &mut App,
);
type Read<P, Props, V> = fn(&<P as Primitive>::State, &PartContext<P, Props>) -> V;
type Handler<P, Props, E> = fn(&PartContext<P, Props>, &E, &mut Window, &mut App);
type OnPress<P, Props> = fn(&PartContext<P, Props>, Press<'_>, &mut Window, &mut App);
type TouchRelease<P, Props> = fn(&PartContext<P, Props>, &Window, &App) -> bool;
type Bind<P, Props> = fn(&PartContext<P, Props>) -> Option<Subscription>;
type NativeBind<P, Props> = fn(&PartContext<P, Props>, &mut Window, &mut App) -> Subscription;
type Adjust = dyn Fn(AccessibleAction, Option<&gpui::accesskit::ActionData>, &mut Window, &mut App);
type Activate = Box<dyn FnMut(&mut Window, &mut App)>;

/// A typed handler for one of a slot's GPUI events.
#[derive(Debug)]
pub enum On<P: Primitive, Props> {
    /// Typed GPUI `KeyDown` listener.
    KeyDown(Handler<P, Props, KeyDownEvent>),
    /// Typed GPUI `KeyUp` listener.
    KeyUp(Handler<P, Props, KeyUpEvent>),
    /// Typed GPUI `CaptureKeyDown` listener.
    CaptureKeyDown(Handler<P, Props, KeyDownEvent>),
    /// Typed GPUI `MouseDown` listener.
    MouseDown(Handler<P, Props, MouseDownEvent>),
    /// Typed GPUI `MouseUp` listener.
    MouseUp(Handler<P, Props, MouseUpEvent>),
    /// Typed GPUI `MouseUpOut` listener.
    MouseUpOut(Handler<P, Props, MouseUpEvent>),
    /// Typed GPUI `MouseMove` listener.
    MouseMove(Handler<P, Props, MouseMoveEvent>),
    /// Typed GPUI `MouseDownOut` listener.
    MouseDownOut(Handler<P, Props, MouseDownEvent>),
}

/// An accessibility update evaluated against current state on every GPUI render.
#[derive(Debug)]
pub struct Live<P: Primitive, Props>(fn(&P::State, &PartContext<P, Props>, &mut Attrs));

/// Supplies the live fields of a slot. GPUI rebuilds the accessibility node each frame.
#[must_use]
pub fn live<P: Primitive, Props>(
    read: fn(&P::State, &PartContext<P, Props>, &mut Attrs),
) -> Live<P, Props> {
    Live(read)
}

/// One part of a component: its role, accessibility, state and events. It has
/// no styles and no element. An adapter renders it.
pub struct SlotDefinition<P: Primitive, Props, V> {
    pub(super) schema: PropSchema,
    pub(crate) key: fn(&Props) -> SharedString,
    requires_scope: fn(&PrimitiveInstance<P>, &Scope) -> bool,
    bind: Option<Bind<P, Props>>,
    track_connections: Option<fn(&P)>,
    pub(crate) native_bind: Option<NativeBind<P, Props>>,
    pub(crate) bind_rendered_text: bool,
    pub(super) asleep: Option<Bind<P, Props>>,
    connect: Option<fn(&PartHandle) -> Subscription>,
    external_files: Option<Handler<P, Props, gpui::ExternalPaths>>,
    external_drag: Option<Handler<P, Props, gpui::DragMoveEvent<gpui::ExternalPaths>>>,
    external_exit: Option<fn(&PartContext<P, Props>)>,
    name: &'static str,
    role: Option<Role>,
    #[cfg(debug_assertions)]
    checks: RoleChecks,
    state: Read<P, Props, V>,
    present: Option<Read<P, Props, bool>>,
    attrs: Read<P, Props, Attrs>,
    live: Option<Live<P, Props>>,
    selects: Vec<Selects<P, Props>>,
    focusable: Option<Read<P, Props, Focusable>>,
    scrolls: bool,
    occludes: bool,
    on: Vec<On<P, Props>>,
    pub(crate) adjust: Option<PartAdjust<P, Props>>,
    press: Option<OnPress<P, Props>>,
    touch_release: Option<TouchRelease<P, Props>>,
}

// The role and live accessibility attributes can depend on state. Check the
// merged result, including the final live values, once per problem per slot.
#[cfg(debug_assertions)]
#[derive(Default)]
struct RoleChecks {
    warned_role: Cell<bool>,
    first_role: OnceCell<Role>,
    roles: Option<&'static [Role]>,
    keys: Option<&'static [&'static str]>,
    reported: RefCell<std::collections::HashSet<(Role, &'static str)>>,
}

impl<P: Primitive, Props, V> std::fmt::Debug for SlotDefinition<P, Props, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SlotDefinition")
            .field("name", &self.name)
            .field("role", &self.role)
            .field("live", &self.live.is_some())
            .field("selections", &self.selects.len())
            .finish_non_exhaustive()
    }
}

macro_rules! events {
    ($($(#[$doc:meta])* $name:ident => $variant:ident($event:ty);)*) => {
        $($(#[$doc])*
        #[must_use]
        pub fn $name(self, handler: Handler<P, Props, $event>) -> Self {
            self.on(On::$variant(handler))
        })*
    };
}

impl<P: Primitive, Props: 'static, V> SlotDefinition<P, Props, V> {
    /// Names a part and reads the state that its styles and children see.
    pub fn new(name: &'static str, state: Read<P, Props, V>) -> Self {
        Self {
            name,
            role: None,
            #[cfg(debug_assertions)]
            checks: RoleChecks::default(),
            state,
            present: None,
            schema: PropSchema::default(),
            key: |_| SharedString::default(),
            requires_scope: |_, _| true,
            bind: None,
            track_connections: None,
            native_bind: None,
            bind_rendered_text: false,
            asleep: None,
            connect: None,
            external_files: None,
            external_drag: None,
            external_exit: None,
            attrs: |_, _| Attrs::default(),
            live: None,
            selects: Vec::new(),
            focusable: None,
            scrolls: false,
            occludes: false,
            on: Vec::new(),
            adjust: None,
            press: None,
            touch_release: None,
        }
    }

    /// The part's accessibility role. Without one, GPUI gives it no node.
    #[must_use]
    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// Lists the roles an attribute reader may choose as the state changes.
    /// Development builds check the final role against this list.
    #[must_use]
    #[cfg_attr(not(debug_assertions), allow(unused_mut, unused_variables))]
    pub fn roles(mut self, roles: &'static [Role]) -> Self {
        #[cfg(debug_assertions)]
        {
            self.checks.roles = Some(roles);
        }
        self
    }

    /// Declares keys handled by this slot. An empty list delegates keyboard
    /// handling to another part, such as a combobox's editor.
    #[must_use]
    #[cfg_attr(not(debug_assertions), allow(unused_mut, unused_variables))]
    pub fn keys(mut self, keys: &'static [&'static str]) -> Self {
        #[cfg(debug_assertions)]
        {
            self.checks.keys = Some(keys);
        }
        self
    }

    /// Whether the part's element exists.
    #[must_use]
    pub fn present(mut self, present: Read<P, Props, bool>) -> Self {
        self.present = Some(present);
        self
    }

    /// The part's accessibility properties.
    #[must_use]
    pub fn attrs(mut self, attrs: Read<P, Props, Attrs>) -> Self {
        self.attrs = attrs;
        self
    }

    /// Attaches a live update to the slot's accessibility attributes.
    #[must_use]
    pub fn live(mut self, update: Live<P, Props>) -> Self {
        self.live = Some(update);
        self
    }

    /// Restricts subscriptions for one state field. Other fields are heard in full.
    #[must_use]
    pub fn selects(mut self, selection: Selects<P, Props>) -> Self {
        self.selects.retain(|old| old.key != selection.key);
        self.selects.push(selection);
        self
    }

    /// Whether the part takes keyboard focus.
    #[must_use]
    pub fn focusable(mut self, focusable: Read<P, Props, Focusable>) -> Self {
        self.focusable = Some(focusable);
        self
    }

    pub(crate) fn has_focus_policy(&self) -> bool {
        self.focusable.is_some()
    }

    /// Lets the API read and set the part's scroll position.
    #[must_use]
    pub fn scrolls(mut self) -> Self {
        self.scrolls = true;
        self
    }

    /// Keeps what is behind the part from hearing the pointer.
    #[must_use]
    pub fn occludes(mut self) -> Self {
        self.occludes = true;
        self
    }

    /// Handles a click, a tap, and an assistive technology's activation.
    #[must_use]
    pub fn press(
        mut self,
        press: fn(&PartContext<P, Props>, Press<'_>, &mut Window, &mut App),
    ) -> Self {
        self.press = Some(press);
        self
    }

    // GPUI sends the synthesized mouse down and up of a tap in a single
    // dispatch. The focus-on-down handler sets prevent_default to keep a
    // focusable ancestor from taking focus. The flag remains set at release.
    #[must_use]
    pub(crate) fn press_after_touch_focus(self) -> Self {
        self.press_after_touch_down(|part, window, _| part.handle.focus().is_focused(window))
    }

    /// Accepts a synthesized tap after the part kept focus on its own control.
    #[must_use]
    pub(crate) fn press_after_touch_down(mut self, allow: TouchRelease<P, Props>) -> Self {
        self.touch_release = Some(allow);
        self
    }

    /// Declares the properties this slot accepts.
    #[must_use]
    pub fn props(mut self, schema: PropSchema) -> Self {
        self.schema = schema;
        self
    }

    pub(crate) fn uses_id(&self) -> bool {
        matches!(
            self.schema.id,
            Some(super::PropSpec::Kind(super::PropKind::Id))
        )
    }

    /// Reads the slot value as text when no explicit id was supplied.
    #[must_use]
    pub fn key(mut self, key: fn(&Props) -> SharedString) -> Self {
        self.key = key;
        self
    }

    /// Requires the enclosing part that supplies this slot's input.
    #[must_use]
    pub fn requires_scope(mut self, check: fn(&PrimitiveInstance<P>, &Scope) -> bool) -> Self {
        self.requires_scope = check;
        self
    }

    /// Reads the public state with the supplied render props.
    #[must_use]
    pub fn state(&self, part: &PartContext<P, Props>) -> V {
        (self.state)(&part.instance.get(), part)
    }

    /// Attaches a typed event handler.
    #[must_use]
    pub fn on(mut self, handler: On<P, Props>) -> Self {
        self.on.push(handler);
        self
    }

    /// Runs when this part is bound and the API is awake.
    #[must_use]
    pub fn bind(mut self, run: Bind<P, Props>) -> Self {
        self.bind = Some(run);
        self
    }

    // Standalone bindings have no root render to collect the connected set.
    pub(crate) fn track_connections(mut self, sync: fn(&P)) -> Self {
        self.track_connections = Some(sync);
        self
    }

    pub(crate) fn bind_rendered_text(mut self) -> Self {
        self.bind_rendered_text = true;
        self
    }

    pub(crate) fn bind_native(mut self, run: NativeBind<P, Props>) -> Self {
        self.native_bind = Some(run);
        self
    }

    pub(crate) fn external_files(mut self, run: Handler<P, Props, gpui::ExternalPaths>) -> Self {
        self.external_files = Some(run);
        self
    }

    pub(crate) fn external_drag(
        mut self,
        run: Handler<P, Props, gpui::DragMoveEvent<gpui::ExternalPaths>>,
    ) -> Self {
        self.external_drag = Some(run);
        self
    }

    pub(crate) fn external_exit(mut self, run: fn(&PartContext<P, Props>)) -> Self {
        self.external_exit = Some(run);
        self
    }

    /// Runs at binding time even before the API is initialized.
    #[must_use]
    pub fn asleep(mut self, run: Bind<P, Props>) -> Self {
        self.asleep = Some(run);
        self
    }

    /// Supplies a standalone connection to an element.
    #[must_use]
    pub fn connect(mut self, run: fn(&PartHandle) -> Subscription) -> Self {
        self.connect = Some(run);
        self
    }

    #[cfg(debug_assertions)]
    fn report(&self, role: Role, problem: &'static str) {
        if self.checks.reported.borrow_mut().insert((role, problem)) {
            super::warn(
                format_args!(
                    "the \"{}\" part has role {role:?}, which {problem}",
                    self.name
                ),
                Some((P::LABEL, None)),
            );
        }
    }

    #[cfg(debug_assertions)]
    pub(super) fn check_declaration(&self) {
        if let Some(role) = self.role {
            self.check_needs(role);
        } else if let Some(roles) = self.checks.roles {
            if roles.is_empty() {
                self.report_missing_roles();
            }
            for &role in roles {
                self.check_needs(role);
            }
        }
    }

    #[cfg(debug_assertions)]
    fn report_missing_roles(&self) {
        if !self.checks.warned_role.replace(true) {
            super::warn(
                format_args!(
                    "the \"{}\" part picks its role from state, so its slot lists every role it can pick in `roles`.",
                    self.name
                ),
                Some((P::LABEL, None)),
            );
        }
    }

    // foundation/kernel/roles.ts. GPUI represents text boxes and editable
    // comboboxes with separate AccessKit roles.
    #[cfg(debug_assertions)]
    fn check_needs(&self, role: Role) {
        let press = matches!(
            role,
            Role::Button
                | Role::CheckBox
                | Role::Link
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::MenuItemRadio
                | Role::ListBoxOption
                | Role::RadioButton
                | Role::Switch
                | Role::Tab
                | Role::TreeItem
        );
        let focus = press
            || matches!(
                role,
                Role::ComboBox
                    | Role::EditableComboBox
                    | Role::GridCell
                    | Role::SearchInput
                    | Role::Slider
                    | Role::SpinButton
                    | Role::TextInput
                    | Role::MultilineTextInput
            );
        let keys = matches!(
            role,
            Role::ComboBox
                | Role::EditableComboBox
                | Role::Grid
                | Role::ListBox
                | Role::Menu
                | Role::MenuBar
                | Role::RadioGroup
                | Role::Slider
                | Role::SpinButton
                | Role::TabList
                | Role::Toolbar
                | Role::Tree
                | Role::TreeGrid
        );
        if focus && !self.has_focus_policy() {
            self.report(role, "needs a focus policy");
        }
        if press && self.press.is_none() {
            self.report(role, "needs a press handler");
        }
        if keys && self.checks.keys.is_none() {
            self.report(
                role,
                "needs its keyboard handling declared with keys and on_key_down, or delegated with keys(&[])",
            );
        }
        if self.checks.keys.is_some_and(|keys| !keys.is_empty())
            && !self
                .on
                .iter()
                .any(|h| matches!(h, On::KeyDown(_) | On::CaptureKeyDown(_)))
        {
            self.report(
                role,
                "lists keys but has no keydown handler (on_key_down or capture_key_down)",
            );
        }
    }

    #[cfg(debug_assertions)]
    fn check_attrs(&self, attrs: &Attrs) {
        let Some(role) = attrs.role else { return };
        // An attrs reader can also return a constant role. GPUI exposes no
        // distinction until the same registered slot yields a second role.
        if self.role.is_none()
            && self.checks.roles.is_none()
            && *self.checks.first_role.get_or_init(|| role) != role
        {
            self.report_missing_roles();
        }
        if self
            .checks
            .roles
            .is_some_and(|roles| !roles.is_empty() && !roles.contains(&role))
        {
            self.report(role, "is absent from the declared roles");
        }
        // Required states in foundation/kernel/roles.ts. GPUI exposes these
        // explicitly, including false toggles and the zero value of a range.
        match role {
            Role::CheckBox
            | Role::MenuItemCheckBox
            | Role::MenuItemRadio
            | Role::RadioButton
            | Role::Switch
                if attrs.toggled.is_none() =>
            {
                self.report(role, "needs aria-checked (set toggled in attrs or live)")
            }
            Role::ComboBox | Role::EditableComboBox if attrs.expanded.is_none() => {
                self.report(role, "needs aria-expanded (set expanded in attrs or live)")
            }
            Role::ListBoxOption | Role::Tab if attrs.selected.is_none() => {
                self.report(role, "needs aria-selected (set selected in attrs or live)")
            }
            Role::Meter | Role::Slider
                if attrs.numeric_range.and_then(|(_, _, now)| now).is_none() =>
            {
                self.report(
                    role,
                    "needs aria-valuenow (set the current numeric_range value in attrs or live)",
                )
            }
            Role::Group | Role::GenericContainer if attrs.orientation.is_some() => {
                self.report(role, "does not take aria-orientation")
            }
            _ => {}
        }
        if attrs.label.is_some()
            && matches!(
                role,
                Role::GenericContainer
                    | Role::Caption
                    | Role::Code
                    | Role::ContentDeletion
                    | Role::ContentInsertion
                    | Role::Emphasis
                    | Role::Paragraph
                    | Role::Strong
            )
        {
            self.report(role, "does not take an accessible name (aria-label)");
        }
    }

    fn read_attrs(&self, state: &P::State, part: &PartContext<P, Props>) -> Attrs {
        let mut attrs = (self.attrs)(state, part);
        #[cfg(debug_assertions)]
        let duplicate_role = self.role.is_some() && attrs.role.is_some();
        if let Some(live) = &self.live {
            (live.0)(state, part, &mut attrs);
        }
        attrs.slot = Some(part_name::<P>(self.name, ""));
        attrs.role = self.role.or(attrs.role);
        #[cfg(debug_assertions)]
        {
            self.check_attrs(&attrs);
            if duplicate_role && !self.checks.warned_role.replace(true) {
                super::warn(
                    format_args!(
                        "the \"{}\" part declares its role, and its `attrs` writes one too. Leave `role` out of `attrs`.",
                        self.name
                    ),
                    Some((P::LABEL, Some(part.instance.id()))),
                );
            }
        }
        attrs
    }

    events! {
        /// Handles a key while the part or something inside it has focus. Skipped
        /// when the app's own handler called `prevent_default`.
        on_key_down => KeyDown(KeyDownEvent);
        /// Handles a key coming up while the part or something inside it has focus.
        on_key_up => KeyUp(KeyUpEvent);
        /// Handles a key before anything inside the part sees it.
        capture_key_down => CaptureKeyDown(KeyDownEvent);
        /// Handles the primary mouse button going down on the part.
        on_mouse_down => MouseDown(MouseDownEvent);
        /// Handles the primary mouse button going up on the part.
        on_mouse_up => MouseUp(MouseUpEvent);
        /// Handles the primary mouse button going up outside the part.
        on_mouse_up_out => MouseUpOut(MouseUpEvent);
        /// Handles the pointer moving over the part.
        on_mouse_move => MouseMove(MouseMoveEvent);
        /// Handles the mouse going down outside the part.
        on_mouse_down_out => MouseDownOut(MouseDownEvent);
    }

    /// The part's name within the component.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Resolves the slot for one part. `None` when the part isn't present.
    #[must_use]
    pub(crate) fn part(&self, context: &PartContext<P, Props>) -> Option<RenderedPart<V>> {
        if !(self.requires_scope)(&context.instance, &context.around) {
            return None;
        }
        let state = context.instance.store().get();
        self.present
            .is_none_or(|read| read(&state, context))
            .then(|| {
                let focus = match self
                    .focusable
                    .map_or(Focusable::No, |read| read(&state, context))
                {
                    Focusable::No => None,
                    focusable => Some((context.handle.focus.clone(), focusable == Focusable::Tab)),
                };
                let attrs = self.read_attrs(&state, context);
                RenderedPart {
                    name: part_name::<P>(self.name, &context.handle.key),
                    attrs,
                    state: (self.state)(&state, context),
                    focus,
                    scroll: self.scrolls.then(|| context.handle.scroll.clone()),
                    handlers: self.handlers(context),
                }
            })
    }

    /// Both native rendering and the public handler set dispatch through
    /// these callbacks. Each event resolves the current props at call time.
    fn handlers(&self, context: &PartContext<P, Props>) -> Handlers {
        let mut pointer = PointerHandlers::default();
        let mut attach: Vec<Attach> = Vec::new();
        if self.occludes {
            attach.push(Box::new(|i| i.occlude_mouse()));
        }
        if let Some(run) = self.external_files {
            let context = context.clone();
            attach.push(Box::new(move |i| {
                i.on_drop(move |event: &gpui::ExternalPaths, window, cx| {
                    if !window.default_prevented() {
                        run(&context.for_event(), event, window, cx);
                    }
                });
            }));
        }
        if let Some(run) = self.external_drag {
            let context = context.clone();
            attach.push(Box::new(move |i| {
                i.on_drag_move(move |event, window, cx| {
                    run(&context.for_event(), event, window, cx);
                });
            }));
        }
        if let Some(run) = self.external_exit {
            let context = context.clone();
            attach.push(Box::new(move |i| {
                i.on_file_drop_exit(move |_, _, _| run(&context.for_event()));
            }));
        }
        for on in &self.on {
            let context = context.clone();
            attach.push(match *on {
                On::KeyDown(run) => Box::new(move |i| {
                    i.on_key_down(move |event, window, cx| {
                        if !window.default_prevented() {
                            run(&context.for_event(), event, window, cx)
                        }
                    })
                }),
                On::KeyUp(run) => Box::new(move |i| {
                    i.on_key_up(move |event, window, cx| {
                        if !window.default_prevented() {
                            run(&context.for_event(), event, window, cx)
                        }
                    })
                }),
                On::CaptureKeyDown(run) => Box::new(move |i| {
                    i.capture_key_down(move |event, window, cx| {
                        run(&context.for_event(), event, window, cx)
                    })
                }),
                On::MouseDown(run) => {
                    pointer.down.push(Box::new(move |e, w, cx| {
                        run(&context.for_event(), e, w, cx)
                    }));
                    continue;
                }
                On::MouseUp(run) => {
                    pointer.up.push(Box::new(move |e, w, cx| {
                        run(&context.for_event(), e, w, cx)
                    }));
                    continue;
                }
                On::MouseMove(run) => {
                    pointer.movement.push(Box::new(move |e, w, cx| {
                        run(&context.for_event(), e, w, cx)
                    }));
                    continue;
                }
                On::MouseUpOut(run) => Box::new(move |i| {
                    i.on_mouse_up_out(MouseButton::Left, move |event, window, cx| {
                        run(&context.for_event(), event, window, cx)
                    })
                }),
                On::MouseDownOut(run) => Box::new(move |i| {
                    i.on_mouse_down_out(move |event, window, cx| {
                        run(&context.for_event(), event, window, cx)
                    })
                }),
            });
        }
        let click = self.press.map(|press| {
            let context = context.clone();
            let touch_release = self.touch_release;
            Rc::new(
                move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let tap = touch_release.is_some()
                        && matches!(event, ClickEvent::Mouse(_))
                        && window.last_input_was_touch();
                    let part = context.for_event();
                    if window.default_prevented()
                        && !(tap && touch_release.is_some_and(|allow| allow(&part, window, cx)))
                    {
                        return;
                    }
                    let source = match event {
                        ClickEvent::Mouse(_) if tap => ChangeSource::Touch,
                        ClickEvent::Mouse(_) => ChangeSource::Mouse,
                        ClickEvent::Touch(_) => ChangeSource::Touch,
                        ClickEvent::Keyboard(_) => ChangeSource::Keyboard,
                    };
                    let event = Some(event);
                    press(&part, Press { event, source }, window, cx)
                },
            ) as Rc<Click>
        });
        Handlers {
            handle: context.handle.clone(),
            role: self.role,
            click,
            pointer,
            attach,
            adjust: self.adjust.map(|adjust| {
                let part = context.clone();
                Rc::new(
                    move |action,
                          data: Option<&gpui::accesskit::ActionData>,
                          window: &mut Window,
                          cx: &mut App| {
                        adjust(&part.for_event(), action, data, window, cx)
                    },
                ) as Rc<Adjust>
            }),
            a11y_press: self.press.map(|press| {
                let context = context.clone();
                Box::new(move |window: &mut Window, cx: &mut App| {
                    let source = ChangeSource::Virtual;
                    press(
                        &context.for_event(),
                        Press {
                            event: None,
                            source,
                        },
                        window,
                        cx,
                    )
                }) as Activate
            }),
        }
    }
}

/// `select-trigger`, or `select-item-viewer` for a part with a key. The root's
/// is the component's own name.
pub(crate) fn part_name<P: Primitive>(slot: &str, key: &str) -> SharedString {
    if slot == "root" && key.is_empty() {
        P::NAME.into()
    } else if slot == "root" {
        // A group can own multiple keyed roots, for example one per radio.
        format!("{}-{key}", P::NAME).into()
    } else if key.is_empty() {
        format!("{}-{slot}", P::NAME).into()
    } else {
        format!("{}-{slot}-{key}", P::NAME).into()
    }
}

type Attach = Box<dyn FnOnce(&mut Interactivity)>;
type PointerHandler<E> = Box<dyn Fn(&E, &mut Window, &mut App)>;
type Click = dyn Fn(&ClickEvent, &mut Window, &mut App);

#[derive(Default)]
pub(crate) struct PointerHandlers {
    down: Vec<PointerHandler<MouseDownEvent>>,
    up: Vec<PointerHandler<MouseUpEvent>>,
    movement: Vec<PointerHandler<MouseMoveEvent>>,
}

// GPUI bubbles in reverse registration order. If the app installs listeners
// before the instance is known, reserve their slot's place and fill it at mount.
pub(crate) type LatePointer = Rc<OnceCell<PointerHandlers>>;

impl PointerHandlers {
    pub(crate) fn attach(target: &mut Interactivity, late: &LatePointer) {
        macro_rules! listen {
            ($method:ident, $field:ident $(,$button:expr)?) => {
                if late.get().is_none_or(|pointer|!pointer.$field.is_empty()){
                    let late=late.clone();
                    target.$method($($button,)? move |event,window,cx|{
                        if let Some(pointer)=late.get(){
                            for run in &pointer.$field {
                                if !window.default_prevented(){run(event,window,cx);}
                            }
                        }
                    });
                }
            };
        }
        listen!(on_mouse_down, down, MouseButton::Left);
        listen!(on_mouse_up, up, MouseButton::Left);
        listen!(on_mouse_move, movement);
    }
}

/// Native event, click and accessibility handlers for one part.
#[must_use]
pub struct Handlers {
    handle: Rc<PartHandle>,
    role: Option<Role>,
    click: Option<Rc<Click>>,
    pointer: PointerHandlers,
    attach: Vec<Attach>,
    adjust: Option<Rc<Adjust>>,
    a11y_press: Option<Activate>,
}

impl std::fmt::Debug for Handlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handlers")
            .field("activation", &self.a11y_press.is_some())
            .finish_non_exhaustive()
    }
}

impl Handlers {
    /// Attaches handlers to a host that manages its own focus. Bind button
    /// handlers to the keyboard target itself. GPUI doesn't expose the host's
    /// focus handle here to distinguish events bubbling from a nested control.
    pub fn apply<E: InteractiveElement>(self, element: Stateful<E>) -> Stateful<E>
    where
        Stateful<E>: StatefulInteractiveElement,
    {
        let role = self.role;
        self.apply_with_role(element, role, false)
    }

    fn apply_with_role<E: InteractiveElement>(
        self,
        mut element: Stateful<E>,
        role: Option<Role>,
        tracks_part_focus: bool,
    ) -> Stateful<E>
    where
        Stateful<E>: StatefulInteractiveElement,
    {
        if !self.pointer.down.is_empty()
            || !self.pointer.up.is_empty()
            || !self.pointer.movement.is_empty()
        {
            PointerHandlers::attach(
                element.interactivity(),
                &Rc::new(OnceCell::from(self.pointer)),
            );
        }
        for attach in self.attach {
            attach(element.interactivity());
        }
        if let Some(click) = self.click {
            if role == Some(Role::Button) {
                let press = click.clone();
                let handle = self.handle;
                element
                    .interactivity()
                    .on_key_down(move |event, window, cx| {
                        let stroke = &event.keystroke;
                        if stroke.key != "enter"
                            || stroke.modifiers.modified()
                            || window.default_prevented()
                            || (tracks_part_focus && !handle.focus.is_focused(window))
                        {
                            return;
                        }
                        if !event.is_held {
                            let event = ClickEvent::Keyboard(gpui::KeyboardClickEvent {
                                button: gpui::KeyboardButton::Enter,
                                bounds: handle.bounds().unwrap_or_default(),
                            });
                            press(&event, window, cx);
                        }
                        // A renderer-owned button consumes Enter (including Web's
                        // line break). A shared host runs all its bindings in order.
                        if tracks_part_focus {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
            }
            element.interactivity().on_click(move |event, window, cx| {
                // GPUI synthesizes both clicks on release, even without a role.
                if let ClickEvent::Keyboard(key) = event
                    && matches!(
                        (role, key.button),
                        (None, _)
                            | (Some(Role::Link), gpui::KeyboardButton::Space)
                            | (Some(Role::Button), gpui::KeyboardButton::Enter)
                    )
                {
                    return;
                }
                click(event, window, cx);
            });
        }
        if let Some(adjust) = self.adjust {
            for action in [
                AccessibleAction::Increment,
                AccessibleAction::Decrement,
                AccessibleAction::SetValue,
            ] {
                let adjust = adjust.clone();
                element = element.on_a11y_action(action, move |data, window, cx| {
                    adjust(action, data, window, cx)
                });
            }
        }
        if let Some(mut press) = self.a11y_press {
            element = element.on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                press(window, cx)
            });
        }
        element
    }
}

/// One part of this frame: its state, and the props its element takes.
pub(crate) struct RenderedPart<V> {
    name: SharedString,
    attrs: Attrs,
    state: V,
    focus: Option<(FocusHandle, bool)>,
    scroll: Option<ScrollHandle>,
    handlers: Handlers,
}

impl<V> std::fmt::Debug for RenderedPart<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderedPart")
            .field("name", &self.name)
            .field("attrs", &self.attrs)
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .finish_non_exhaustive()
    }
}

impl<V> RenderedPart<V> {
    pub(crate) fn is_interactive(&self) -> bool {
        self.focus.is_some()
            || self.handlers.click.is_some()
            || matches!(
                self.attrs.role,
                Some(Role::Button | Role::Link | Role::Label)
            )
    }

    /// The state that styles and children see.
    pub(crate) fn state(&self) -> &V {
        &self.state
    }

    /// The part's accessibility properties.
    #[cfg(test)]
    pub(crate) fn attrs(&self) -> &Attrs {
        &self.attrs
    }

    /// Splits the part into its state and the props for its element.
    pub(crate) fn into_props(
        self,
        id: Option<ElementId>,
        children: Vec<AnyElement>,
    ) -> (V, PartProps) {
        let props = PartProps {
            #[cfg(debug_assertions)]
            lease: Weak::new(),
            id: id.unwrap_or_else(|| ElementId::Name(self.name.clone())),
            name: self.name,
            attrs: self.attrs,
            focus: self.focus,
            scroll: self.scroll,
            controls: None,
            handlers: self.handlers,
            children,
        };
        (self.state, props)
    }
}

/// What a part puts on its element: identity, role, accessibility, focus,
/// events and children. A `render` function applies it to the app's element.
#[must_use = "a part does nothing until its props are applied to an element"]
pub struct PartProps {
    #[cfg(debug_assertions)]
    pub(crate) lease: Weak<Lease>,
    id: ElementId,
    name: SharedString,
    attrs: Attrs,
    pub(crate) focus: Option<(FocusHandle, bool)>,
    pub(crate) scroll: Option<ScrollHandle>,
    pub(crate) controls: Option<crate::platform::ControlTarget>,
    handlers: Handlers,
    children: Vec<AnyElement>,
}

impl std::fmt::Debug for PartProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PartProps")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("attrs", &self.attrs)
            .field("focus", &self.focus)
            .field("scroll", &self.scroll)
            .finish_non_exhaustive()
    }
}

impl PartProps {
    /// The part's accessibility properties, to read or replace.
    pub fn attrs_mut(&mut self) -> &mut Attrs {
        &mut self.attrs
    }

    pub(crate) fn id(&self) -> &ElementId {
        &self.id
    }

    /// Takes the children, to place them elsewhere in the app's element.
    pub fn take_children(&mut self) -> Vec<AnyElement> {
        std::mem::take(&mut self.children)
    }

    /// Leaves out the mouse handlers, for an element that already has them.
    pub(crate) fn defer_pointer(mut self, late: Option<LatePointer>) -> Self {
        if let Some(late) = late {
            let _ = late.set(std::mem::take(&mut self.handlers.pointer));
        }
        self
    }

    /// Makes `element` this part. Add mouse listeners to what it returns, not
    /// to `element`, and they run before the part's own, which `prevent_default`
    /// then skips.
    pub fn apply<E: InteractiveElement + ParentElement>(self, mut element: E) -> Stateful<E>
    where
        Stateful<E>: StatefulInteractiveElement + ParentElement,
    {
        if let Some((focus, tab_stop)) = self.focus {
            element = element.track_focus(&focus.tab_stop(tab_stop));
        }
        let name = self.name;
        let mut element = element.debug_selector(|| name.to_string()).id(self.id);
        if let Some(scroll) = &self.scroll {
            element = element.track_scroll(scroll);
        }
        if let Some(role) = self.attrs.role {
            element = element.role(role);
        }
        let mut element = self
            .handlers
            .apply_with_role(element, self.attrs.role, true);
        let attrs = self.attrs;
        #[cfg(debug_assertions)]
        if let Some(lease) = self.lease.upgrade() {
            lease.hidden.set(attrs.hidden);
            lease
                .unnamed
                .set(attrs.label.as_ref().is_none_or(|s| s.trim().is_empty()));
        }
        if let Some(axis) = attrs.orientation {
            element = element.aria_orientation(axis);
        }
        if let Some(label) = attrs.label {
            element = element.aria_label(label);
        }
        if let Some(description) = attrs.description {
            element = element.aria_description(description);
        }
        if let Some((min, max, now)) = attrs.numeric_range {
            element = element
                .aria_min_numeric_value(min)
                .aria_max_numeric_value(max);
            if let Some(value) = now {
                element = element.aria_numeric_value(value);
            }
        }
        if let Some(value) = attrs.value {
            element = element.aria_value(value);
        }
        if let Some(placeholder) = attrs.placeholder {
            element = element.aria_placeholder(placeholder);
        }
        if let Some(expanded) = attrs.expanded {
            element = element.aria_expanded(expanded);
        }
        if let Some(selected) = attrs.selected {
            element = element.aria_selected(selected);
        }
        if let Some(toggled) = attrs.toggled {
            element = element.aria_toggled(toggled);
        }
        if let Some(position) = attrs.position_in_set {
            element = element.aria_position_in_set(position);
        }
        if let Some(size) = attrs.size_of_set {
            element = element.aria_size_of_set(size);
        }
        if attrs.active_descendant {
            element = element.aria_active_descendant();
        }
        let controls = self.controls;
        if attrs.disabled
            || attrs.invalid
            || attrs.hidden
            || attrs.busy
            || attrs.current.is_some()
            || controls.is_some()
        {
            element = element.a11y_synthetic_children(move |builder| {
                let node = builder.parent_node();
                if attrs.disabled {
                    node.set_disabled();
                }
                if attrs.invalid {
                    node.set_invalid(gpui::accesskit::Invalid::True);
                }
                if attrs.hidden {
                    node.set_hidden();
                }
                if attrs.busy {
                    node.set_busy();
                }
                if let Some(current) = attrs.current {
                    node.set_aria_current(current);
                }
                if let Some(controls) = &controls {
                    controls.link(node);
                }
            });
        }
        element.children(self.children)
    }
}

mod api;
pub use api::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
#[path = "part/tests.rs"]
mod tests;
