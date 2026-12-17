//! The GPUI adapter. It renders a [`Primitive`]'s slots as elements an app
//! composes, styles and reorders, and gives them no style of its own.
//!
//! A part finds its root through a [`Scope`], so it can sit anywhere below the
//! root: inside plain elements, the app's own components and views, deferred
//! popups and virtualized lists.

use crate::kernel::{Attrs, Instance, PartContext, PartHandle, PartProps, Primitive, Scope, Slot};
use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, Empty, GlobalElementId, InspectorElementId,
    InteractiveElement, Interactivity, IntoElement, LayoutId, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement, StyleRefinement, Styled, Window, div,
};
use std::rc::Rc;

/// Elements that provide a [`Scope`] to what is inside them.
pub trait Provide: Sized {
    /// An element that lays out as `child` and provides this scope to everything
    /// in it. GPUI lays out, prepaints and paints a tree in three passes, and
    /// builds some elements only in the second, such as a list's rows, so the
    /// scope is current in all three.
    fn wrap(self, child: impl IntoElement) -> AnyElement;
}

impl Provide for Scope {
    fn wrap(self, child: impl IntoElement) -> AnyElement {
        wrap(self, child, None)
    }
}

fn wrap(scope: Scope, child: impl IntoElement, measure: Option<Rc<PartHandle>>) -> AnyElement {
    Scoped {
        scope,
        child: child.into_any_element(),
        measure,
    }
    .into_any_element()
}

struct Scoped {
    scope: Scope,
    child: AnyElement,
    measure: Option<Rc<PartHandle>>,
}

impl Element for Scoped {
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
        let child = &mut self.child;
        (self.scope.enter(|| child.request_layout(window, cx)), ())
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
        if let Some(handle) = &self.measure {
            handle.measure(bounds);
        }
        let child = &mut self.child;
        self.scope.enter(|| child.prepaint(window, cx));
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
        self.scope.enter(|| child.paint(window, cx));
    }
}

/// How one slot renders as an element. A component implements it once per part.
pub trait PartSpec: Sized + 'static {
    /// The component the part belongs to.
    type Primitive: Primitive;
    /// The part's props.
    type Props: 'static;
    /// What styles and children see.
    type State: 'static;

    /// The part as the component's core defines it.
    fn slot() -> Slot<Self::Primitive, Self::Props, Self::State>;

    /// Tells parts of the same slot apart, such as an item's value.
    fn key(_: &Self::Props, _around: &Scope) -> SharedString {
        SharedString::default()
    }

    /// Runs as the part joins the frame, before its state is read. `text` is
    /// what its children say, when they are plain text.
    fn bind(
        _: &PartContext<Self::Primitive, Self::Props>,
        _text: SharedString,
        _: &mut Window,
        _: &mut App,
    ) {
    }

    /// What the part shows when the app gives it no children.
    fn children(
        _: &PartContext<Self::Primitive, Self::Props>,
        _: &Self::State,
    ) -> Option<AnyElement> {
        None
    }

    /// Adds what the parts inside this one need to know, such as their item.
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
    id: Option<ElementId>,
    attrs: Attrs,
    host: Div,
    children: Vec<AnyElement>,
    text: String,
    restyle: Vec<Restyle<S>>,
    render: Option<RenderPart<S>>,
}

impl<S: PartSpec> PartElement<S> {
    /// Makes the part with its props. Components wrap this in `new` functions.
    pub fn with_props(props: S::Props) -> Self {
        Self {
            props: Rc::new(props),
            id: None,
            attrs: Attrs::default(),
            host: div(),
            children: Vec::new(),
            text: String::new(),
            restyle: Vec::new(),
            render: None,
        }
    }

    /// Changes the part's props.
    pub fn map_props(mut self, change: impl FnOnce(&mut S::Props)) -> Self {
        change(Rc::get_mut(&mut self.props).expect("props are shared only once rendering"));
        self
    }

    /// Replaces the element ID the part makes for itself.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Names the part for assistive technology, instead of the name it finds itself.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.attrs.label = Some(label.into());
        self
    }

    /// Styles the part and adds children by its state.
    pub fn with_state(mut self, restyle: impl FnOnce(Self, &S::State) -> Self + 'static) -> Self {
        self.restyle.push(Box::new(restyle));
        self
    }

    /// Renders the part as the app's own element. Call [`PartProps::apply`] on
    /// it, or the part does nothing. Styles set on the part itself are unused.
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
        self.host.interactivity()
    }
}

// The part always has an ID by the time it renders.
impl<S: PartSpec> StatefulInteractiveElement for PartElement<S> {}

impl<S: PartSpec> RenderOnce for PartElement<S> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scope = Scope::current();
        let slot = S::slot().name();
        let Some(instance) = scope.find::<Instance<S::Primitive>>() else {
            let name = <S::Primitive as Primitive>::NAME;
            panic!("the `{slot}` part of `{name}` needs its root around it");
        };
        let key = S::key(&self.props, &scope);
        let context = PartContext {
            handle: instance.context().parts().join(slot, &key, cx),
            props: self.props.clone(),
            instance,
            around: scope,
        };
        S::bind(&context, std::mem::take(&mut self.text).into(), window, cx);
        S::place(
            Mount {
                element: self,
                context,
            },
            window,
            cx,
        )
    }
}

/// A part that joined the frame and hasn't become an element yet.
pub struct Mount<S: PartSpec> {
    element: PartElement<S>,
    context: PartContext<S::Primitive, S::Props>,
}

impl<S: PartSpec> Mount<S> {
    /// The part's instance, props and handle.
    pub fn context(&self) -> &PartContext<S::Primitive, S::Props> {
        &self.context
    }

    /// Makes the element from the state the part has now.
    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let Self {
            mut element,
            context,
        } = self;
        let Some(part) = S::slot().part(&context) else {
            return Empty.into_any_element();
        };
        for restyle in std::mem::take(&mut element.restyle) {
            element = restyle(element, part.state());
        }
        if element.children.is_empty() {
            element.children.extend(S::children(&context, part.state()));
        }
        let (state, mut props) = part.into_props(element.id, element.children);
        if element.attrs.label.is_some() {
            props.attrs_mut().label = element.attrs.label;
        }
        let built = match element.render {
            Some(render) => render(props, &state, window, cx),
            None => props.apply(element.host).into_any_element(),
        };
        wrap(S::provide(&context), built, Some(context.handle))
    }

    /// Lays out only the children, without showing them, so that the parts
    /// among them join the frame.
    pub fn hidden(self) -> AnyElement {
        S::provide(&self.context).wrap(div().hidden().absolute().children(self.element.children))
    }
}

struct Held<P: Primitive>(Rc<Instance<P>>);

impl<P: Primitive> Drop for Held<P> {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// The instance behind a root. It lives as long as a root with this ID keeps
/// rendering in the same place.
pub fn use_instance<P: Primitive>(
    id: ElementId,
    options: P::Options,
    window: &mut Window,
    cx: &mut App,
) -> Rc<Instance<P>> {
    let mut options = Some(options);
    let held = window.use_keyed_state(id, cx, |_, cx| {
        let instance = Rc::new(Instance::<P>::new(options.take().expect("made once")));
        instance.context().attach(cx.entity_id());
        instance.keep();
        Held(instance)
    });
    let instance = held.read(cx).0.clone();
    instance.context().parts().begin_frame();
    if let Some(options) = options {
        instance.set_options(options);
    }
    instance
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "parts")))]
mod tests;
