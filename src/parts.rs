//! The GPUI adapter. It renders a [`Primitive`]'s slots as elements an app
//! composes, styles and reorders, and gives them no style of its own.
//!
//! A part finds its root through a [`Scope`], so it can sit anywhere below the
//! root: inside plain elements, the app's own components and views, deferred
//! popups and virtualized lists.

use crate::kernel::{
    Attrs, Controller, LatePointer, Lease, PartContext, PartHandle, PartProps, PointerHandlers,
    Primitive, PrimitiveInstance, Scope, SlotDefinition, commit,
};
use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, Empty, GlobalElementId, InspectorElementId,
    InteractiveElement, Interactivity, IntoElement, LayoutId, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement, StyleRefinement, Styled, Window, div,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::{Rc, Weak},
    sync::Arc,
};

/// Elements that provide a [`Scope`] to what is inside them.
pub trait Provide: Sized {
    /// An element that lays out as `child` and provides this scope to everything
    /// in it. GPUI lays out, prepaints and paints a tree in three passes, and
    /// builds some elements only in the second, such as a list's rows, so the
    /// scope is current in all three.
    fn wrap(self, child: impl IntoElement) -> AnyElement;
}

// GPUI clicks bubble without a target or ancestor path. Like Label, keep
// weak references to the parts inside the field so a nested action owns its
// press even when the action removes itself before the parent handles it.
#[derive(Debug, Default)]
pub(crate) struct FieldSurroundings(crate::foundation::forms::Members<PartHandle>);

impl FieldSurroundings {
    pub(crate) fn register(scope: &Scope, handle: &Rc<PartHandle>) {
        if let Some(inside) = scope.find::<Self>() {
            inside.0.join(handle);
        }
    }

    pub(crate) fn pressed(&self, press: &crate::kernel::Press<'_>) -> bool {
        let at = match press.event {
            // A direct accessibility activation has no pointer target.
            None | Some(gpui::ClickEvent::Keyboard(_)) => return true,
            Some(event) => event.position(),
        };
        !self.0.live().iter().any(|part| {
            part.is_connected() && part.bounds().is_some_and(|bounds| bounds.contains(&at))
        })
    }
}

impl Provide for Scope {
    fn wrap(self, child: impl IntoElement) -> AnyElement {
        wrap(self, child, None, Vec::new())
    }
}

// GPUI can test ancestry but cannot enumerate a row's focusable descendants.
// Retain disabled controls in their original positions across a reorder.
#[derive(Default)]
pub(crate) struct FocusChildren(crate::foundation::forms::Members<PartHandle>);

impl FocusChildren {
    pub(crate) fn controls(&self) -> Vec<Rc<PartHandle>> {
        let mut controls = self.0.live();
        controls.retain(|part| part.is_connected());
        controls
    }
}

/// Wrap the content of a native move handle to preserve the position of a
/// focused SDK control when the row is rendered with new controls.
impl Provide for Rc<PartHandle> {
    fn wrap(self, child: impl IntoElement) -> AnyElement {
        let controls = self.focus_children.get_or_init(Default::default);
        Scope::current().with(controls.clone()).wrap(child)
    }
}

// Inert subtrees can still paint (for example a partially visible slide).
pub(crate) struct SkipTabStops;

// Native bindTabStop. GPUI's tab map is private and includes descendants
// only when they paint. Count their painted lifetimes in the nearest region,
// so a cached view keeps its stop but a hidden or clipped view loses it.
#[derive(Default)]
struct TabRegion {
    stops: usize,
}

pub(crate) fn paint_tab_stop(window: &mut Window, cx: &mut App) {
    if Scope::current().find::<SkipTabStops>().is_some() {
        return;
    }
    let Some(region) = Scope::current().find::<gpui::Entity<TabRegion>>() else {
        return;
    };
    window.use_keyed_state(("tab-member", region.entity_id()), cx, |_, cx| {
        region.update(cx, |region, cx| {
            region.stops += 1;
            if region.stops == 1 {
                let id = cx.entity_id();
                cx.defer(move |cx| cx.notify(id));
            }
        });
        let region = region.downgrade();
        cx.on_release(move |_: &mut (), cx| {
            let _ = region.update(cx, |region, cx| {
                region.stops -= 1;
                if region.stops == 0 {
                    cx.notify();
                }
            });
        })
        .detach();
    });
}

// GPUI exposes no target on a captured mouse event. Record the hitboxes
// of focusable parts so a layer can recognize a control even when it
// prevents the default focus transfer. Element state follows cached views
// and drops when the part leaves the painted tree.
struct FocusHit {
    window: gpui::WindowId,
    hit: RefCell<gpui::Hitbox>,
}

#[derive(Default)]
struct FocusHits(Vec<Weak<FocusHit>>);
impl gpui::Global for FocusHits {}

