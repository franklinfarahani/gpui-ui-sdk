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

    fn slot() -> SlotDefinition<Counter, &'static str, Self::State> {
        SlotDefinition::new(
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

    fn slot() -> SlotDefinition<Counter, &'static str, ()> {
        SlotDefinition::new("group", |_, _| ())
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
        let (instance, id) = use_instance::<Counter>(id, self.name, window, cx);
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

#[gpui::test]
fn an_app_mouse_handler_runs_first_and_can_stop_the_part(cx: &mut TestAppContext) {
    type Seen = Rc<std::cell::RefCell<Vec<String>>>;
    struct Stops(Seen);
    impl Render for Stops {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let part = |name: &'static str, stop: bool, seen: Seen| {
                PartElement::<Press>::with_props(name)
                    .size(px(10.))
                    .on_mouse_down(gpui::MouseButton::Left, move |_, window, _| {
                        seen.borrow_mut().push(format!("app {name}"));
                        if stop {
                            window.prevent_default();
                        }
                    })
                    .with_state(move |part, (count, _, _)| {
                        let said = format!("{name}/{count}");
                        part.child(div().size(px(1.)).debug_selector(move || said))
                    })
            };
            root("a")
                .child(part("stops", true, self.0.clone()))
                .child(part("passes", false, self.0.clone()))
        }
    }
    let seen = Seen::default();
    let (_, cx) = cx.add_window_view({
        let seen = seen.clone();
        |_, _| Stops(seen)
    });
    // Both parts count for one root.
    let press = |cx: &mut VisualTestContext, part: &'static str| {
        let selector: &'static str = format!("counter-press-{part}").leak();
        let bounds = cx.debug_bounds(selector).expect(part);
        cx.simulate_mouse_down(
            bounds.center(),
            gpui::MouseButton::Left,
            gpui::Modifiers::none(),
        );
    };
    press(cx, "stops");
    assert!(says(cx, "stops/0"), "prevent_default stops the part");
    press(cx, "passes");
    assert!(says(cx, "passes/1"), "the part runs after the app");
    assert_eq!(*seen.borrow(), ["app stops", "app passes"]);
}

#[gpui::test]
fn roots_made_in_one_place_keep_their_own_state(cx: &mut TestAppContext) {
    #[derive(IntoElement)]
    struct Unnamed(&'static str);
    impl RenderOnce for Unnamed {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            // One place makes every root, as `Select::new()` in a loop does.
            let id = ElementId::CodeLocation(*std::panic::Location::caller());
            let (instance, id) = use_instance::<Counter>(id, self.0, window, cx);
            Scope::current()
                .with(instance)
                .wrap(div().id(id).child(press(self.0)))
        }
    }
    struct Loop;
    impl Render for Loop {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(["one", "two"].map(Unnamed))
        }
    }
    let (page, cx) = cx.add_window_view(|_, _| Loop);
    let bounds = cx.debug_bounds("counter-press-one").unwrap();
    cx.simulate_mouse_down(
        bounds.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    cx.update(|window, app| {
        window.draw(app).clear(app);
        window.draw(app).clear(app);
    });
    assert!(says(cx, "one/none/1"));
    assert!(says(cx, "two/none/0"));
}

#[gpui::test]
fn feature_replaces_a_mounted_slots_state_binding_and_pointer_handler(cx: &mut TestAppContext) {
    use crate::kernel::{Feature, SlotFactory, define_primitive};
    struct Host(Rc<PrimitiveInstance<Counter>>);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.context().parts().begin_frame();
            Scope::current().with(self.0.clone()).wrap(
                PartElement::<Press>::with_props("replaced")
                    .size(px(20.))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {})
                    .with_state(|part, (count, name, _)| {
                        let label = format!("{name}/{count}");
                        part.child(div().size(px(1.)).debug_selector(move || label))
                    }),
            )
        }
    }
    let instance = define_primitive::<Counter>().create("root", "before");
    let (host, cx) = cx.add_window_view(|_, _| Host(instance.clone()));
    assert!(says(cx, "before/0"));
    host.update(cx, |host, cx| {
        let replacement: SlotDefinition<Counter, &'static str, <Press as PartSpec>::State> =
            SlotDefinition::new("press", |count, _: &PartContext<Counter, &'static str>| {
                (*count, "after", None)
            })
            .bind(|part| {
                part.instance
                    .store()
                    .update(vec![()], false, |value| *value += 2);
                None
            })
            .on_mouse_down(|part, _, _, _| {
                part.instance
                    .store()
                    .update(vec![()], false, |value| *value += 10);
            });
        host.0.r#use(Rc::new(Feature {
            slots: SlotFactory::default().slot(replacement),
            extend: None,
        }));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(says(cx, "after/0"));
    assert_eq!(instance.get(), 2);
    let bounds = cx.debug_bounds("counter-press-replaced").unwrap();
    cx.simulate_mouse_down(
        bounds.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    assert_eq!(instance.get(), 12);
}

