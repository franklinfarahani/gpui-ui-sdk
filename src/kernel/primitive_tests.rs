//! Upstream `test/part*.test.ts`, `primitive-*.test.ts`, `asleep.test.ts` and `follow-*.test.ts`.
//! Uses real GPUI handles, with an explicit binding guard for mount and unmount.

use super::*;
use gpui::{App, TestAppContext, accesskit::Role};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
struct Options {
    asleep: bool,
    count: Option<u32>,
    live: Option<u32>,
    log: Rc<RefCell<Vec<&'static str>>>,
}

struct List {
    extensions: Cell<u32>,
    pressed: Cell<u32>,
}

#[derive(Clone)]
struct Item(u32, &'static str);
impl Primitive for List {
    type Options = Options;
    type State = (u32, u32);
    type Key = u8;
    const NAME: &'static str = "list";
    const LIVE: &'static [u8] = &[1];
    fn state(_: &Options) -> Self::State {
        (2, 0)
    }
    fn options() -> PropSchema {
        PropSchema::default().with("count", PropKind::Number)
    }
    fn project(options: &Options, _: &Self::State) -> StatePatch<Self::State, u8> {
        let mut patch = StatePatch::default();
        if let Some(count) = options.count {
            patch.set(0, |state: &mut Self::State| &mut state.0, count);
        }
        if let Some(live) = options.live {
            patch.set(1, |state| &mut state.1, live);
        }
        patch
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        context.options().log.borrow_mut().push("setup");
        Self {
            extensions: Cell::new(0),
            pressed: Cell::new(0),
        }
    }
    fn asleep(options: &Options) -> bool {
        options.asleep
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(
                SlotDefinition::new("item", |state, part: &PartContext<List, Item>| {
                    state.0 == part.props.0
                })
                .props(
                    PropSchema::default()
                        .with("value", PropKind::Key)
                        .with("label", PropKind::String),
                )
                .key(|props| props.0.to_string().into())
                .role(Role::ListBoxOption)
                .focusable(|_, _| Focusable::No)
                .selects(selects::<List, Item>(
                    0,
                    "count",
                    |part| vec![part.props.0.to_string().into()],
                    |state| state.0.into(),
                ))
                .live(live::<List, Item>(|state, part, attrs| {
                    attrs.selected = Some(state.0 == part.props.0);
                }))
                .attrs(|_, part| Attrs {
                    label: Some(part.props.1.into()),
                    ..Attrs::default()
                })
                .present(|_, part| !part.props.1.is_empty())
                .press(|part, _, _, _| part.instance.pressed.set(part.props.0))
                .asleep(|part| {
                    part.instance.options().log.borrow_mut().push("early");
                    None
                })
                .bind(|part| {
                    let log = part.instance.options().log.clone();
                    log.borrow_mut().push("bind");
                    Some(Subscription::new(move || log.borrow_mut().push("unbind")))
                }),
            )
            .slot(SlotDefinition::new(
                "root",
                |_, _: &PartContext<List, ()>| (),
            ))
    }
}

fn item(
    instance: &Rc<PrimitiveInstance<List>>,
    value: u32,
    label: &'static str,
    cx: &mut App,
) -> Part<List, Item, bool> {
    instance
        .part(
            "item",
            BaseSlotProps::default(),
            Rc::new(Item(value, label)),
            cx,
        )
        .unwrap()
}

struct TestView;
impl gpui::Render for TestView {
    fn render(
        &mut self,
        _: &mut gpui::Window,
        _: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        gpui::Empty
    }
}

#[gpui::test]
fn keyed_parts_read_latest_or_explicit_props_and_activate_their_own_value(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("l", Options::default());
    let (_, cx) = cx.add_window_view(|_, _| TestView);
    cx.update(|window, cx| {
        let first = item(&instance, 1, "One", cx);
        let second = item(&instance, 2, "Two", cx);
        assert_eq!(first.key(), "1");
        assert_eq!(second.key(), "2");
        assert_eq!(first.id(), "l");
        assert_eq!(attrs(&first).slot.unwrap(), "list-item");
        assert_eq!(part_attrs(&first).role, Some(Role::ListBoxOption));
        assert!(!part_state(&first));
        assert!(part_state(&second));
        press(&first).unwrap()(window, cx);
        assert_eq!(instance.pressed.get(), 1);
        let last = item(&instance, 1, "Newest", cx);
        assert!(Rc::ptr_eq(&first.props(), &last.props()));
        assert_eq!(part_attrs(&first).label.unwrap(), "Newest");
        first.with_props(Rc::new(Item(1, "Committed")), |preview| {
            assert_eq!(attrs(preview).label.unwrap(), "Committed");
        });
        assert_eq!(part_attrs(&first).label.unwrap(), "Newest");
        assert!(conditional(&first) && part_present(&first));
        first.with_props(Rc::new(Item(1, "")), |view| assert!(!present(view)));
        assert!(present(&first));
        let explicit: Part<List, Item, bool> = instance
            .part(
                "item",
                BaseSlotProps {
                    id: Some("fixed".into()),
                },
                Rc::new(Item(2, "Override")),
                cx,
            )
            .unwrap();
        assert_eq!(explicit.key(), "fixed");
        let context = instance.context();
        context.view_props("item", "1".into(), Rc::new(Item(1, "Preview")), || {
            assert_eq!(context.props::<Item>("item", "1").unwrap().1, "Preview");
        });
        assert_eq!(context.props::<Item>("item", "1").unwrap().1, "Newest");
    });
}

#[gpui::test]
fn slot_keys_use_the_text_of_each_value_unless_an_id_is_supplied(cx: &mut TestAppContext) {
    fn check<T: ItemKey + 'static>(cx: &mut App, value: T, expected: &str) {
        let instance = define_primitive::<List>().create("l", Options::default());
        instance.r#use(Rc::new(Feature {
            slots: SlotFactory::default().slot(
                SlotDefinition::new("entry", |_, _: &PartContext<List, T>| ())
                    .key(ItemKey::item_key),
            ),
            extend: None,
        }));
        let value = Rc::new(value);
        let part = instance
            .part::<T, ()>("entry", BaseSlotProps::default(), value.clone(), cx)
            .unwrap();
        assert_eq!(part.key(), expected);
        let explicit = instance
            .part::<T, ()>(
                "entry",
                BaseSlotProps {
                    id: Some("".into()),
                },
                value,
                cx,
            )
            .unwrap();
        assert_eq!(explicit.key(), "");
    }
    cx.update(|cx| {
        check(cx, 1, "1");
        check(cx, ["2026-01-01", "2026-01-07"], "2026-01-01,2026-01-07");
        check(cx, false, "false");
        check(cx, None::<bool>, "");
        check(cx, vec![Some(1), None, Some(3)], "1,,3");
    });
}

#[gpui::test]
fn bindings_drop_old_keys_retain_listeners_and_restore_props_on_remount(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("l", Options::default());
    let context = instance.context();
    cx.update(|cx| {
        for i in 0..100 {
            let part = item(&instance, i, "Temporary", cx);
            assert!(part.el().is_none());
            let bound = bind(&part);
            assert!(context.element("item", None).is_some());
            assert_eq!(context.parts().all("item").len(), 1);
            drop(bound);
            assert!(context.props::<Item>("item", part.key()).is_none());
        }
        let part = item(&instance, 1, "Kept", cx);
        assert!(present(&part));
        assert_eq!(attrs(&part).label.unwrap(), "Kept");
        assert!(context.element("item", Some("1")).is_none());
        assert!(context.element("item", None).is_none());
        assert!(context.props::<Item>("item", "1").is_some());
        let old = bind(&part);
        let mut mount = r#ref(&part);
        mount(true);
        mount(true);
        drop(old);
        assert!(part.el().is_some());
        let calls = Rc::new(Cell::new(0));
        let heard = calls.clone();
        let subscription = subscribe(&part, move |_| heard.set(heard.get() + 1));
        mount(false);
        assert!(context.element("item", Some("1")).is_none());
        instance.store().touch();
        assert_eq!(calls.get(), 1);
        assert!(context.props::<Item>("item", "1").is_some());
        drop(subscription);
        assert!(context.props::<Item>("item", "1").is_none());
        mount(true);
        assert_eq!(context.props::<Item>("item", "1").unwrap().1, "Kept");
        mount(false);
        let replacement = item(&instance, 1, "Replacement", cx);
        mount(true);
        assert!(replacement.el().is_some());
        assert_eq!(context.props::<Item>("item", "1").unwrap().1, "Replacement");
        mount(false);
        let _subscription = subscribe(&part, |_| {});
        assert_eq!(context.props::<Item>("item", "1").unwrap().1, "Replacement");
    });
}