pub(crate) fn track_focus_hit(
    id: &GlobalElementId,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    window.with_element_state(id, |old: Option<Rc<FocusHit>>, window| {
        let hit = window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal);
        if let Some(old) = old {
            old.hit.replace(hit);
            return ((), old);
        }
        let current = Rc::new(FocusHit {
            window: window.window_handle().window_id(),
            hit: RefCell::new(hit),
        });
        let hits = &mut cx.default_global::<FocusHits>().0;
        if hits.len() == hits.capacity() {
            hits.retain(|hit| hit.strong_count() != 0);
        }
        hits.push(Rc::downgrade(&current));
        ((), current)
    });
}

pub(crate) fn hits_focusable_part(at: gpui::Point<Pixels>, window: &Window, cx: &App) -> bool {
    let Some(hits) = cx.try_global::<FocusHits>() else {
        return false;
    };
    hits.0.iter().filter_map(Weak::upgrade).any(|part| {
        let hit = part.hit.borrow();
        part.window == window.window_handle().window_id()
            && hit.bounds.contains(&at)
            && hit.is_hovered_at(at, window)
    })
}

/// Wraps a root or a part. `handles` are measured, and stay mounted for as long
/// as GPUI keeps the element's state, which needs an ID.
pub(crate) fn wrap(
    scope: Scope,
    child: impl IntoElement,
    id: Option<ElementId>,
    handles: Vec<Rc<PartHandle>>,
) -> AnyElement {
    wrap_at(scope, child, id, handles, (0., 0.), None).into_any_element()
}

/// Controls implemented by native views have no `PartHandle`. Record their
/// position during the same prepaint walk without adding a layout node.
pub(crate) type Placement = Rc<Cell<(u64, usize)>>;

pub(crate) fn placed(child: impl IntoElement, placement: Placement) -> AnyElement {
    let mut element = wrap_at(Scope::current(), child, None, Vec::new(), (0., 0.), None);
    element.placement = Some(placement);
    element.into_any_element()
}

fn wrap_at(
    scope: Scope,
    child: impl IntoElement,
    id: Option<ElementId>,
    handles: Vec<Rc<PartHandle>>,
    translation: (f32, f32),
    tab_stop: Option<bool>,
) -> Scoped {
    Scoped {
        placement: None,
        translation,
        tab_stop,
        scope,
        child: child.into_any_element(),
        id,
        control_target: None,
        leases: handles.iter().map(|handle| handle.lease()).collect(),
        handles,
    }
}

struct Scoped {
    placement: Option<Placement>,
    translation: (f32, f32),
    tab_stop: Option<bool>,
    scope: Scope,
    child: AnyElement,
    id: Option<ElementId>,
    // The scoped element is the panel boundary even when an author supplies
    // a custom host. The flag marks a panel retained in the closed state.
    control_target: Option<(crate::platform::ControlTarget, bool)>,
    handles: Vec<Rc<PartHandle>>,
    leases: Vec<Rc<Lease>>,
}

struct RetainedPanel;

#[cfg(debug_assertions)]
struct MountedLeases {
    draw: u64,
    leases: Vec<Rc<Lease>>,
}

#[cfg(debug_assertions)]
impl Drop for MountedLeases {
    fn drop(&mut self) {
        for lease in &self.leases {
            if let Some(check) = lease.key_check.get() {
                check.detach();
            }
        }
    }
}

