use super::*;
use crate::kernel::{SlotFactory, define_primitive};
use gpui::{Context, IntoElement, Render, TestAppContext};

#[derive(Default)]
struct Fixture {
    on_unbind: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Primitive for Fixture {
    const NAME: &'static str = "part-key-fixture";
    type Options = ();
    type State = ();
    type Key = ();

    fn state(_: &()) {}
    fn setup(_: &crate::kernel::PrimitiveContext<Self>) -> Self {
        Self::default()
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(
            SlotDefinition::new("item", |_: &(), part: &PartContext<Self, SharedString>| {
                part.props.as_ref().clone()
            })
            .key(Clone::clone)
            .bind(|part| part.instance.on_unbind.take().map(Subscription::new)),
        )
    }
}

struct View;

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

fn item(
    fixture: &Rc<PrimitiveInstance<Fixture>>,
    id: &'static str,
    value: &'static str,
    cx: &mut App,
) -> Part<Fixture, SharedString, SharedString> {
    fixture
        .part(
            "item",
            BaseSlotProps {
                id: Some(id.into()),
            },
            Rc::new(value.into()),
            cx,
        )
        .unwrap()
}

#[gpui::test]
fn keyed_rebinding_keeps_one_entry_in_its_original_position(cx: &mut TestAppContext) {
    let fixture = define_primitive::<Fixture>().create("parts", ());
    let context = fixture.context();
    cx.update(|cx| {
        let a = item(&fixture, "a", "first", cx);
        let b = item(&fixture, "b", "old second", cx);
        let c = item(&fixture, "c", "third", cx);
        let _a = bind(&a);
        let original = bind(&b);
        let _c = bind(&c);
        let second = b.el().unwrap();
        let replacement = item(&fixture, "b", "new second", cx);
        let _replacement = bind(&replacement);
        drop(original);
        assert!(Rc::ptr_eq(&second, &replacement.el().unwrap()));
        let handles = elements(context, "item");
        let keys: Vec<_> = handles.iter().map(|part| part.key().as_ref()).collect();
        assert_eq!(keys, ["a", "b", "c"]);
        assert_eq!(
            handles[1].props::<SharedString>().unwrap().as_ref(),
            "new second"
        );
    });
}

#[gpui::test]
fn replacement_and_unnamed_parts_keep_independent_mounts(cx: &mut TestAppContext) {
    let fixture = define_primitive::<Fixture>().create("parts", ());
    let (view, cx) = cx.add_window_view(|_, _| View);
    cx.update(|_, cx| {
        let initial = item(&fixture, "a", "old", cx);
        let initial_handle = bind(&initial);
        let original = initial.el().unwrap();
        drop(initial_handle);
        assert!(initial.el().is_none());

        let replacement = item(&fixture, "a", "new", cx);
        let _replacement = bind(&replacement);
        assert!(Rc::ptr_eq(&original, &replacement.el().unwrap()));
        assert_eq!(part_state(&replacement), "new");

        let empty = SharedString::default();
        let parts = fixture.context().parts();
        let first = parts.join("separator", &empty, view.entity_id(), cx);
        let second = parts.join("separator", &empty, view.entity_id(), cx);
        assert!(!Rc::ptr_eq(&first, &second));
        assert_eq!(first.key(), "");
        assert_eq!(second.key(), "2");
        assert_eq!(parts.all("separator").len(), 2);
    });
}

#[gpui::test]
fn rebinding_before_previous_cleanup_preserves_both_keys(cx: &mut TestAppContext) {
    let fixture = define_primitive::<Fixture>().create("parts", ());
    cx.update(|cx| {
        let old_last = item(&fixture, "6", "old last", cx);
        let earlier = item(&fixture, "5", "previous", cx);
        let old_last_binding = bind(&old_last);
        let earlier_binding = bind(&earlier);

        let new_last = item(&fixture, "6", "new last", cx);
        let mut last_ref = r#ref(&new_last);
        last_ref(true);
        let new_earlier = item(&fixture, "5", "new previous", cx);
        let mut earlier_ref = r#ref(&new_earlier);
        earlier_ref(true);
        drop(old_last_binding);
        drop(earlier_binding);

        assert_eq!(new_last.el().unwrap().key(), "6");
        assert_eq!(new_earlier.el().unwrap().key(), "5");
        assert_eq!(part_state(&new_last), "new last");
        assert_eq!(part_state(&new_earlier), "new previous");
        last_ref(false);
        assert!(new_last.el().is_none());
        assert!(new_earlier.el().is_some());
    });
}

#[gpui::test]
fn binding_cleanup_can_read_and_rebind_the_connected_part(cx: &mut TestAppContext) {
    let fixture = define_primitive::<Fixture>().create("parts", ());
    cx.update(|cx| {
        let part = Rc::new(item(&fixture, "a", "original", cx));
        let replacement = Rc::new(RefCell::new(None));
        fixture.on_unbind.replace(Some(Box::new({
            let part = part.clone();
            let replacement = replacement.clone();
            move || {
                assert!(part.el().is_some());
                replacement.replace(Some(bind(&part)));
            }
        })));
        let original = bind(&part);
        let handle = part.el().unwrap();
        drop(original);
        assert!(Rc::ptr_eq(&part.el().unwrap(), &handle));
        assert_eq!(elements(fixture.context(), "item").len(), 1);
        drop(replacement.take().unwrap());
        assert!(part.el().is_none());
    });
}

#[gpui::test]
fn saved_ref_and_fresh_part_share_the_handle_after_frame_sweep(cx: &mut TestAppContext) {
    let fixture = define_primitive::<Fixture>().create("parts", ());
    cx.update(|cx| {
        let initial = item(&fixture, "a", "old", cx);
        let mut saved = r#ref(&initial);
        let parts = fixture.context().parts();
        parts.begin_frame();
        parts.begin_frame();
        assert!(parts.lookup("item", "a").is_none());

        let fresh = item(&fixture, "a", "new", cx);
        saved(true);
        assert!(Rc::ptr_eq(&initial.el().unwrap(), &fresh.el().unwrap()));
        assert_eq!(part_state(&initial), "new");
        saved(false);
        assert!(fresh.el().is_none());
    });
}

#[gpui::test]
fn first_connected_part_uses_the_same_frame_order_as_all_parts(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| View);
    let parts = Parts::default();
    cx.update(|_, cx| {
        let a = parts.join("item", &"a".into(), view.entity_id(), cx);
        let _a = a.lease();
        assert_eq!(parts.connected("item", None).unwrap().key(), "a");
        parts.begin_frame();
        parts.join("separator", &SharedString::default(), view.entity_id(), cx);
        let b = parts.join("item", &"b".into(), view.entity_id(), cx);
        let _b = b.lease();
        assert!(Rc::ptr_eq(&parts.all("item")[0], &b));
        assert!(Rc::ptr_eq(&parts.connected("item", None).unwrap(), &b));
        assert!(Rc::ptr_eq(&parts.connected("item", Some("a")).unwrap(), &a));
    });
}