#[gpui::test]
fn sleeping_bindings_wake_once_and_skip_parts_that_left(cx: &mut TestAppContext) {
    let log = Rc::new(RefCell::new(vec![]));
    let factory = define_primitive::<List>();
    let instance = factory.create(
        "h",
        Options {
            asleep: true,
            log: log.clone(),
            ..Options::default()
        },
    );
    let (_, cx) = cx.add_window_view(|_, _| TestView);
    cx.update(|window, cx| {
        let first = item(&instance, 1, "One", cx);
        drop(bind(&first));
        let bound = bind(&first);
        assert!(first.api().is_none());
        assert_eq!(*log.borrow(), ["early", "early"]);
        press(&first).unwrap()(window, cx);
        assert_eq!(instance.api().pressed.get(), 1);
        assert!(first.api().is_some());
        drop(bound);
        assert_eq!(*log.borrow(), ["early", "early", "setup", "bind", "unbind"]);
        let other = factory.create(
            "b",
            Options {
                asleep: true,
                ..Options::default()
            },
        );
        let part = item(&other, 1, "One", cx);
        assert!(part.api().is_none());
        other.set_options(Options::default());
        assert!(part.api().is_some());
    });
}

#[gpui::test]
fn feature_slots_extend_only_the_using_instance_once(cx: &mut TestAppContext) {
    let factory = define_primitive::<List>();
    let schema = schema_of(&factory);
    assert!(std::ptr::eq(schema, schema_of(&factory)));
    assert!(matches!(
        schema.options.fields["debug"],
        PropSpec::Kind(PropKind::Boolean)
    ));
    assert!(matches!(
        schema.slots["item"].fields["value"],
        PropSpec::Kind(PropKind::Key)
    ));
    assert!(schema.slots["root"].fields.is_empty());
    let used = factory.create("a", Options::default());
    let other = factory.create("b", Options::default());
    let feature = Rc::new(Feature {
        slots: SlotFactory::default().slot(SlotDefinition::new(
            "badge",
            |state, _: &PartContext<List, ()>| state.0,
        )),
        extend: Some(|api| api.extensions.set(api.extensions.get() + 1)),
    });
    used.r#use(feature.clone());
    used.r#use(feature);
    assert_eq!(used.extensions.get(), 1);
    assert_eq!(other.extensions.get(), 0);
    cx.update(|cx| {
        let badge = used
            .part::<(), u32>("badge", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        assert_eq!(attrs(&badge).slot.unwrap(), "list-badge");
        assert_eq!(part_state(&badge), 2);
        assert!(
            other
                .part::<(), u32>("badge", BaseSlotProps::default(), Rc::new(()), cx)
                .is_none()
        );
        assert_eq!(attrs(&item(&used, 1, "Item", cx)).label.unwrap(), "Item");
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn an_unused_feature_slot_warns_and_does_not_create_a_part(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("unextended", Options::default());
    cx.update(|cx| {
        dev::WARNINGS.take();
        assert!(
            instance
                .part::<(), u32>("badge", BaseSlotProps::default(), Rc::new(()), cx)
                .is_none()
        );
        assert!(instance.context().parts().lookup("badge", "").is_none());
        let warnings = dev::WARNINGS.take();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(r#"the "badge" part isn't defined"#));
    });
}

#[gpui::test]
fn live_attributes_project_from_state_on_each_read(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create(
        "filtered",
        Options {
            count: Some(2),
            ..Options::default()
        },
    );
    instance.r#use(Rc::new(Feature {
        slots: SlotFactory::default().slot(
            SlotDefinition::new("option", |_, _: &PartContext<List, Item>| ())
                .key(|props| props.0.to_string().into())
                .role(Role::ListBoxOption)
                .live(live::<List, Item>(|state, part, attrs| {
                    attrs.hidden = part.props.0 != state.0;
                })),
        ),
        extend: None,
    }));
    cx.update(|cx| {
        let make = |value, label, cx: &mut App| {
            instance
                .part::<Item, ()>(
                    "option",
                    BaseSlotProps::default(),
                    Rc::new(Item(value, label)),
                    cx,
                )
                .unwrap()
        };
        let apple = make(1, "Apple", cx);
        let banana = make(2, "Banana", cx);
        assert!(attrs(&apple).hidden);
        assert!(!attrs(&banana).hidden);
        assert_eq!(attrs(&banana).role, Some(Role::ListBoxOption));

        instance.set_options(Options {
            count: Some(1),
            ..Options::default()
        });
        assert!(!attrs(&apple).hidden);
        assert!(attrs(&banana).hidden);
        assert_eq!(attrs(&banana).role, Some(Role::ListBoxOption));
    });
}

#[gpui::test]
fn part_props_require_a_matching_concrete_type(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("typed", Options::default());
    cx.update(|cx| {
        let part = item(&instance, 1, "Apple", cx);
        let _bound = bind(&part);
        let context = instance.context();
        let props: Rc<Item> = context.props("item", "1").unwrap();
        assert_eq!(props.1, "Apple");
        assert!(context.props::<String>("item", "1").is_none());

        let handles = elements(context, "item");
        assert_eq!(handles.len(), 1);
        let props: Rc<Item> = handles[0].props().unwrap();
        assert_eq!(props.1, "Apple");
        assert!(handles[0].props::<String>().is_none());
    });
}

#[test]
fn nested_options_reach_later_listeners_and_supply_the_final_projection() {
    let options = |count| Options {
        count: Some(count),
        ..Options::default()
    };
    let factory = define_primitive::<List>();
    let instance = factory.create("live", options(1));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let weak = Rc::downgrade(&instance);
    instance.context().on_options(move |next, _| {
        if next.count == Some(2) {
            weak.upgrade().unwrap().set_options(options(3));
        }
        None
    });
    instance.context().on_options({
        let seen = seen.clone();
        move |next, projected| {
            seen.borrow_mut()
                .push((next.count.unwrap(), projected.unwrap().0));
            None
        }
    });
    instance.set_options(options(2));
    assert_eq!(instance.get(), factory.create("fresh", options(3)).get());
    assert_eq!(instance.options().count, Some(3));
    assert_eq!(seen.take(), [(3, 3), (3, 2)]);
}

#[test]
fn preview_delivery_and_render_version_respect_live_keys_and_listener_writes() {
    let instance = define_primitive::<List>().create(
        "l",
        Options {
            count: Some(3),
            ..Options::default()
        },
    );
    let live = Options {
        live: Some(1),
        ..Options::default()
    };
    assert_eq!(instance.preview(&live, true), None);
    assert_eq!(instance.preview(&live, false), Some((3, 1)));
    let version = render_version(&instance);
    instance.set_options(live);
    assert_eq!(render_version(&instance), version);
    assert_eq!(instance.view((4, 1), || instance.get()), (4, 1));
    assert_eq!(instance.get(), (3, 1));
    let store = instance.store().clone();
    instance.context().on_options(move |_, synced| {
        assert_eq!(synced, Some(&(5, 1)));
        store.update(vec![1], false, |state| state.1 = 9);
        Some(ChangeSource::Keyboard)
    });
    let _heard = instance.store().subscribe(|update| {
        if update.delivered {
            assert_eq!(Cause::current().source, Some(ChangeSource::Keyboard));
        }
    });
    instance.set_options(Options {
        count: Some(5),
        ..Options::default()
    });
    assert_eq!(instance.get(), (5, 9));
    assert_eq!(render_version(&instance), version + 1);
}

#[test]
fn followed_options_land_before_writes_and_freeze_after_destroy() {
    let instance = define_primitive::<List>().create("l", Options::default());
    let gone = Rc::new(Cell::new(false));
    let stopped = gone.clone();
    let count = Rc::new(Cell::new(7));
    let current = count.clone();
    instance.follow(move || {
        assert!(!stopped.get());
        Rc::new(Options {
            count: Some(current.get()),
            ..Options::default()
        })
    });
    assert_eq!(instance.get(), (7, 0));
    instance
        .store()
        .update(vec![1], false, |state| state.1 = state.0);
    assert_eq!(instance.get(), (7, 7));
    count.set(9);
    assert_eq!(instance.get(), (9, 7));
    instance.destroy();
    gone.set(true);
    assert_eq!(instance.get(), (9, 7));
}

#[test]
fn followed_options_settle_when_a_listener_writes() {
    let instance = define_primitive::<List>().create("l", Options::default());
    instance.follow(|| {
        Rc::new(Options {
            count: Some(5),
            ..Options::default()
        })
    });
    let store = instance.store().clone();
    let _listener = instance.subscribe(move || {
        let count = store.get().0;
        store.update(vec![1], false, |state| state.1 = count);
    });
    instance.set_options(Options {
        count: Some(5),
        ..Options::default()
    });
    assert_eq!(instance.get(), (5, 5));
    assert_eq!(writes(instance.store()), 1);
}

#[gpui::test]
fn native_listener_guard_releases_the_callback_before_the_frame_ends(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| TestView);
    cx.update(|window, cx| {
        let mut target = gpui::Interactivity::default();
        let mut dispatch = None;
        let count = Rc::new(Cell::new(0));
        let heard = count.clone();
        let subscription = on(
            &mut target,
            |_, listener| dispatch = Some(listener),
            move |_: &gpui::KeyDownEvent, _, _| heard.set(heard.get() + 1),
        );
        let dispatch = dispatch.unwrap();
        let event = gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        dispatch(&event, window, cx);
        drop(subscription);
        dispatch(&event, window, cx);
        assert_eq!(count.get(), 1);
        let _native = on(&mut target, gpui::Interactivity::on_key_down, |_, _, _| {});
    });
}

#[test]
fn local_writes_own_overlapping_followed_keys() {
    let instance = define_primitive::<List>().create("l", Options::default());
    instance.follow(|| {
        Rc::new(Options {
            count: Some(7),
            live: Some(3),
            ..Default::default()
        })
    });
    let updates = Rc::new(RefCell::new(Vec::new()));
    let heard = updates.clone();
    let _guard = instance.store().subscribe(move |update| {
        heard
            .borrow_mut()
            .push((update.previous, update.changed.clone(), update.delivered));
    });
    assert!(instance.store().update(vec![0], false, |state| state.0 = 7));
    assert_eq!(
        *updates.borrow(),
        [((2, 0), vec![1], true), ((2, 3), vec![0], false)]
    );
    assert_eq!(writes(instance.store()), 1);
}

#[test]
fn destruction_preserves_unrelated_writes_without_an_intervening_read() {
    let instance = define_primitive::<List>().create("l", Options::default());
    instance.follow(|| {
        Rc::new(Options {
            count: Some(7),
            ..Default::default()
        })
    });
    instance
        .store()
        .update(vec![1], false, |state| state.1 = state.0);
    instance.destroy();
    assert_eq!(instance.get(), (7, 7));
}

#[gpui::test]
fn already_created_parts_read_the_current_feature(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("l", Options::default());
    cx.update(|cx| {
        let before = item(&instance, 1, "One", cx);
        assert!(!part_state(&before));
        instance.r#use(Rc::new(Feature {
            slots: SlotFactory::default().slot(
                SlotDefinition::new("item", |_, _: &PartContext<List, Item>| true)
                    .key(|props| props.0.to_string().into())
                    .present(|_, _| false)
                    .role(Role::Button),
            ),
            extend: None,
        }));
        assert!(part_state(&before));
        assert!(!present(&before));
        assert_eq!(attrs(&before).role, Some(Role::Button));
        assert!(press(&before).is_none());
    });
}