impl Element for Scoped {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<gpui::accesskit::Role> {
        self.control_target
            .as_ref()
            .map(|_| gpui::accesskit::Role::Group)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        if let Some((_, true)) = self.control_target {
            node.set_hidden();
        }
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        if let (Some(id), Some((target, _))) = (id, &self.control_target) {
            target.register(id, window, cx);
        }
        let child = &mut self.child;
        let layout = self.scope.enter(|| child.request_layout(window, cx));
        for handle in &self.handles {
            handle.set_layout(layout);
        }
        // Display:none skips prepaint. Preserve nested bindings during layout
        // so retained fields don't repeatedly lose and re-register their labels.
        if !self.leases.is_empty()
            && let Some(id) = id
            && Scope::current().find::<RetainedPanel>().is_some()
        {
            window.with_element_state(id, |_: Option<Vec<Rc<Lease>>>, _| ((), self.leases.clone()));
        }
        (layout, ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let offset = gpui::point(
            bounds.size.width * self.translation.0,
            bounds.size.height * self.translation.1,
        );
        let bounds = Bounds::new(bounds.origin + offset, bounds.size);
        if !self.handles.is_empty() || self.placement.is_some() {
            let draw = this_draw(cx);
            let order = TRAVERSAL_ORDER.replace(TRAVERSAL_ORDER.get() + 1);
            if let Some(placement) = &self.placement {
                placement.set((draw, order));
            }
            for handle in &self.handles {
                handle.set_traversal(draw, order);
            }
        }
        // GPUI prepaints a display:none host with zero bounds. Its part is
        // still bound, but has no box. A visible zero-size div does have one.
        let hidden = !self.handles.is_empty()
            && (self
                .child
                .downcast_mut::<gpui::Stateful<Div>>()
                .is_some_and(|d| d.style().display == Some(gpui::Display::None))
                || self
                    .child
                    .downcast_mut::<Div>()
                    .is_some_and(|d| d.style().display == Some(gpui::Display::None)));
        for handle in &self.handles {
            handle.display_none.set(hidden);
            handle.measure(bounds);
            if let Some(prepare) = handle.take_prepare() {
                prepare(bounds, window);
            }
        }
        if let Some(id) = id {
            let leases = std::mem::take(&mut self.leases);
            #[cfg(not(debug_assertions))]
            window.with_element_state(id, |_: Option<Vec<Rc<Lease>>>, _| ((), leases));
            #[cfg(debug_assertions)]
            window.with_element_state(id, |previous: Option<MountedLeases>, _| {
                let draw = this_draw(cx);
                let previous = match previous {
                    Some(mut old)
                        if old.draw != draw
                            && old.leases.len() == leases.len()
                            && old
                                .leases
                                .iter()
                                .zip(&leases)
                                .all(|(a, b)| Rc::ptr_eq(a, b)) =>
                    {
                        old.draw = draw;
                        return ((), old);
                    }
                    other => other,
                };
                for lease in &leases {
                    if let Some(check) = lease.key_check.get() {
                        check.attach(lease, cx);
                    }
                }
                let mut mounted = MountedLeases { draw, leases };
                // Identical keys can also produce identical GPUI ids. Preserve
                // each occurrence in this draw, but never count layout probes.
                if let Some(mut old) = previous
                    && old.draw == draw
                {
                    mounted.leases.append(&mut old.leases);
                }
                ((), mounted)
            });
        }
        let child = &mut self.child;
        window.with_element_offset(offset, |window| {
            self.scope.enter(|| child.prepaint(window, cx))
        });
        // A custom button can occlude whatever is behind it. Register
        // after its own hitbox so only a covering element hides this one.
        if self.tab_stop.is_some()
            && let Some(id) = id
        {
            track_focus_hit(id, bounds, window, cx);
        }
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
        let child = &mut self.child;
        // All roots have been laid out by paint. GPUI can draw again in
        // the same input dispatch, before deferred app effects run.
        finish_draw();
        if self.tab_stop == Some(true) {
            paint_tab_stop(window, cx);
        }
        self.scope.enter(|| child.paint(window, cx));
    }
}

/// How one slot renders as an element. A component implements it once per part.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a part",
    note = "upstream parts are a primitive's slots, which an adapter's `createParts` renders",
    note = "use a component's part, such as `SelectTrigger`, or implement `PartSpec` for `{Self}` with `slot()` returning its core slot"
)]
pub trait PartSpec: Sized + 'static {
    /// The component the part belongs to.
    type Primitive: Primitive;
    /// The part's props.
    type Props: 'static;
    /// What styles and children see.
    type State: 'static;

    /// The part as the component's core defines it.
    fn slot() -> SlotDefinition<Self::Primitive, Self::Props, Self::State>;

    /// Fallback for parts that also work outside an enclosing root.
    #[must_use]
    fn standalone() -> Option<<Self::Primitive as Primitive>::Options> {
        None
    }

    /// Tells parts of the same slot apart, such as an item's value.
    #[must_use]
    fn key(_: &Self::Props, _around: &Scope) -> SharedString {
        SharedString::default()
    }

    /// Runs as the part joins the frame. Custom parts receive their plain
    /// text children before state is read. Built-in group headings, field
    /// labels, hints and errors collect text added by [`PartElement::with_state`].
    fn bind(
        _: &PartContext<Self::Primitive, Self::Props>,
        _text: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    /// What the part shows when the app gives it no children.
    #[must_use]
    fn children(
        _: &PartContext<Self::Primitive, Self::Props>,
        _: &Self::State,
    ) -> Option<AnyElement> {
        None
    }

    /// The controller that links a part outside its root to the root, like
    /// upstream's `Connected`.
    #[must_use]
    fn controller(_: &Self::Props) -> Option<&Controller<Self::Primitive>> {
        None
    }

    /// Adds what the parts inside this one need to know, such as their item.
    #[must_use]
    fn provide(part: &PartContext<Self::Primitive, Self::Props>) -> Scope {
        part.around.clone()
    }

    /// Puts the part where it belongs. A popup builds it above everything else.
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        mount.build(window, cx)
    }
}