type PressLog = Rc<RefCell<Vec<&'static str>>>;

struct KeyTarget;
impl Primitive for KeyTarget {
    const NAME: &'static str = "key-target";
    type Options = ();
    type State = ();
    type Key = ();
    fn state(_: &()) {}
    fn setup(_: &crate::kernel::PrimitiveContext<Self>) -> Self {
        Self
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(<Self as crate::parts::PartSpec>::slot())
            .slot(press_slot("button").role(Role::Button))
    }
}

type PressProps = (&'static str, PressLog);
fn press_slot(name: SlotName) -> SlotDefinition<KeyTarget, PressProps, ()> {
    SlotDefinition::<KeyTarget, PressProps, ()>::new(name, |_, _| ())
        .focusable(|_, _| Focusable::Tab)
        .press(|part, press, _, _| {
            assert_eq!(press.source, ChangeSource::Keyboard);
            part.props.1.borrow_mut().push(part.props.0);
        })
}

impl crate::parts::PartSpec for KeyTarget {
    type Primitive = Self;
    type Props = PressProps;
    type State = ();
    fn slot() -> SlotDefinition<Self, PressProps, ()> {
        press_slot("hint")
    }
    fn standalone() -> Option<()> {
        Some(())
    }
}

fn keydown(key: &'static str, is_held: bool, cx: &mut gpui::VisualTestContext) -> bool {
    cx.update(|w, cx| {
        w.dispatch_event(
            gpui::PlatformInput::KeyDown(KeyDownEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
                is_held,
                prefer_character_input: false,
            }),
            cx,
        )
        .default_prevented
    })
}