#[gpui::test]
fn public_handlers_activate_with_latest_props_and_wake_on_keyboard(cx: &mut TestAppContext) {
    use gpui::{InteractiveElement, KeyUpEvent, Keystroke, div};
    struct Button {
        instance: Rc<PrimitiveInstance<List>>,
        focus: gpui::FocusHandle,
    }
    impl gpui::Render for Button {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let part = self
                .instance
                .part::<Item, bool>(
                    "item",
                    BaseSlotProps {
                        id: Some("same".into()),
                    },
                    Rc::new(Item(1, "Before")),
                    cx,
                )
                .unwrap();
            let native = handlers(&part);
            self.instance
                .part::<Item, bool>(
                    "item",
                    BaseSlotProps {
                        id: Some("same".into()),
                    },
                    Rc::new(Item(2, "After")),
                    cx,
                )
                .unwrap();
            native.apply(div().id("item").track_focus(&self.focus))
        }
    }
    let instance = define_primitive::<List>().create(
        "l",
        Options {
            asleep: true,
            ..Options::default()
        },
    );
    let (view, cx) = cx.add_window_view(|_, cx| Button {
        instance: instance.clone(),
        focus: cx.focus_handle(),
    });
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    assert!(instance.awake().is_none());
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    assert_eq!(instance.awake().map(|api| api.pressed.get()), Some(2));
}

#[test]
fn primitives_created_in_setup_follow_the_outer_lifecycle() {
    type Log = Rc<RefCell<Vec<&'static str>>>;

    struct Node(Option<Rc<PrimitiveInstance<Self>>>);
    impl Primitive for Node {
        const NAME: &'static str = "node";
        type Options = (Log, bool);
        type State = ();
        type Key = ();

        fn state(_: &Self::Options) -> Self::State {}

        fn setup(context: &PrimitiveContext<Self>) -> Self {
            let (log, has_child) = &*context.options();
            let events = log.clone();
            let (start, stop) = if *has_child {
                ("outer start", "outer stop")
            } else {
                ("inner start", "inner stop")
            };
            context.when_kept(move || {
                events.borrow_mut().push(start);
                let events = events.clone();
                Some(move || events.borrow_mut().push(stop))
            });
            Self(
                has_child.then(|| define_primitive::<Self>().create("inner", (log.clone(), false))),
            )
        }
    }

    let log = Log::default();
    let outer = unwatched(|| define_primitive::<Node>().create("outer", (log.clone(), true)));
    assert!(log.borrow().is_empty());
    keep(&outer);
    assert_eq!(*log.borrow(), ["outer start", "inner start"]);
    outer.api().0.as_ref().unwrap().destroy();
    assert_eq!(*log.borrow(), ["outer start", "inner start", "inner stop"]);
    release(&outer);
    keep(&outer);
    outer.destroy();
    assert_eq!(
        *log.borrow(),
        [
            "outer start",
            "inner start",
            "inner stop",
            "outer stop",
            "outer start",
            "outer stop",
        ]
    );
}