type Restyle<S> = Box<dyn FnOnce(PartElement<S>, &<S as PartSpec>::State) -> PartElement<S>>;
type RenderPart<S> =
    Box<dyn FnOnce(PartProps, &<S as PartSpec>::State, &mut Window, &mut App) -> AnyElement>;

/// A part as an app writes it. It takes children, styles and listeners like a
/// `div`, and has no style until the app gives it one.
#[derive(IntoElement)]
pub struct PartElement<S: PartSpec> {
    props: Rc<S::Props>,
    late: Option<LatePointer>,
    id: Option<ElementId>,
    attrs: Attrs,
    host: Div,
    scroll: Option<gpui::ScrollHandle>,
    children: Vec<AnyElement>,
    text: String,
    restyle: Vec<Restyle<S>>,
    render: Option<RenderPart<S>>,
}

impl<S: PartSpec> std::fmt::Debug for PartElement<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PartElement")
            .field("id", &self.id)
            .field("attrs", &self.attrs)
            .field("text", &self.text)
            .finish_non_exhaustive()
    }
}

impl<S: PartSpec> PartElement<S> {
    /// Makes the part with its props. Components wrap this in `new` functions.
    pub fn with_props(props: S::Props) -> Self {
        Self {
            props: Rc::new(props),
            late: None,
            id: None,
            attrs: Attrs::default(),
            host: div(),
            scroll: None,
            children: Vec::new(),
            text: String::new(),
            restyle: Vec::new(),
            render: None,
        }
    }

    /// Changes the part's props.
    ///
    /// # Panics
    ///
    /// Only on a broken internal invariant: props are shared only once the part
    /// renders, after its builder calls.
    #[must_use]
    pub(crate) fn map_props(mut self, change: impl FnOnce(&mut S::Props)) -> Self {
        change(Rc::get_mut(&mut self.props).expect("props are shared only once rendering"));
        self
    }

    /// Replaces the element ID the part makes for itself.
    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Names the part for assistive technology, instead of the name it finds itself.
    /// A blank label restores the part's own name.
    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        self.attrs.label = (!label.trim().is_empty()).then_some(label);
        self
    }

    /// Styles the part and adds children by its state.
    #[must_use]
    pub fn with_state(mut self, restyle: impl FnOnce(Self, &S::State) -> Self + 'static) -> Self {
        self.restyle.push(Box::new(restyle));
        self
    }

    /// Explains the part to assistive technology, instead of what it says itself.
    #[must_use]
    pub fn aria_description(mut self, description: impl Into<SharedString>) -> Self {
        self.attrs.description = Some(description.into());
        self
    }

    /// Renders the part as the app's own element. Call [`PartProps::apply`] on
    /// it, or the part does nothing. Styles and listeners set on the part
    /// itself are unused.
    #[must_use]
    pub fn render<E: IntoElement>(
        mut self,
        render: impl FnOnce(PartProps, &S::State, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.render = Some(Box::new(move |props, state, window, cx| {
            render(props, state, window, cx).into_any_element()
        }));
        self
    }
}

impl<S: PartSpec> ParentElement for PartElement<S> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        for mut element in elements {
            self.text
                .push_str(text_of(&mut element).as_deref().unwrap_or(""));
            self.children.push(element);
        }
    }
}

/// The text of an element made from a string. GPUI has no way to read the text
/// inside other elements.
fn text_of(element: &mut AnyElement) -> Option<SharedString> {
    if let Some(text) = element.downcast_mut::<&'static str>() {
        return Some(SharedString::new_static(text));
    }
    element.downcast_mut::<SharedString>().cloned()
}

impl<S: PartSpec> Styled for PartElement<S> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.host.style()
    }
}

impl<S: PartSpec> InteractiveElement for PartElement<S> {
    fn interactivity(&mut self) -> &mut Interactivity {
        let target = self.host.interactivity();
        self.late.get_or_insert_with(|| {
            let late = Rc::new(OnceCell::new());
            PointerHandlers::attach(target, &late);
            late
        });
        target
    }
}

// The part always has an ID by the time it renders.
impl<S: PartSpec> StatefulInteractiveElement for PartElement<S> {
    fn track_scroll(mut self, handle: &gpui::ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }
}