fn release(key: &'static str, cx: &mut gpui::VisualTestContext) {
    cx.simulate_event(KeyUpEvent {
        keystroke: gpui::Keystroke::parse(key).unwrap(),
    });
    cx.run_until_parked();
}

#[gpui::test]
fn button_handlers_share_one_host_in_binding_order(cx: &mut TestAppContext) {
    struct Shared {
        buttons: Rc<PrimitiveInstance<KeyTarget>>,
        log: PressLog,
        focus: FocusHandle,
    }
    impl Render for Shared {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut host = gpui::div().id("shared").track_focus(&self.focus);
            for name in ["card", "button"] {
                let part = self
                    .buttons
                    .part::<_, ()>(
                        "button",
                        BaseSlotProps {
                            id: Some(name.into()),
                        },
                        Rc::new((name, self.log.clone())),
                        cx,
                    )
                    .unwrap();
                host = handlers(&part).apply(host);
            }
            host
        }
    }
    let log = PressLog::default();
    let (view, cx) = cx.add_window_view(|_, cx| Shared {
        buttons: define_primitive::<KeyTarget>().create("buttons", ()),
        log: log.clone(),
        focus: cx.focus_handle(),
    });
    cx.update(|window, cx| view.read(cx).focus.clone().focus(window, cx));
    cx.simulate_keystrokes("space");
    assert!(log.borrow().is_empty());
    release("space", cx);
    assert_eq!(*log.borrow(), ["card", "button"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(*log.borrow(), ["card", "button", "card", "button"]);
    release("enter", cx);
    assert_eq!(log.borrow().len(), 4);
}

#[gpui::test]
fn keyboard_press_follows_the_authored_role_on_the_same_target(cx: &mut TestAppContext) {
    struct Hint(Option<Role>, PressLog, FocusHandle);
    impl Render for Hint {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let role = self.0;
            let child = self.2.clone();
            crate::parts::PartElement::<KeyTarget>::with_props(("hint", self.1.clone()))
                .id("same")
                .render(move |mut props, _, _, _| {
                    props.attrs_mut().role = role;
                    props.apply(gpui::div().child(gpui::div().id("child").track_focus(&child)))
                })
        }
    }
    let log = PressLog::default();
    let (view, cx) = cx.add_window_view(|_, cx| Hint(None, log.clone(), cx.focus_handle()));
    crate::testing::settle(cx);
    let focus = cx.update(|window, cx| {
        window.focus_next(cx);
        window.focused(cx).unwrap()
    });
    for key in ["space", "enter"] {
        assert!(!keydown(key, false, cx));
        release(key, cx);
    }
    assert!(log.borrow().is_empty());
    view.update(cx, |view, cx| {
        view.0 = Some(Role::Button);
        cx.notify();
    });
    crate::testing::settle(cx);
    cx.update(|window, _| assert!(focus.is_focused(window)));
    assert!(keydown("enter", false, cx));
    assert!(keydown("enter", true, cx));
    assert_eq!(*log.borrow(), ["hint"]);
    release("enter", cx);
    assert_eq!(*log.borrow(), ["hint"]);
    cx.simulate_keystrokes("space");
    assert_eq!(*log.borrow(), ["hint"]);
    release("space", cx);
    assert_eq!(*log.borrow(), ["hint", "hint"]);
    cx.update(|window, cx| view.read(cx).2.clone().focus(window, cx));
    crate::testing::settle(cx);
    for key in ["enter", "space"] {
        assert!(!keydown(key, false, cx));
        release(key, cx);
    }
    assert_eq!(*log.borrow(), ["hint", "hint"]);
}