#[gpui::test]
fn a_later_component_subscription_runs_before_a_plain_part(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("list", Options::default());
    cx.update(|cx| {
        let root = instance
            .part::<(), ()>("root", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        let _part = subscribe(&root, {
            let log = log.clone();
            move |_| log.borrow_mut().push("part")
        });
        let _component = instance.subscribe({
            let log = log.clone();
            move || log.borrow_mut().push("component")
        });
        instance
            .store()
            .update(vec![0], false, |state| state.0 += 1);
        assert_eq!(log.take(), ["component", "part"]);
    });
}

#[gpui::test]
fn selected_keys_follow_committed_props_and_reach_only_moved_items(cx: &mut TestAppContext) {
    for count in [10, 500, 2000] {
        let instance = define_primitive::<List>().create("list", Options::default());
        cx.update(|cx| {
            let root = instance
                .part::<(), ()>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(selected_keys(&root), "");
            let items: Vec<_> = (0..count).map(|i| item(&instance, i, "One", cx)).collect();
            assert_eq!(
                followed(&items[2], ["count", "live"]),
                ["#keys", "count:2", "live"]
            );
            let before = selected_keys(&items[2]);
            items[2].with_props(Rc::new(Item(7, "Seven")), |preview| {
                assert_ne!(selected_keys(preview), before);
            });
            let log = Rc::new(RefCell::new(Vec::new()));
            let guards: Vec<_> = items
                .iter()
                .enumerate()
                .map(|(index, part)| {
                    let log = log.clone();
                    subscribe(part, move |_| log.borrow_mut().push(index))
                })
                .collect();
            let _component = instance.subscribe({
                let log = log.clone();
                move || log.borrow_mut().push(count as usize)
            });
            assert_eq!(attrs(&items[2]).selected, Some(true));
            instance.store().update(vec![0], false, |state| state.0 = 9);
            assert_eq!(*log.borrow(), [count as usize, 2, 9]);
            assert_eq!(attrs(&items[2]).selected, Some(false));
            assert_eq!(attrs(&items[9]).selected, Some(true));
            drop(guards);
            log.borrow_mut().clear();
            instance.store().update(vec![0], false, |state| state.0 = 2);
            assert_eq!(*log.borrow(), [count as usize]);
            let _next = instance
                .part::<Item, bool>(
                    "item",
                    BaseSlotProps {
                        id: Some("2".into()),
                    },
                    Rc::new(Item(4, "Four")),
                    cx,
                )
                .unwrap();
            assert_ne!(selected_keys(&items[2]), before);
        });
    }
}

#[gpui::test]
fn keyed_subscribers_join_an_active_set_but_not_a_single_callback(cx: &mut TestAppContext) {
    for initial in [1, 2] {
        let instance = define_primitive::<List>().create("keyed", Options::default());
        cx.update(|cx| {
            let current = item(&instance, 2, "current", cx);
            let late = item(&instance, 2, "late", cx);
            let log = Rc::new(RefCell::new(Vec::new()));
            let joined = RefCell::new(None);
            let _first = subscribe(&current, {
                let log = log.clone();
                move |_| {
                    log.borrow_mut().push("first");
                    joined.borrow_mut().get_or_insert_with(|| {
                        let log = log.clone();
                        subscribe(&late, move |_| log.borrow_mut().push("late"))
                    });
                }
            });
            let _second = (initial == 2).then(|| {
                let log = log.clone();
                subscribe(&current, move |_| log.borrow_mut().push("second"))
            });
            instance.store().update(vec![0], false, |state| state.0 = 3);
            if initial == 1 {
                assert_eq!(log.take(), ["first"]);
            } else {
                assert_eq!(log.take(), ["first", "second", "late"]);
            }
            drop(_second);
            instance.store().update(vec![0], false, |state| state.0 = 2);
            assert_eq!(log.take(), ["first", "late"]);
        });
    }
}

#[gpui::test]
fn a_new_reader_can_join_the_field_currently_being_delivered(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("keyed", Options::default());
    instance.r#use(Rc::new(Feature {
        slots: SlotFactory::default().slot(
            SlotDefinition::new("indicator", |_, _: &PartContext<List, ()>| ()).selects(Selects::<
                List,
                (),
            >::reader(
                0,
                "count",
                |_| vec![],
                |_, _, _| true,
            )),
        ),
        extend: None,
    }));
    cx.update(|cx| {
        let current = item(&instance, 2, "current", cx);
        let indicator = instance
            .part::<(), ()>("indicator", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let heard = Rc::new(Cell::new(0));
        let joined = RefCell::new(None);
        let _first = subscribe(&current, {
            let heard = heard.clone();
            move |_| {
                let heard = heard.clone();
                joined.replace(Some(subscribe(&indicator, move |_| {
                    heard.set(heard.get() + 1)
                })));
            }
        });
        instance.store().update(vec![0], false, |state| state.0 = 3);
        assert_eq!(heard.get(), 1);
    });
}

#[gpui::test]
fn unsubscribing_a_list_releases_every_store_callback_and_keyed_group(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("batch", Options::default());
    let store = instance.store();
    let retained = Rc::new(());
    let listener = || {
        let held = retained.clone();
        move |_: &StoreUpdate<(u32, u32), u8>| {
            let _ = &held;
        }
    };
    cx.update(|cx| {
        let guards: Vec<_> = (0..100)
            .map(|key| {
                [
                    store.subscribe(listener()),
                    store.subscribe_skipping(vec![0], listener()),
                    subscribe(&item(&instance, key, "item", cx), listener()),
                    subscribe(&item(&instance, key + 100, "other", cx), listener()),
                ]
            })
            .collect();
        assert_eq!(Rc::strong_count(&retained), 401);
        assert!(!store.narrowed().is_empty());
        drop(guards);
        assert_eq!(Rc::strong_count(&retained), 1);
        assert!(store.narrowed().is_empty());
    });
}

#[gpui::test]
fn a_keyed_write_reaches_the_matching_item_and_indicator_only(cx: &mut TestAppContext) {
    for count in [10, 500, 2000] {
        let instance = define_primitive::<List>().create("list", Options::default());
        instance.r#use(Rc::new(Feature {
            slots: SlotFactory::default().slot(
                SlotDefinition::new("indicator", |_, _: &PartContext<List, Item>| ()).selects(
                    Selects::<List, Item>::reader(
                        0,
                        "checked",
                        |part| vec![part.props.0.to_string().into()],
                        |_, state, notify| {
                            notify(&state.0.to_string());
                            false
                        },
                    ),
                ),
            ),
            extend: None,
        }));
        cx.update(|cx| {
            instance.store().update(vec![0], false, |state| state.0 = 0);
            let log = Rc::new(RefCell::new(Vec::new()));
            let indicator = |value, cx: &mut App| {
                instance
                    .part::<Item, ()>(
                        "indicator",
                        BaseSlotProps {
                            id: Some(format!("indicator-{value}").into()),
                        },
                        Rc::new(Item(value, "")),
                        cx,
                    )
                    .unwrap()
            };
            let checked_item = item(&instance, 1, "Checked item", cx);
            let unchecked_item = item(&instance, 2, "Unchecked item", cx);
            let _guards: Vec<_> = (3..count + 3)
                .map(|value| {
                    let part = indicator(value, cx);
                    subscribe(&part, |_| panic!("unrelated indicator was notified"))
                })
                .collect();
            let matching = indicator(1, cx);
            let other = indicator(2, cx);
            let _matching = subscribe(&matching, {
                let log = log.clone();
                move |_| log.borrow_mut().push("indicator")
            });
            let _other = subscribe(&other, |_| panic!("other indicator was notified"));

            let _checked = subscribe(&checked_item, {
                let log = log.clone();
                move |_| log.borrow_mut().push("item")
            });
            let _unchecked = subscribe(&unchecked_item, |_| panic!("other item was notified"));
            instance.store().update(vec![0], false, |state| state.0 = 1);
            let mut actual = log.take();
            actual.sort_unstable();
            assert_eq!(actual, ["indicator", "item"]);
        });
    }
}

#[gpui::test]
fn connected_elements_follow_current_tree_order(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("list", Options::default());
    let (view, cx) = cx.add_window_view(|_, _| TestView);
    cx.update(|_, cx| {
        let parts = instance.context().parts();
        let a = item(&instance, 1, "One", cx);
        let b = item(&instance, 2, "Two", cx);
        let bound_a = bind(&a);
        let _bound_b = bind(&b);
        let keys = || {
            elements(instance.context(), "item")
                .iter()
                .map(|handle| handle.props::<Item>().unwrap().0)
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(), [1, 2]);
        parts.begin_frame();
        parts.join("item", b.key(), view.entity_id(), cx);
        parts.join("item", a.key(), view.entity_id(), cx);
        assert_eq!(keys(), [2, 1]);
        drop(bound_a);
        assert_eq!(keys(), [2]);
    });
}