impl<S: PartSpec> RenderOnce for PartElement<S> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut scope = Scope::current();
        let declared = S::slot();
        let slot = declared.name();
        let instance = if let Some(instance) = scope.find::<PrimitiveInstance<S::Primitive>>() {
            instance
        } else if let Some(options) = S::standalone() {
            let id = self
                .id
                .clone()
                .unwrap_or_else(|| ElementId::CodeLocation(*std::panic::Location::caller()));
            let (instance, _) = use_instance::<S::Primitive>(id, options, window, cx);
            scope = scope.with(instance.clone());
            instance
        } else {
            let name = <S::Primitive as Primitive>::NAME;
            let controller = S::controller(&self.props).unwrap_or_else(|| {
                panic!("the `{slot}` part of `{name}` needs its root around it")
            });
            // Like upstream's unconnected fallback: the bare element until
            // the root draws, which is later in this frame at the latest.
            let Some(instance) = controller.instance() else {
                window.request_animation_frame();
                return self
                    .host
                    .id(ElementId::Name(slot.into()))
                    .into_any_element();
            };
            scope = scope.with(instance.clone());
            instance
        };
        let definition = instance.resolve_slot::<S::Props, S::State>(slot);
        let resolved = definition.as_deref().unwrap_or(&declared);
        let mut key = (resolved.key)(&self.props);
        if key.is_empty() {
            key = S::key(&self.props, &scope);
        }
        // A declared string id can name a part from outside its scope. Keep
        // typed keys and GPUI-only identifiers independent of that fallback.
        if key.is_empty()
            && resolved.uses_id()
            && let Some(ElementId::Name(id)) = &self.id
        {
            key = id.clone();
        }
        let context = PartContext {
            handle: instance
                .context()
                .parts()
                .join(slot, &key, window.current_view(), cx),
            props: self.props.clone(),
            instance,
            around: scope,
        };
        commit(&context.handle, context.props.clone());
        context
            .handle
            .explicit_label
            .replace(self.attrs.label.clone());
        // Most bindings supply state or placement. Labels that only publish
        // text wait for with_state to finish adding their children.
        if !declared.bind_rendered_text {
            let text: SharedString = std::mem::take(&mut self.text).into();
            context.handle.rendered_text.replace(Some(text.clone()));
            S::bind(&context, text, window, cx);
        }
        S::place(
            Mount {
                translation: (0., 0.),
                control: None,
                element: self,
                declared,
                context,
            },
            window,
            cx,
        )
    }
}

/// A part that joined the frame and hasn't become an element yet.
#[derive(Debug)]
pub struct Mount<S: PartSpec> {
    translation: (f32, f32),
    control: Option<Control>,
    element: PartElement<S>,
    declared: SlotDefinition<S::Primitive, S::Props, S::State>,
    context: PartContext<S::Primitive, S::Props>,
}

#[derive(Debug)]
enum Control {
    Source(crate::platform::ControlTarget),
    Target(crate::platform::ControlTarget),
}

#[cfg(debug_assertions)]
pub(crate) struct HiddenFromAccessibility;

enum MountMode {
    Normal,
    FallbackTabStop,
    Retained,
}

impl<S: PartSpec> Mount<S> {
    pub(crate) fn controls(mut self, target: crate::platform::ControlTarget) -> Self {
        self.control = Some(Control::Source(target));
        self
    }

    pub(crate) fn controlled_by(mut self, target: crate::platform::ControlTarget) -> Self {
        self.control = Some(Control::Target(target));
        self
    }

    pub(crate) fn tracked_scroll(&self) -> Option<gpui::ScrollHandle> {
        self.element.scroll.clone()
    }

    pub(crate) fn translate(mut self, x: f32, y: f32) -> Self {
        self.translation = (x, y);
        self
    }
    pub(crate) fn child(mut self, child: impl IntoElement) -> Self {
        self.element.children.push(child.into_any_element());
        self
    }
    pub(crate) fn style(mut self, update: impl FnOnce(PartElement<S>) -> PartElement<S>) -> Self {
        self.element = update(self.element);
        self
    }
    /// The part's instance, props and handle.
    #[must_use]
    pub fn context(&self) -> &PartContext<S::Primitive, S::Props> {
        &self.context
    }

    // Positions inferred from physical layout belong to the native accessibility
    // tree. They are separate from an author's explicit virtual row index.
    pub(crate) fn set_position(mut self, place: usize, count: usize) -> Self {
        self.element.attrs.position_in_set = Some(place + 1);
        self.element.attrs.size_of_set = (count > 0).then_some(count);
        self
    }