// GPUI keeps dispatch of host accessibility actions private. Capture the
// registered Click handler from the mounted option for an eventless press.
#[gpui::test]
fn virtual_listbox_reports_the_focused_input_modality(cx: &mut TestAppContext) {
    use crate::listbox::{Listbox, ListboxItem, ListboxOptions, create_listbox_controller};
    use gpui::{div, point, prelude::*, px};
    use std::cell::{Cell, RefCell};

    #[derive(Default, Clone)]
    struct Letters {
        modality: Rc<Cell<Option<&'static str>>>,
        root: Rc<RefCell<Option<gpui::FocusHandle>>>,
        press: Rc<RefCell<Option<Activate>>>,
        source: Rc<Cell<Option<ChangeSource>>>,
        controller: crate::listbox::ListboxController,
    }
    impl Render for Letters {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let observed = self.clone();
            let source = self.source.clone();
            let press = self.press.clone();
            Listbox::with_options(
                ListboxOptions::default().on_value_change(move |_, details| {
                    assert_eq!(
                        details.reason,
                        crate::listbox::ListboxValueChangeReason::ItemPress
                    );
                    assert!(details.event.is_none());
                    source.set(Some(details.source));
                }),
            )
            .controller(self.controller.clone())
            .virtual_focus(true)
            .activation(crate::listbox::ListboxActivation::Manual)
            .aria_label("Letter")
            .render(move |props, state, _, _| {
                observed.modality.set(state.modality);
                observed
                    .root
                    .replace(Some(props.focus.as_ref().unwrap().0.clone()));
                props.apply(div().w(px(160.)).h(px(80.)))
            })
            .child(ListboxItem::new("a").child("A").h(px(32.)))
            .child(ListboxItem::new("b").child("B").render(
                move |mut props, _, _, _| {
                    press.replace(props.handlers.a11y_press.take());
                    props.apply(div().h(px(32.)))
                },
            ))
        }
    }

    let letters = Letters {
        controller: create_listbox_controller(),
        ..Default::default()
    };
    let mut view = crate::testing::mount(cx, |_, _| letters.clone());
    view.context().update(|window, _| window.activate_window());
    let check = |view: &mut crate::testing::Mounted<Letters>, expected: Option<&str>| {
        view.settle();
        view.context().update(|window, _| {
            assert_eq!(
                letters.root.borrow().as_ref().unwrap().is_focused(window),
                expected.is_some()
            );
        });
        assert_eq!(letters.modality.get(), expected);
    };
    let outside = point(px(300.), px(180.));
    view.context().simulate_click(outside, Default::default());
    check(&mut view, None);
    view.keys("tab");
    check(&mut view, Some("keyboard"));
    for x in [10., 12., 20.] {
        view.context()
            .simulate_mouse_move(point(px(x), px(45.)), None, Default::default());
        check(
            &mut view,
            Some(if x > 12. { "pointer" } else { "keyboard" }),
        );
    }
    view.keys("ctrl-down");
    check(&mut view, Some("pointer"));
    view.keys("down");
    check(&mut view, Some("keyboard"));
    view.context().update(|window, cx| window.blur(cx));
    check(&mut view, None);
    view.context().simulate_click(outside, Default::default());
    view.context()
        .update(|window, cx| letters.controller.focus(window, cx));
    check(&mut view, Some("pointer"));

    view.context().update(|window, cx| window.blur(cx));
    check(&mut view, None);
    view.context().simulate_click(outside, Default::default());
    letters.source.set(None);
    let mut activate = letters.press.take().unwrap();
    view.context().update(|window, cx| activate(window, cx));
    check(&mut view, Some("keyboard"));
    assert_eq!(letters.source.get(), Some(ChangeSource::Virtual));
    assert_eq!(
        letters
            .controller
            .get_highlighted()
            .unwrap()
            .get::<SharedString>()
            .unwrap(),
        "b"
    );
}