#[gpui::test]
fn mounted_groups_and_their_parent_follow_layout_despite_reverse_binding(cx: &mut TestAppContext) {
    use crate::parts::{PartElement, PartSpec, Provide};
    use gpui::{ParentElement, div};

    struct Row;
    impl PartSpec for Row {
        type Primitive = List;
        type Props = Item;
        type State = bool;

        fn slot() -> SlotDefinition<List, Item, bool> {
            SlotDefinition::new(
                "item",
                |state: &(u32, u32), part: &PartContext<List, Item>| state.0 == part.props.0,
            )
        }
    }

    struct Tree(Rc<PrimitiveInstance<List>>);
    impl gpui::Render for Tree {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            self.0.context().parts().begin_frame();
            let row = |key| PartElement::<Row>::with_props(Item(key, "Row"));
            Scope::current().with(self.0.clone()).wrap(
                row(0)
                    .child(div().children((1..=20).map(row)))
                    .child(div())
                    .child(div().children((21..=40).map(row))),
            )
        }
    }

    let instance = define_primitive::<List>().create("groups", Options::default());
    let keys = || {
        elements(instance.context(), "item")
            .iter()
            .map(|handle| handle.props::<Item>().unwrap().0)
            .collect::<Vec<_>>()
    };
    let _bindings = cx.update(|cx| {
        (0..=40)
            .rev()
            .map(|key| bind(&item(&instance, key, "Row", cx)))
            .collect::<Vec<_>>()
    });
    assert_eq!(keys(), (0..=40).rev().collect::<Vec<_>>());
    let (_, cx) = cx.add_window_view(|_, _| Tree(instance.clone()));
    crate::testing::settle(cx);
    assert_eq!(keys(), (0..=40).collect::<Vec<_>>());
}

#[gpui::test]
fn late_bindings_follow_kept_items_until_layout_supplies_their_order(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("late", Options::default());
    cx.update(|cx| {
        let parts = instance.context().parts();
        let _first = bind(&item(&instance, 1, "One", cx));
        let _second = bind(&item(&instance, 2, "Two", cx));
        parts.begin_frame();
        let _third = bind(&item(&instance, 3, "Three", cx));
        let _fourth = bind(&item(&instance, 4, "Four", cx));
        let keys = elements(instance.context(), "item")
            .iter()
            .map(|handle| handle.props::<Item>().unwrap().0)
            .collect::<Vec<_>>();
        assert_eq!(keys, [1, 2, 3, 4]);
        assert_eq!(parts.first("item").unwrap().key().as_ref(), "1");
    });
}

#[gpui::test]
fn sparse_and_bulk_joins_use_the_new_layout_order(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| TestView);
    cx.update(|_, cx| {
        for (before, added, after) in [(500, 2, 500), (20, 400, 0)] {
            let instance = define_primitive::<List>().create("joins", Options::default());
            let parts = instance.context().parts();
            let total = before + added + after;
            let mut bindings = Vec::new();
            for complete in [false, true] {
                parts.begin_frame();
                let mut expected = Vec::new();
                for key in 0..total {
                    let late = (before..before + added).contains(&key);
                    if late && !complete {
                        continue;
                    }
                    if late == complete {
                        bindings.push(bind(&item(&instance, key, "Row", cx)));
                    }
                    parts.join("item", &key.to_string().into(), view.entity_id(), cx);
                    expected.push(key);
                }
                let actual = elements(instance.context(), "item")
                    .iter()
                    .map(|handle| handle.props::<Item>().unwrap().0)
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected);
            }
        }
    });
}

#[gpui::test]
fn removing_two_bindings_preserves_the_other_998_in_order(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("leaves", Options::default());
    let mut bindings = cx.update(|cx| {
        (0..1000)
            .map(|key| bind(&item(&instance, key, "Row", cx)))
            .collect::<Vec<_>>()
    });
    let keys = || {
        elements(instance.context(), "item")
            .iter()
            .map(|handle| handle.props::<Item>().unwrap().0)
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(), (0..1000).collect::<Vec<_>>());
    drop(bindings.remove(507));
    drop(bindings.remove(3));
    assert_eq!(
        keys(),
        (0..1000)
            .filter(|&key| key != 3 && key != 507)
            .collect::<Vec<_>>()
    );
}

#[test]
fn derivations_see_prior_fields_in_previews_delivery_and_local_writes() {
    let instance = define_primitive::<List>().create("derived", Options::default());
    let context = instance.context();
    context.derive_from_options(|_, synced, _| {
        let mut result = StatePatch::default();
        result.set(1, |state: &mut (u32, u32)| &mut state.1, synced.0 + 1);
        result
    });
    let store = instance.store().clone();
    context.derive_state(false, move |state| {
        assert_eq!(&store.get(), state);
        let mut result = StatePatch::default();
        result.set(1, |state: &mut (u32, u32)| &mut state.1, state.0 * 2);
        result
    });
    let next = Options {
        count: Some(5),
        ..Options::default()
    };
    assert_eq!(instance.preview(&next, false), Some((5, 10)));
    assert_eq!(instance.get(), (2, 0));
    instance.set_options(next);
    assert_eq!(instance.get(), (5, 10));
    instance.store().update(vec![0], false, |s| s.0 = 7);
    assert_eq!(instance.get(), (7, 14));
    instance.store().update(vec![1], false, |s| s.1 = 3);
    assert_eq!(instance.get(), (7, 3));
    instance.follow(|| {
        Rc::new(Options {
            count: Some(9),
            ..Options::default()
        })
    });
    assert_eq!(instance.get(), (9, 18));
    instance.destroy();
}

#[test]
fn watchers_join_earlier_instances_and_stop_on_release_or_drop() {
    let factory = define_primitive::<List>();
    let first = factory.create("first", Options::default());
    let later = unwatched(|| factory.create("later", Options::default()));
    let log = Rc::new(RefCell::new(Vec::new()));
    let observer = factory.watch({
        let log = log.clone();
        move |instance| {
            let id = instance.id().clone();
            log.borrow_mut().push(format!("+{id}"));
            let log = log.clone();
            Subscription::new(move || log.borrow_mut().push(format!("-{id}")))
        }
    });
    assert_eq!(*log.borrow(), ["+first"]);
    keep(&later);
    release(&first);
    keep(&first);
    drop(later);
    drop(observer);
    release(&first);
    assert_eq!(
        *log.borrow(),
        ["+first", "+later", "-first", "+first", "-later", "-first"]
    );
}

#[gpui::test]
fn custom_readers_can_name_one_item_or_wake_the_group(cx: &mut TestAppContext) {
    let instance = define_primitive::<List>().create("grid", Options::default());
    instance.r#use(Rc::new(Feature {
        slots: SlotFactory::default().slot(
            SlotDefinition::new("cell", |_, _: &PartContext<List, Item>| ())
                .key(|props| props.0.to_string().into())
                .selects(Selects::<List, Item>::reader(
                    0,
                    "range",
                    |part| vec![part.handle.key().clone()],
                    |_, state, notify| {
                        if state.0 == 0 {
                            return true;
                        }
                        notify(&state.0.to_string());
                        false
                    },
                )),
        ),
        extend: None,
    }));
    cx.update(|cx| {
        let log = Rc::new(RefCell::new(Vec::new()));
        let _guards = [1, 2, 3].map(|id| {
            let part = instance
                .part::<_, ()>("cell", BaseSlotProps::default(), Rc::new(Item(id, "")), cx)
                .unwrap();
            assert_eq!(followed(&part, ["range"]), ["#keys", "range"]);
            let log = log.clone();
            subscribe(&part, move |_| log.borrow_mut().push(id))
        });
        instance.store().update(vec![0], false, |state| state.0 = 1);
        assert_eq!(log.take(), [1]);
        instance.store().update(vec![0], false, |state| state.0 = 0);
        assert_eq!(log.take(), [1, 2, 3]);
        instance.store().touch();
        assert_eq!(log.take(), [1, 2, 3]);
    });
}

#[test]
fn a_derived_nan_settles_after_one_write() {
    struct Float;
    impl Primitive for Float {
        const NAME: &'static str = "float";
        type Options = ();
        type State = f64;
        type Key = ();
        fn state(_: &()) -> f64 {
            0.0
        }
        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }
    }
    let instance = define_primitive::<Float>().create("float", ());
    let calls = Rc::new(Cell::new(0));
    instance.context().derive_state(true, {
        let calls = calls.clone();
        move |_| {
            calls.set(calls.get() + 1);
            let mut patch = StatePatch::default();
            // Bound recursion even if a repeated NaN starts notifying again.
            if calls.get() <= 5 {
                patch.set((), |value| value, f64::NAN);
            }
            patch
        }
    });
    instance.store().touch();
    assert!(instance.get().is_nan());
    assert_eq!(calls.get(), 2);
    assert_eq!(writes(instance.store()), 2);
}