    /// Makes the element from the state the part has now.
    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.build_inner(MountMode::Normal, window, cx)
    }

    /// A region that contributes its own stop only without tabbable content.
    pub(crate) fn build_with_tab_stop(self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.build_inner(MountMode::FallbackTabStop, window, cx)
    }

    pub(crate) fn build_retained(self, window: &mut Window, cx: &mut App) -> AnyElement {
        self.build_inner(MountMode::Retained, window, cx)
    }

    fn build_inner(self, mode: MountMode, window: &mut Window, cx: &mut App) -> AnyElement {
        let Self {
            translation,
            control,
            mut element,
            declared,
            context,
        } = self;
        let resolved = context
            .instance
            .resolve_slot::<S::Props, S::State>(declared.name());
        let slot = resolved.as_deref().unwrap_or(&declared);
        let Some(part) = slot.part(&context) else {
            context.handle.rendered_text.take();
            if declared.bind_rendered_text {
                context.handle.explicit_label.take();
                S::bind(&context, SharedString::default(), window, cx);
            }
            return Empty.into_any_element();
        };
        let lease = context.handle.lease();
        if part.is_interactive() {
            FieldSurroundings::register(&context.around, &context.handle);
        }
        #[cfg(debug_assertions)]
        if !context.handle.key().is_empty() {
            lease.key_check.get_or_init(|| {
                crate::kernel::dev::KeyCheck::new::<S::Primitive>(
                    context.instance.id(),
                    slot.name(),
                    context.handle.key(),
                )
            });
        }
        lease.bind(resolved.clone(), || {
            let binding = slot.start_binding(&context);
            let native = slot.native_bind.map(|bind| bind(&context, window, cx));
            crate::kernel::Subscription::new(move || drop((binding, native)))
        });
        for restyle in std::mem::take(&mut element.restyle) {
            element = restyle(element, part.state());
        }
        context
            .handle
            .explicit_label
            .replace(element.attrs.label.clone());
        if declared.bind_rendered_text {
            let text: SharedString = std::mem::take(&mut element.text).into();
            context.handle.rendered_text.replace(Some(text.clone()));
            S::bind(&context, text, window, cx);
        }
        if element.children.is_empty() {
            element.extend(S::children(&context, part.state()));
        }
        // Include plain strings appended by with_state or default children.
        if !element.text.is_empty() {
            if let Some(earlier) = context.handle.rendered_text.take() {
                element.text.insert_str(0, &earlier);
            }
            context
                .handle
                .rendered_text
                .replace(Some(element.text.into()));
        }
        let (state, mut props) = part.into_props(element.id, element.children);
        let control_target = match control {
            Some(Control::Source(target)) => {
                props.controls = Some(target);
                None
            }
            Some(Control::Target(target)) => Some((target, matches!(mode, MountMode::Retained))),
            None => None,
        };
        #[cfg(debug_assertions)]
        {
            lease.hidden.set(false);
            lease.unnamed.set(false);
            props.lease = Rc::downgrade(&lease);
        }
        // GPUI does not expose a hit element's ancestors. Share the native
        // scroll handles through the same scope that carries part context.
        let mut scope = S::provide(&context);
        let mut path = context.around.find::<crate::kernel::ScrollPath>();
        let overflow = &element.host.style().overflow;
        props.scroll = props.scroll.or(element.scroll).or_else(|| {
            (overflow.x == Some(gpui::Overflow::Scroll)
                || overflow.y == Some(gpui::Overflow::Scroll))
            .then(|| context.handle.scroll().clone())
        });
        if let Some(handle) = &props.scroll {
            let ports = path.get_or_insert_with(Default::default);
            Rc::make_mut(ports)
                .0
                .push((Rc::as_ptr(&context.handle) as usize, handle.clone()));
            scope = scope.with(ports.clone());
        }
        context.handle.scroll_path.replace(path);
        if element.attrs.position_in_set.is_some() {
            props.attrs_mut().position_in_set = element.attrs.position_in_set;
            props.attrs_mut().size_of_set = element.attrs.size_of_set;
        }
        if element.attrs.label.is_some() {
            props.attrs_mut().label = element.attrs.label;
        }
        if element.attrs.description.is_some() {
            props.attrs_mut().description = element.attrs.description;
        }
        if let Some((_, stop)) = &mut props.focus
            && context.around.find::<SkipTabStops>().is_some()
        {
            *stop = false;
        }
        let tab_stop =
            props.focus.as_ref().map(|(_, tab)| *tab).or_else(|| {
                (slot.has_focus_policy() && props.attrs_mut().disabled).then_some(false)
            });
        if tab_stop.is_some()
            && let Some(children) = context.around.find::<FocusChildren>()
        {
            children.0.join(&context.handle);
        }
        if let Some(children) = context.handle.focus_children.get() {
            scope = scope.with(children.clone());
        }
        let id = props.id().clone();
        if matches!(mode, MountMode::FallbackTabStop)
            && let Some((_, stop @ true)) = &mut props.focus
        {
            let region = window.use_keyed_state(id.clone(), cx, |_, _| TabRegion::default());
            *stop = region.read(cx).stops == 0;
            scope = scope.with(Rc::new(region));
        }
        let built = match element.render {
            Some(render) => render(props, &state, window, cx),
            None => props
                .defer_pointer(element.late)
                .apply(element.host)
                .into_any_element(),
        };
        #[cfg(debug_assertions)]
        if lease.hidden.get() {
            scope = scope.with(Rc::new(HiddenFromAccessibility));
        }
        // Keep the part's lease outside display:none. GPUI skips prepaint
        // below that boundary, including accessibility and focus registration.
        let built = if matches!(mode, MountMode::Retained) {
            scope = scope.with(Rc::new(RetainedPanel));
            div().hidden().absolute().child(built).into_any_element()
        } else {
            built
        };
        let mut scoped = wrap_at(
            scope,
            built,
            Some(id),
            vec![context.handle.clone()],
            translation,
            tab_stop,
        );
        scoped.control_target = control_target;
        scoped.into_any_element()
    }

    /// Lays out only the children, without showing them, so that the parts
    /// among them join the frame.
    #[must_use]
    pub fn hidden(self) -> AnyElement {
        // GPUI keys descendant state by the entire path. Keep the same scope
        // and host ids as build() even while the part is absent from the tree.
        let id = self.element.id.unwrap_or_else(|| {
            ElementId::Name(crate::kernel::part_name::<S::Primitive>(
                self.declared.name(),
                self.context.handle.key(),
            ))
        });
        wrap(
            S::provide(&self.context),
            div()
                .id(id.clone())
                .hidden()
                .absolute()
                .children(self.element.children),
            Some(id),
            Vec::new(),
        )
    }
}

