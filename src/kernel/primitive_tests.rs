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