#[test]
fn typed_patches_preserve_signed_zero_and_skip_repeated_nan() {
    let store = Store::new((0.0f32, f64::NAN), []);
    let mut patch = StatePatch::default();
    patch.set(0, |s: &mut (f32, f64)| &mut s.0, -0.0);
    patch.set(1, |s| &mut s.1, -f64::NAN);
    let _guard = store.subscribe(|update| assert_eq!(update.changed, [0]));
    store.set(patch.clone(), false);
    store.set(patch, false);
    assert!(store.get().0.is_sign_negative());
    assert_eq!(writes(&store), 1);
    assert!(same_slot_state(&f32::NAN, &-f32::NAN));
    assert!(!same_value(&0.0f64, &-0.0));
    assert!(same_value(&vec![f64::NAN], &vec![-f64::NAN]));
    assert!(!same_value(&[0.0f32][..], &[-0.0][..]));
}

#[test]
fn signed_zero_survives_preview_and_listener_writes_during_delivery() {
    struct Coordinates;
    impl Primitive for Coordinates {
        const NAME: &'static str = "coordinates";
        type Options = f32;
        type State = (f32, f32);
        type Key = u8;
        fn state(_: &f32) -> Self::State {
            (0.0, 0.0)
        }
        fn project(x: &f32, _: &Self::State) -> StatePatch<Self::State, u8> {
            let mut patch = StatePatch::default();
            patch.set(0, |s: &mut Self::State| &mut s.0, *x);
            patch
        }
        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }
    }
    let instance = define_primitive::<Coordinates>().create("origin", 0.0);
    assert!(instance.preview(&-0.0, true).unwrap().0.is_sign_negative());
    let store = instance.store().clone();
    instance.context().on_options(move |_, _| {
        let mut patch = StatePatch::default();
        patch.set(1, |s: &mut (f32, f32)| &mut s.1, -0.0);
        store.set(patch, false);
        None
    });
    instance.set_options(-0.0);
    let (x, y) = instance.get();
    assert!(x.is_sign_negative() && y.is_sign_negative());
    assert!(instance.preview(&-0.0, false).is_none());
}

#[test]
fn option_derivation_can_supply_the_first_synchronized_field() {
    let instance = define_primitive::<List>().create("derived", Options::default());
    instance.context().derive_from_options(|_, _, _| {
        let mut patch = StatePatch::default();
        patch.set(0, |s: &mut (u32, u32)| &mut s.0, 3);
        patch
    });
    instance.context().derive_state(true, |state| {
        let mut patch = StatePatch::default();
        patch.set(1, |s: &mut (u32, u32)| &mut s.1, state.0 * 2);
        patch
    });
    assert_eq!(instance.preview(&Options::default(), false), Some((3, 6)));
    instance.set_options(Options::default());
    assert_eq!(instance.get(), (3, 6));
}

#[test]
fn children_created_in_initial_state_follow_the_parent() {
    struct Parent;
    impl Primitive for Parent {
        const NAME: &'static str = "parent";
        type Options = RefCell<Option<Rc<PrimitiveInstance<List>>>>;
        type State = ();
        type Key = ();
        fn state(child: &Self::Options) {
            child.replace(Some(
                define_primitive::<List>().create("child", Options::default()),
            ));
        }
        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }
    }
    for deferred in [true, false] {
        let create = || define_primitive::<Parent>().create("parent", RefCell::default());
        let parent = if deferred {
            unwatched(create)
        } else {
            create()
        };
        let child = parent.options().take().unwrap();
        let active = Rc::new(Cell::new(false));
        child.context().when_kept({
            let active = active.clone();
            move || {
                active.set(true);
                let active = active.clone();
                Some(move || active.set(false))
            }
        });
        assert_eq!(active.get(), !deferred);
        keep(&parent);
        assert!(active.get());
        release(&parent);
        assert!(!active.get());
        keep(&parent);
        parent.destroy();
        assert!(!active.get());
    }
}

#[test]
fn a_watcher_can_release_or_destroy_during_keep() {
    for destroy in [false, true] {
        let factory = define_primitive::<List>();
        let stops = Rc::new(Cell::new(0));
        let _observer = factory.watch({
            let stops = stops.clone();
            move |instance| {
                if destroy {
                    instance.destroy();
                } else {
                    release(instance);
                }
                let stops = stops.clone();
                Subscription::new(move || stops.set(stops.get() + 1))
            }
        });
        let _later = factory.watch(|_| panic!("visited after cancellation"));
        let instance = unwatched(|| factory.create("watched", Options::default()));
        instance
            .context()
            .when_kept(|| -> Option<fn()> { panic!("started after cancellation") });
        keep(&instance);
        assert_eq!(stops.get(), 1);
        instance.destroy();
        assert_eq!(stops.get(), 1);
    }
}

#[test]
fn replacing_a_keep_inside_a_late_watcher_retains_only_the_new_observation() {
    let factory = define_primitive::<List>();
    let instance = factory.create("earlier", Options::default());
    let visits = Rc::new(Cell::new(0));
    let stopped = Rc::new(RefCell::new(Vec::new()));
    let _watch = factory.watch({
        let stopped = stopped.clone();
        let visits = visits.clone();
        move |instance| {
            let visit = visits.get() + 1;
            visits.set(visit);
            if visit == 1 {
                release(instance);
                keep(instance);
            }
            let stopped = stopped.clone();
            Subscription::new(move || stopped.borrow_mut().push(visit))
        }
    });
    assert_eq!(visits.get(), 2);
    assert_eq!(*stopped.borrow(), [1]);
    release(&instance);
    assert_eq!(*stopped.borrow(), [1, 2]);
}

#[test]
fn watcher_replay_follows_mount_order_and_skips_replaced_keeps() {
    let factory = define_primitive::<List>();
    let a = factory.create("a", Options::default());
    let b = factory.create("b", Options::default());
    let visits = Rc::new(RefCell::new(Vec::new()));
    let _watch = factory.watch({
        let visits = visits.clone();
        move |instance| {
            visits.borrow_mut().push(instance.id().clone());
            if instance.id() == "a" {
                release(&b);
                keep(&b);
            }
            Subscription::new(|| {})
        }
    });
    assert_eq!(*visits.borrow(), ["a", "b"]);
    drop(a);
}

#[test]
fn rebinding_from_cleanup_or_start_supersedes_the_interrupted_binding() {
    use super::part::Lease;
    for during_start in [false, true] {
        let lease = Rc::new(Lease::default());
        let log = Rc::new(RefCell::new(Vec::new()));
        let slot = || {
            Rc::new(SlotDefinition::new(
                "test",
                |_, _: &PartContext<List, ()>| (),
            ))
        };
        let replacement = slot();
        let install = {
            let log = log.clone();
            let lease = Rc::downgrade(&lease);
            let replacement = replacement.clone();
            move || {
                let log = log.clone();
                lease
                    .upgrade()
                    .unwrap()
                    .bind(Some(replacement.clone()), || {
                        log.borrow_mut().push("start latest");
                        Subscription::new(move || log.borrow_mut().push("stop latest"))
                    });
            }
        };
        lease.bind(Some(slot()), || {
            let install = install.clone();
            Subscription::new(move || {
                if !during_start {
                    install()
                }
            })
        });
        lease.bind(Some(slot()), || {
            log.borrow_mut().push("start interrupted");
            if during_start {
                install();
            }
            let log = log.clone();
            Subscription::new(move || log.borrow_mut().push("stop interrupted"))
        });
        lease.bind(Some(replacement), || panic!("already bound"));
        if during_start {
            assert_eq!(
                *log.borrow(),
                ["start interrupted", "start latest", "stop interrupted"]
            );
        } else {
            assert_eq!(*log.borrow(), ["start latest"]);
        }
        drop(lease);
        assert_eq!(log.borrow().last(), Some(&"stop latest"));
    }
}