/// GPUI's keyed state for a root. It drops when the root leaves the tree.
pub(crate) struct Held<P: Primitive> {
    pub instance: Rc<PrimitiveInstance<P>>,
    drawn: Cell<u64>,
}

impl<P: Primitive> Drop for Held<P> {
    fn drop(&mut self) {
        self.instance.destroy();
    }
}

thread_local! {
    static DRAW: Cell<u64> = const { Cell::new(1) };
    static DRAWING: Cell<bool> = const { Cell::new(false) };
    static TRAVERSAL_ORDER: Cell<usize> = const { Cell::new(0) };
}

fn finish_draw() {
    if DRAWING.replace(false) {
        TRAVERSAL_ORDER.set(0);
        DRAW.set(DRAW.get() + 1);
    }
}

// Keep a single index through layout and prepaint, including loop siblings.
fn this_draw(cx: &mut App) -> u64 {
    if !DRAWING.replace(true) {
        // Hidden roots can finish layout without ever painting.
        cx.defer(|_| finish_draw());
    }
    DRAW.get()
}

pub(crate) fn current_draw() -> u64 {
    DRAW.get()
}

/// The instance behind a root, and the ID the root's element takes. It lives as
/// long as a root with this ID keeps rendering in the same place.
///
/// A root whose ID is the place that made it can share that place with others,
/// as in a loop. Each one after the first in a draw takes a number.
///
/// # Panics
///
/// Only on a broken internal invariant: a fresh instance ends the search, so
/// `options` is used at most once.
pub fn use_instance<P: Primitive>(
    id: ElementId,
    options: P::Options,
    window: &mut Window,
    cx: &mut App,
) -> (Rc<PrimitiveInstance<P>>, ElementId) {
    let draw = this_draw(cx);
    let counted = matches!(id, ElementId::CodeLocation(_));
    let mut own = id.clone();
    let mut copy = 1;
    let mut options = Some(options);
    let held = loop {
        let held = window.use_keyed_state(own.clone(), cx, |_, cx| {
            let instance = crate::kernel::unwatched(|| {
                cx.default_global::<crate::kernel::WithFeatures<P>>()
                    .create(own.to_string(), options.take().expect("made once"))
            });
            instance.context().attach(cx.entity_id());
            crate::kernel::keep(&instance);
            Held {
                instance,
                drawn: Cell::new(0),
            }
        });
        if held.read(cx).drawn.replace(draw) != draw || !counted {
            break held;
        }
        copy += 1;
        own = ElementId::NamedChild(Arc::new(id.clone()), copy.to_string().into());
    };
    let instance = held.read(cx).instance.clone();
    let view = window.current_view();
    let parts = instance.context().parts();
    let guests = parts.views().iter().any(|part| *part != view);
    parts.begin_frame();
    if let Some(options) = options {
        instance.set_options(options);
    }
    if guests {
        let instance = Rc::downgrade(&instance);
        cx.defer(move |cx| {
            if let Some(instance) = instance.upgrade() {
                for view in instance.context().parts().finish_frame() {
                    cx.notify(view);
                }
            }
        });
    }
    (instance, own)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "parts")))]
mod tests;

/// A component whose root is itself a part, such as a checkbox or a button.
pub(crate) trait RootPart: PartSpec<Props = ()> {
    /// Reads what is around the root, such as a field, into its options.
    fn prepare(_: &mut <Self::Primitive as Primitive>::Options, _: &Scope) {}