#[gpui::test]
fn app_watchers_see_mounted_roots_and_unmounts(cx: &mut TestAppContext) {
    struct Host(bool);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().when(self.0, |el| el.child(root("watched")))
        }
    }
    let (host, cx) = cx.add_window_view(|_, _| Host(true));
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let _observer = cx.update(|_, cx| {
        let log = log.clone();
        cx.default_global::<crate::kernel::WithFeatures<Counter>>()
            .watch(move |instance| {
                assert_eq!(*instance.options(), "watched");
                log.borrow_mut().push("mount");
                let log = log.clone();
                crate::kernel::Subscription::new(move || log.borrow_mut().push("unmount"))
            })
    });
    assert_eq!(*log.borrow(), ["mount"]);
    for show in [true, false, true] {
        host.update(cx, |host, cx| {
            host.0 = show;
            cx.notify();
        });
        cx.run_until_parked();
    }
    assert_eq!(*log.borrow(), ["mount", "unmount", "mount"]);
}

#[gpui::test]
fn drag_announcements_use_current_rendered_labels(cx: &mut TestAppContext) {
    use crate::drag_and_drop::{
        ReorderOptions, TransferOptions, TreeReorder, TreeReorderOptions, TreeReorderRow,
        create_reorder, create_transfer, create_tree_reorder,
    };

    struct Host(Rc<PrimitiveInstance<Counter>>, &'static str);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.context().parts().begin_frame();
            let text = self.1;
            Scope::current().with(self.0.clone()).wrap(
                div()
                    .child(
                        PartElement::<Press>::with_props("parent")
                            .aria_label("Parent aria")
                            .child("  Parent   row  "),
                    )
                    .child(
                        PartElement::<Press>::with_props("child")
                            .with_state(move |el, _| el.aria_label("Child aria").child(text)),
                    ),
            )
        }
    }

    let instance = crate::kernel::define_primitive::<Counter>().create("root", "list");
    let (host, cx) = cx.add_window_view(|_, _| Host(instance.clone(), ""));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let parts = instance.context().parts();
    let parent = parts.get("press", "parent").unwrap();
    let child = parts.get("press", "child").unwrap();

    let order = vec!["parent".into(), "child".into()];
    let mut reorder = create_reorder(order.clone(), ReorderOptions::default());
    let _parent = reorder.bind("press", parent.clone());
    assert!(reorder.grab("parent"));
    assert_eq!(
        reorder.announcement(),
        Some("Picked up Parent row, position 1 of 2.")
    );
    assert!(reorder.cancel());
    assert!(reorder.grab("child"));
    assert_eq!(
        reorder.announcement(),
        Some("Picked up child, position 2 of 2.")
    );

    let mut transfer = create_transfer(
        vec![("list".into(), order)],
        TransferOptions {
            label: Some(Box::new(|key| (key == "parent").then(|| "Override".into()))),
            ..Default::default()
        },
    );
    let _parent = transfer.bind_item("parent", parent.clone());
    let _child = transfer.bind_item("child", child.clone());
    assert!(transfer.grab("parent"));
    assert!(
        transfer
            .announcement()
            .unwrap()
            .starts_with("Picked up Override,")
    );
    assert!(transfer.cancel());
    assert!(transfer.grab("child"));
    assert!(
        transfer
            .announcement()
            .unwrap()
            .starts_with("Picked up Child aria,")
    );
    assert!(transfer.cancel());

    host.update(cx, |host, cx| {
        host.1 = "  Updated   child  ";
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let tree = Rc::new(std::cell::RefCell::new(
        create_tree_reorder(
            vec![
                TreeReorderRow {
                    key: "parent",
                    depth: 0,
                },
                TreeReorderRow {
                    key: "child",
                    depth: 1,
                },
            ],
            TreeReorderOptions::default(),
        )
        .unwrap(),
    ));
    let _rows = cx.update(|window, cx| {
        [
            TreeReorder::bind(&tree, "parent", parent, window, cx),
            TreeReorder::bind(&tree, "child", child, window, cx),
        ]
    });
    let mut tree = tree.borrow_mut();
    assert!(tree.grab(&"child"));
    assert_eq!(
        tree.announcement(),
        Some("Picked up Updated child, level 2 in Parent row, position 1 of 1.")
    );
}

#[gpui::test]
fn dragging_a_bound_row_scrolls_its_enclosing_part(cx: &mut TestAppContext) {
    use crate::drag_and_drop::{DragBinding, Reorder, ReorderOptions, create_reorder};
    use gpui::{MouseButton, MouseDownEvent, ScrollHandle, point};
    struct Host(
        Rc<PrimitiveInstance<Counter>>,
        ScrollHandle,
        Option<DragBinding>,
    );
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0.context().parts().begin_frame();
            Scope::current().with(self.0.clone()).wrap(
                div()
                    .children(self.2.as_ref().map(DragBinding::listener))
                    .child(
                        group("list")
                            .w(px(100.))
                            .h(px(100.))
                            .overflow_y_scroll()
                            .track_scroll(&self.1)
                            .child(PartElement::<Press>::with_props("a").h(px(36.)))
                            .child(PartElement::<Press>::with_props("b").h(px(220.))),
                    ),
            )
        }
    }
    let instance = crate::kernel::define_primitive::<Counter>().create("root", "list");
    let scroll = ScrollHandle::new();
    let (host, cx) = cx.add_window_view(|_, _| Host(instance.clone(), scroll.clone(), None));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let owner = Rc::new(std::cell::RefCell::new(create_reorder(
        vec!["a".into(), "b".into()],
        ReorderOptions {
            slot: "press",
            preview: true,
            ..Default::default()
        },
    )));
    let _rows = ["a", "b"].map(|key| {
        owner.borrow().bind(
            "press",
            instance.context().parts().get("press", key).unwrap(),
        )
    });
    let down = MouseDownEvent {
        position: point(px(20.), px(15.)),
        button: MouseButton::Left,
        ..Default::default()
    };
    let binding = Reorder::pointerdown(&owner, &down, "a", false).unwrap();
    host.update(cx, |host, cx| {
        host.2 = Some(binding);
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let edge = point(px(20.), scroll.bounds().bottom() - px(1.));
    cx.simulate_mouse_move(edge, MouseButton::Left, Default::default());
    for _ in 0..3 {
        cx.update(|window, cx| window.simulate_next_frame(cx));
    }
    let offset = scroll.offset();
    assert!(offset.y < px(0.));
    cx.simulate_mouse_up(edge, MouseButton::Left, Default::default());
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert_eq!(scroll.offset(), offset);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn keyed_parts_warn_only_for_two_surviving_hosts(cx: &mut TestAppContext) {
    use crate::kernel::dev;
    if !dev::enabled() {
        return;
    }
    let warnings = || {
        dev::events::take("counter")
            .into_iter()
            .filter(|event| event["type"] == "warn")
            .collect::<Vec<_>>()
    };
    #[derive(IntoElement)]
    struct Probe;
    impl RenderOnce for Probe {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let mut row = PartElement::<Press>::with_props("a")
                .id("measure")
                .into_any_element();
            row.request_layout(window, cx);
            gpui::Empty
        }
    }
    struct Hosts(&'static str, &'static str);
    impl Render for Hosts {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let host = |key, id: &'static str| {
                PartElement::<Press>::with_props(key)
                    .id(id)
                    .size(px(20.))
                    .child(div().size_full().debug_selector(move || id.to_owned()))
            };
            div()
                .child(
                    root("one")
                        .child(Probe)
                        .child(if self.1 == "replace" {
                            host(self.0, "first").id("new-host")
                        } else {
                            host(self.0, "first")
                        })
                        .child(host(self.1, "second")),
                )
                .child(root("other").child(host("a", "independent")))
                .children(
                    (self.0 == "same-id")
                        .then(|| root("collision").child(press("x")).child(press("x"))),
                )
        }
    }
    warnings();
    let (view, cx) = cx.add_window_view(|_, _| Hosts("a", "b"));
    crate::testing::settle(cx);
    assert!(warnings().is_empty());
    let mut change = |first, second| {
        view.update(cx, |hosts, cx| {
            *hosts = Hosts(first, second);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_ne!(
            cx.debug_bounds("first").unwrap(),
            cx.debug_bounds("second").unwrap()
        );
        warnings()
    };
    assert!(change("a", "replace").is_empty());
    assert!(change("a", "b").is_empty());
    assert!(change("b", "a").is_empty());
    assert!(change("", "").is_empty());
    assert!(change("a", "c").is_empty());
    let duplicate = change("a", "a");
    assert_eq!(duplicate.len(), 1, "{duplicate:?}");
    assert_eq!(duplicate[0]["id"], "one");
    assert_eq!(
        duplicate[0]["message"],
        r#"two "press" parts share the key "a". Give each an id or a unique value."#
    );
    assert!(change("a", "a").is_empty());
    assert!(change("a", "b").is_empty());
    assert_eq!(change("a", "a").len(), 1);
    let collision = change("same-id", "b");
    assert_eq!(collision.len(), 1, "{collision:?}");
    assert!(
        collision[0]["message"]
            .as_str()
            .unwrap()
            .contains("key \"x\"")
    );
    assert!(change("same-id", "b").is_empty());
}