#[cfg(debug_assertions)]
#[test]
fn controlled_warnings_distinguish_initial_defaults_release_and_late_values() {
    #[derive(Default)]
    struct Props {
        value: Option<u32>,
        default_value: Option<u32>,
        open: Option<bool>,
        default_open: Option<bool>,
    }
    struct Field;
    impl Primitive for Field {
        const NAME: &'static str = "field-thing";
        type State = ();
        type Options = Props;
        type Key = ();
        fn options() -> PropSchema {
            PropSchema::default().with("form", PropKind::String)
        }
        fn controlled(o: &Props, mut visit: impl FnMut(&'static str, bool, bool)) {
            visit("value", o.value.is_some(), o.default_value.is_some());
            visit("open", o.open.is_some(), o.default_open.is_some());
        }
        fn state(_: &Props) {}
        fn setup(_: &PrimitiveContext<Self>) -> Self {
            Self
        }
    }
    let warnings = || dev::WARNINGS.take();
    warnings();
    let factory = define_primitive::<Field>();
    let both = || Props {
        value: Some(1),
        default_value: Some(2),
        open: Some(true),
        default_open: Some(false),
    };
    let instance = factory.create("initial", both());
    instance.set_options(both());
    assert_eq!(
        warnings(),
        ["field-thing#initial: got `open` and `defaultOpen`. Pass one."]
    );
    let late = factory.create("late", Props::default());
    late.set_options(both());
    late.set_options(Props {
        value: Some(3),
        ..both()
    });
    assert!(warnings().is_empty());
    for _ in 0..2 {
        late.set_options(Props {
            value: None,
            ..both()
        });
        late.set_options(both());
    }
    let log = warnings();
    assert_eq!(log.len(), 1);
    assert!(log[0].contains("field-thing#late: stopped controlling `value`"));
}

#[cfg(debug_assertions)]
#[gpui::test]
fn slot_roles_check_the_declaration_then_validate_each_live_result_once(cx: &mut TestAppContext) {
    dev::WARNINGS.take();
    let slot = |name| SlotDefinition::new(name, |_, _: &PartContext<List, ()>| ());
    let slots = SlotFactory::default()
        .slot(slot("list").role(Role::ListBox).keys(&["ArrowDown"]))
        .slot(slot("group").role(Role::Group).keys(&["Enter"]))
        .slot(slot("bare").role(Role::ListBoxOption))
        .slot(
            slot("box")
                .role(Role::CheckBox)
                .focusable(|_, _| Focusable::Programmatic)
                .press(|_, _, _, _| {}),
        )
        .slot(
            slot("unset")
                .role(Role::ListBoxOption)
                .focusable(|_, _| Focusable::No)
                .press(|_, _, _, _| {}),
        )
        .slot(
            slot("written")
                .role(Role::ListBoxOption)
                .focusable(|_, _| Focusable::Programmatic)
                .press(|_, _, _, _| {})
                .live(live(|_, _, attrs| attrs.selected = Some(false))),
        )
        .slot(slot("picked").roles(&[Role::Group]).attrs(|_, _| Attrs {
            role: Some(Role::Status),
            ..Default::default()
        }))
        .slot(slot("orientation").role(Role::Group).attrs(|_, _| Attrs {
            role: Some(Role::Slider),
            orientation: Some(gpui::Orientation::Vertical),
            ..Default::default()
        }));
    let messages = dev::WARNINGS.take();
    assert_eq!(messages.len(), 4, "{messages:?}");
    for (message, expected) in messages.iter().zip([
        "no keydown handler",
        "no keydown handler",
        "focus policy",
        "press handler",
    ]) {
        assert!(message.contains(expected), "{message}");
    }
    let instance = define_primitive::<List>().create("p", Options::default());
    instance.r#use(Rc::new(Feature {
        slots,
        extend: None,
    }));
    cx.update(|cx| {
        for name in ["box", "unset", "written", "picked", "orientation"] {
            let part: Part<List, (), ()> = instance
                .part(name, BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            for _ in 0..2 {
                let actual = part_attrs(&part);
                match name {
                    "written" => assert_eq!(actual.selected, Some(false)),
                    "orientation" => assert_eq!(actual.role, Some(Role::Group)),
                    _ => {}
                }
            }
        }
    });
    let messages = dev::WARNINGS.take();
    assert_eq!(messages.len(), 5, "{messages:?}");
    for (message, expected) in messages.iter().zip([
        "aria-checked",
        "aria-selected",
        "declared roles",
        "aria-orientation",
        "list#p: the \"orientation\" part declares its role, and its `attrs` writes one too",
    ]) {
        assert!(message.contains(expected), "{message}");
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn role_diagnostics_name_the_missing_or_unsupported_field(cx: &mut TestAppContext) {
    if !dev::enabled() {
        return;
    }
    dev::WARNINGS.take();
    let slot = |name| SlotDefinition::new(name, |_, _: &PartContext<List, ()>| ());
    let checkbox = |name| {
        slot(name)
            .role(Role::CheckBox)
            .focusable(|_, _| Focusable::Tab)
            .press(|_, _, _, _| {})
    };
    let slider = |name| {
        slot(name).role(Role::Slider).attrs(|_, _| Attrs {
            numeric_range: Some((0., 10., Some(1.))),
            ..Default::default()
        })
    };
    let slots = SlotFactory::default()
        .slot(
            slot("option")
                .role(Role::ListBoxOption)
                .press(|_, _, _, _| {})
                .attrs(|_, _| Attrs {
                    selected: Some(false),
                    ..Default::default()
                }),
        )
        .slot(
            slot("button")
                .role(Role::Button)
                .focusable(|_, _| Focusable::Tab),
        )
        .slot(slider("slider").focusable(|_, _| Focusable::Tab))
        .slot(
            slider("keyed")
                .keys(&["ArrowUp"])
                .on_key_down(|_, _, _, _| {}),
        )
        .slot(slot("unhandled").role(Role::ListBox).keys(&["ArrowDown"]))
        .slot(checkbox("noAttrs"))
        .slot(checkbox("unchecked").attrs(|_, _| Attrs::default()))
        .slot(slot("oriented").role(Role::Group).attrs(|_, _| Attrs {
            orientation: Some(gpui::Orientation::Vertical),
            ..Default::default()
        }))
        .slot(
            slot("named")
                .role(Role::GenericContainer)
                .attrs(|_, _| Attrs {
                    label: Some("Divider".into()),
                    ..Default::default()
                }),
        );
    let instance = define_primitive::<List>().create("p", Options::default());
    instance.r#use(Rc::new(Feature {
        slots,
        extend: None,
    }));
    let cases = [
        ("option", "focus"),
        ("button", "press"),
        ("slider", "on_key_down"),
        ("keyed", "focus"),
        ("unhandled", "keydown"),
        ("noAttrs", "attrs"),
        ("unchecked", "aria-checked"),
        ("oriented", "aria-orientation"),
        ("named", "aria-label"),
    ];
    cx.update(|cx| {
        for (name, _) in cases {
            let part = instance
                .part::<(), ()>(name, Default::default(), Rc::new(()), cx)
                .unwrap();
            let _ = part_attrs(&part);
            let _ = part_attrs(&part);
        }
    });
    let messages = dev::WARNINGS.take();
    assert_eq!(messages.len(), cases.len(), "{messages:?}");
    for (name, field) in cases {
        assert!(
            messages
                .iter()
                .any(|message| message.contains(&format!("\"{name}\"")) && message.contains(field)),
            "{name}: {field}, {messages:?}"
        );
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn required_role_states_distinguish_absence_from_false_or_zero(cx: &mut TestAppContext) {
    if !dev::enabled() {
        return;
    }
    let instance = define_primitive::<List>().create("p", Options::default());
    let cases = [
        ("check", Role::CheckBox, "aria-checked"),
        ("combo", Role::ComboBox, "aria-expanded"),
        ("editable", Role::EditableComboBox, "aria-expanded"),
        ("menuCheck", Role::MenuItemCheckBox, "aria-checked"),
        ("menuRadio", Role::MenuItemRadio, "aria-checked"),
        ("meter", Role::Meter, "aria-valuenow"),
        ("choice", Role::ListBoxOption, "aria-selected"),
        ("radio", Role::RadioButton, "aria-checked"),
        ("slider", Role::Slider, "aria-valuenow"),
        ("switch", Role::Switch, "aria-checked"),
        ("tab", Role::Tab, "aria-selected"),
    ];
    let mut slots = SlotFactory::default();
    for (name, role, _) in cases {
        slots = slots.slot(
            SlotDefinition::new(name, |_, _: &PartContext<List, (Role, bool)>| ())
                .role(role)
                .focusable(|_, _| Focusable::Tab)
                .keys(&[])
                .press(|_, _, _, _| {})
                .live(live(|_, p, attrs| {
                    let (role, valid) = *p.props;
                    match role {
                        Role::Meter | Role::Slider => {
                            attrs.numeric_range = Some((0., 1., valid.then_some(0.)))
                        }
                        Role::ComboBox | Role::EditableComboBox => {
                            attrs.expanded = valid.then_some(false)
                        }
                        Role::ListBoxOption | Role::Tab => attrs.selected = valid.then_some(false),
                        _ => attrs.toggled = valid.then_some(false.into()),
                    }
                })),
        );
    }
    instance.r#use(Rc::new(Feature {
        slots,
        extend: None,
    }));
    dev::WARNINGS.take();
    cx.update(|cx| {
        for (name, role, field) in cases {
            for valid in [true, false, false] {
                let part = instance
                    .part::<(Role, bool), ()>(name, Default::default(), Rc::new((role, valid)), cx)
                    .unwrap();
                let _ = part_attrs(&part);
                if valid {
                    assert!(dev::WARNINGS.take().is_empty(), "{name}");
                }
            }
            let messages = dev::WARNINGS.take();
            assert_eq!(messages.len(), 1, "{name}: {messages:?}");
            assert!(messages[0].contains(field), "{messages:?}");
        }
    });
}