    /// Runs as the root renders, before its parts.
    fn rendered(
        _: &Rc<PrimitiveInstance<Self::Primitive>>,
        _: &Scope,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    /// A child the root adds after the app's, such as an announcement.
    #[must_use]
    fn extra(_: &Rc<PrimitiveInstance<Self::Primitive>>) -> Option<AnyElement> {
        None
    }
}

/// A component whose root is a part. It takes children, styles and listeners
/// like a `div`.
pub struct Root<S: PartSpec<Props = ()>> {
    id: ElementId,
    pub(crate) options: <S::Primitive as Primitive>::Options,
    part: PartElement<S>,
}

impl<S: PartSpec<Props = ()>> std::fmt::Debug for Root<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Root")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<S: PartSpec<Props = ()>> Root<S> {
    #[track_caller]
    pub(crate) fn make(options: <S::Primitive as Primitive>::Options) -> Self {
        Self {
            id: ElementId::CodeLocation(*std::panic::Location::caller()),
            options,
            part: PartElement::with_props(()),
        }
    }

    pub(crate) fn set(
        mut self,
        change: impl FnOnce(&mut <S::Primitive as Primitive>::Options),
    ) -> Self {
        change(&mut self.options);
        self
    }

    /// Tells it apart from others made in the same place. GPUI tells them apart
    /// by where they are written, and several made in one place by their order.
    /// Give each one an id when that order can change.
    #[must_use]
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Its accessible name. A blank name leaves the part's label in effect.
    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.part = self.part.aria_label(label);
        self
    }

    pub(crate) fn configured_label(&self) -> Option<SharedString> {
        self.part.attrs.label.clone()
    }

    /// Styles it, or adds children, by its state.
    #[must_use]
    pub fn with_state(
        mut self,
        restyle: impl FnOnce(PartElement<S>, &S::State) -> PartElement<S> + 'static,
    ) -> Self {
        self.part = self.part.with_state(restyle);
        self
    }

    /// Puts it on the app's own element instead of a `div`.
    #[must_use]
    pub fn render<E: IntoElement>(
        mut self,
        render: impl FnOnce(PartProps, &S::State, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.part = self.part.render(render);
        self
    }
}

impl<S: RootPart> ParentElement for Root<S> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.part.extend(elements);
    }
}

impl<S: RootPart> Styled for Root<S> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.part.style()
    }
}

impl<S: RootPart> InteractiveElement for Root<S> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.part.interactivity()
    }
}

impl<S: RootPart> StatefulInteractiveElement for Root<S> {
    fn track_scroll(mut self, handle: &gpui::ScrollHandle) -> Self {
        self.part = self.part.track_scroll(handle);
        self
    }
}

/// The root's explicit accessible name for an editor hosted inside it.
/// Only the root's rendered hook sees this scope, never a descendant.
pub(crate) struct RootLabel(pub SharedString);

/// Native counterpart of the owner document used for explicit form IDs.
pub(crate) struct FormWindow(pub gpui::WindowId);

impl Scope {
    pub(crate) fn for_window(window: &Window) -> Self {
        let scope = Self::current();
        let id = window.window_handle().window_id();
        if scope
            .find::<FormWindow>()
            .is_some_and(|owner| owner.0 == id)
        {
            scope
        } else {
            scope.with(Rc::new(FormWindow(id)))
        }
    }
}

/// GPUI element names are local to their window.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct NamedRoot(pub gpui::WindowId, pub SharedString);

impl NamedRoot {
    pub(crate) fn from_id(window: &Window, id: &ElementId) -> Option<Self> {
        match id {
            ElementId::Name(name) => Some(Self(window.window_handle().window_id(), name.clone())),
            _ => None,
        }
    }
}

// Only built-in roots run the adapter's preparation and layout hooks.
impl<S: RootPart> IntoElement for Root<S> {
    type Element = gpui::ViewElement<Self>;

    #[track_caller]
    fn into_element(self) -> Self::Element {
        gpui::ViewElement::new(self)
    }

    #[track_caller]
    #[inline(never)]
    fn into_any_element(self) -> AnyElement {
        self.into_element().into_any()
    }
}

impl<S: RootPart> RenderOnce for Root<S> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scope = Scope::for_window(window);
        S::prepare(&mut self.options, &scope);
        let (instance, id) = use_instance::<S::Primitive>(self.id, self.options, window, cx);
        // A sibling label can refer to the root by its explicit GPUI name.
        // Keep the id local to this hook so descendants never inherit it.
        let mut local = scope.clone();
        if let Some(target) = NamedRoot::from_id(window, &id) {
            local = local.with(Rc::new(target));
        }
        if let Some(label) = self.part.attrs.label.clone() {
            local = local.with(Rc::new(RootLabel(label)));
        }
        S::rendered(&instance, &local, window, cx);
        let part = self.part.id(id).children(S::extra(&instance));
        scope.with(instance).wrap(part)
    }
}
