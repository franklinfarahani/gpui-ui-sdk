use super::*;
use crate::kernel::{PrimitiveContext, Store};
use gpui::{
    Context, Entity, Render, TestAppContext, VisualTestContext, anchored, deferred, prelude::*, px,
    uniform_list,
};

/// Counts presses. Each root and item says where it is.
struct Counter(PrimitiveContext<Self>);

impl Primitive for Counter {
    const NAME: &'static str = "counter";
    type Options = &'static str;
    type State = usize;
    type Key = ();

    fn state(_: &Self::Options) -> usize {
        0
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self(context.clone())
    }
}

struct Press;
impl PartSpec for Press {
    type Primitive = Counter;
    type Props = &'static str;
    type State = (usize, &'static str, Option<&'static str>);

    fn slot() -> Slot<Counter, &'static str, Self::State> {
        Slot::new(
            "press",
            |count, part: &PartContext<Counter, &'static str>| {
                (*count, *part.instance.options(), None)
            },
        )
        .on_mouse_down(|part, _, _, cx| {
            let store: &Store<usize, ()> = part.instance.store();
            store.update(vec![()], false, |count| *count += 1);
            part.instance.0.notify(cx);
        })
    }

    fn key(props: &&'static str, _: &Scope) -> SharedString {
        (*props).into()
    }
}

struct Group;
impl PartSpec for Group {
    type Primitive = Counter;
    type Props = &'static str;
    type State = ();

    fn slot() -> Slot<Counter, &'static str, ()> {
        Slot::new("group", |_, _| ())
    }

    fn key(props: &&'static str, _: &Scope) -> SharedString {
        (*props).into()
    }

    fn provide(part: &PartContext<Counter, &'static str>) -> Scope {
        part.around.clone().with(part.props.clone())
    }
}

/// `name` shows the count, its root and its group, through a selector.
fn press(name: &'static str) -> impl IntoElement {
    PartElement::<Press>::with_props(name)
        .size(px(10.))
        .with_state(|part, (count, root, _)| {
            let group = Scope::current().find::<&'static str>();
            let group = group.map_or("none", |group| *group);
            let said = format!("{root}/{group}/{count}");
            part.child(div().size(px(1.)).debug_selector(move || said))
        })
}

fn group(name: &'static str) -> PartElement<Group> {
    PartElement::with_props(name)
}

#[derive(IntoElement)]
struct Root {
    name: &'static str,
    children: Vec<AnyElement>,
}

fn root(name: &'static str) -> Root {
    Root {
        name,
        children: Vec::new(),
    }
}

impl ParentElement for Root {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Root {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = ElementId::from(self.name);
        let instance = use_instance::<Counter>(id.clone(), self.name, window, cx);
        Scope::current()
            .with(instance)
            .wrap(div().id(id).children(self.children))
    }
}

/// The app's own component and view, which know nothing about the root.
#[derive(IntoElement)]
struct Middle;
impl RenderOnce for Middle {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().child(press("in-component"))
    }
}

struct MiddleView;
impl Render for MiddleView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        press("in-view")
    }
}

struct Page(Entity<MiddleView>);
impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(
                root("a")
                    .child(div().child(div().child(press("nested"))))
                    .child(Middle)
                    .child(self.0.clone())
                    .child(
                        group("first")
                            .h(px(10.))
                            .child(deferred(anchored().child(div().child(press("in-popup"))))),
                    )
                    .child(
                        group("second").child(
                            uniform_list("rows", 3, |range, _, _| {
                                range.map(|_| press("in-list")).collect()
                            })
                            .h(px(30.)),
                        ),
                    )
                    .child(root("inner").child(press("in-inner")))
                    .child(press("after-inner")),
            )
            .child(root("b").child(press("sibling")))
    }
}

fn says(cx: &mut VisualTestContext, said: &'static str) -> bool {
    cx.debug_bounds(said).is_some()
}

#[gpui::test]
fn a_part_finds_the_nearest_root_wherever_it_renders(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, cx| Page(cx.new(|_| MiddleView)));
    for said in [
        "a/none/0",
        "a/first/0",
        "a/second/0",
        "inner/none/0",
        "b/none/0",
    ] {
        assert!(says(cx, said), "{said}");
    }
    for part in [
        "nested",
        "in-component",
        "in-view",
        "in-popup",
        "in-list",
        "after-inner",
    ] {
        let selector: &'static str = format!("counter-press-{part}").leak();
        let bounds = cx.debug_bounds(selector).expect(part);
        cx.simulate_mouse_down(
            bounds.center(),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );
    }
    for said in [
        "a/none/6",
        "a/first/6",
        "a/second/6",
        "inner/none/0",
        "b/none/0",
    ] {
        assert!(says(cx, said), "{said}");
    }
    assert!(Scope::current().find::<&'static str>().is_none());
}

#[gpui::test]
#[should_panic(expected = "the `press` part of `counter` needs its root around it")]
fn a_part_without_a_root_says_so(cx: &mut TestAppContext) {
    struct Alone;
    impl Render for Alone {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            press("alone")
        }
    }
    cx.add_window_view(|_, _| Alone);
}

#[gpui::test]
fn a_cached_view_keeps_its_parts(cx: &mut TestAppContext) {
    struct Cached(Entity<MiddleView>, Rc<std::cell::Cell<usize>>);
    impl Render for Cached {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.1.set(self.1.get() + 1);
            root("a").child(
                gpui::AnyView::from(self.0.clone())
                    .cached(StyleRefinement::default().w(px(20.)).h(px(20.))),
            )
        }
    }
    let renders = Rc::new(std::cell::Cell::new(0));
    let (page, cx) = cx.add_window_view({
        let renders = renders.clone();
        |_, cx| Cached(cx.new(|_| MiddleView), renders)
    });
    assert!(says(cx, "a/none/0"));
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(renders.get() > 1);
    let bounds = cx.debug_bounds("counter-press-in-view").unwrap();
    cx.simulate_mouse_down(
        bounds.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    assert!(says(cx, "a/none/1"));
}