#[cfg(debug_assertions)]
#[gpui::test]
fn role_checks_cover_every_declared_choice_and_explicit_delegation(cx: &mut TestAppContext) {
    if !dev::enabled() {
        return;
    }
    dev::WARNINGS.take();
    let slot = |name| SlotDefinition::new(name, |_, _: &PartContext<List, ()>| ());
    let slots = SlotFactory::default()
        .slot(
            slot("press-only")
                .role(Role::ListBoxOption)
                .press(|_, _, _, _| {}),
        )
        .slot(
            slot("unkeyed")
                .role(Role::ListBox)
                .on_key_down(|_, _, _, _| {}),
        )
        .slot(slot("choices").roles(&[Role::Group, Role::Button, Role::Tree]))
        .slot(slot("delegated").role(Role::ListBox).keys(&[]))
        .slot(
            slot("handled")
                .role(Role::ListBox)
                .keys(&["ArrowDown"])
                .on_key_down(|_, _, _, _| {}),
        )
        .slot(
            slot("input-focus")
                .role(Role::ListBoxOption)
                .focusable(|_, _| Focusable::No)
                .press(|_, _, _, _| {})
                .attrs(|_, _| Attrs {
                    selected: Some(false),
                    ..Default::default()
                }),
        )
        .slot(slot("unlisted").attrs(|state, _| Attrs {
            role: Some(if state.0 == 2 {
                Role::Group
            } else {
                Role::Splitter
            }),
            ..Default::default()
        }))
        .slot(
            slot("line")
                .roles(&[Role::GenericContainer, Role::Splitter])
                .attrs(|state, _| Attrs {
                    role: Some(if state.0 == 2 {
                        Role::Splitter
                    } else {
                        Role::GenericContainer
                    }),
                    orientation: Some(gpui::Orientation::Vertical),
                    ..Default::default()
                }),
        );
    let messages = dev::WARNINGS.take();
    assert_eq!(messages.len(), 5, "{messages:?}");
    for (warning, (slot, need)) in messages.iter().zip([
        ("press-only", "focus policy"),
        ("unkeyed", "keyboard handling"),
        ("choices", "focus policy"),
        ("choices", "press handler"),
        ("choices", "keyboard handling"),
    ]) {
        assert!(
            warning.contains(slot) && warning.contains(need),
            "{warning}"
        );
    }
    let instance = define_primitive::<List>().create("live", Options::default());
    instance.r#use(Rc::new(Feature {
        slots,
        extend: None,
    }));
    cx.update(|cx| {
        let part = |name, cx: &mut App| {
            instance
                .part::<(), ()>(name, Default::default(), Rc::new(()), cx)
                .unwrap()
        };
        let unlisted = part("unlisted", cx);
        let line = part("line", cx);
        assert_eq!(part_attrs(&unlisted).role, Some(Role::Group));
        assert_eq!(part_attrs(&line).role, Some(Role::Splitter));
        assert_eq!(part_attrs(&part("input-focus", cx)).selected, Some(false));
        assert!(dev::WARNINGS.take().is_empty());
        for count in [3, 2, 3] {
            instance.set_options(Options {
                count: Some(count),
                ..Default::default()
            });
            assert_eq!(
                part_attrs(&line).role,
                Some(if count == 2 {
                    Role::Splitter
                } else {
                    Role::GenericContainer
                })
            );
            assert_eq!(
                part_attrs(&unlisted).role,
                Some(if count == 2 {
                    Role::Group
                } else {
                    Role::Splitter
                })
            );
        }
    });
    let messages = dev::WARNINGS.take();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].contains("line") && messages[0].contains("aria-orientation"));
    assert!(messages[1].contains("unlisted") && messages[1].contains("roles"));
}

#[cfg(debug_assertions)]
#[test]
fn built_in_slot_declarations_meet_their_role_requirements() {
    // Register each Primitive just as the renderer does, including both
    // specializations of the shared segmented date and time editor.
    fn register<P: Primitive>() {
        drop(define_primitive::<P>());
    }
    dev::WARNINGS.take();
    register::<crate::accordion::AccordionApi>();
    register::<crate::avatar::AvatarPrimitive>();
    register::<crate::button::ButtonApi>();
    register::<crate::calendar::CalendarApi>();
    register::<crate::carousel::CarouselApi>();
    register::<crate::checkbox::CheckboxApi>();
    register::<crate::checkbox::CheckboxGroupApi>();
    register::<crate::collapsible::CollapsibleApi>();
    register::<crate::date_input::DateInputApi>();
    register::<crate::date_input::TimeInputApi>();
    register::<crate::field::FieldApi>();
    register::<crate::field::FieldGroupPrimitive>();
    register::<crate::file_input::FileInputApi>();
    register::<crate::form::FormApi>();
    register::<crate::input::InputApi>();
    register::<crate::input::InputGroupApi>();
    register::<crate::input::TextareaApi>();
    register::<crate::label::LabelApi>();
    register::<crate::listbox::ListboxApi>();
    register::<crate::menubar::MenubarApi>();
    register::<crate::meter::MeterPrimitive>();
    register::<crate::navigation_menu::NavigationMenuApi>();
    register::<crate::number_input::NumberInputApi>();
    register::<crate::otp_input::OTPInputApi>();
    register::<crate::pagination::PaginationApi>();
    register::<crate::password_input::PasswordInputApi>();
    register::<crate::progress::ProgressPrimitive>();
    register::<crate::radio::RadioGroupApi>();
    register::<crate::rating::RatingApi>();
    register::<crate::resizable::ResizableApi>();
    register::<crate::scroll_area::ScrollAreaApi>();
    register::<crate::segmented_control::SegmentedControlApi>();
    register::<crate::select::SelectApi>();
    register::<crate::separator::SeparatorPrimitive>();
    register::<crate::slider::SliderApi>();
    register::<crate::switch::SwitchApi>();
    register::<crate::tabs::TabsApi>();
    register::<crate::timeline::TimelineApi>();
    register::<crate::toggle::ToggleApi>();
    register::<crate::toggle::ToggleGroupApi>();
    register::<crate::toolbar::ToolbarApi>();
    register::<crate::tree::TreeApi>();
    register::<crate::waterfall::WaterfallApi>();
    assert_eq!(dev::WARNINGS.take(), Vec::<String>::new());
}
