//! A consumer of the renderer entry for custom GPUI parts.

use std::{cell::RefCell, rc::Rc};

use gpui_ui_sdk::{
    kernel::{PartContext, Primitive, PrimitiveContext, SlotDefinition, SlotFactory, Subscription},
    renderer::{PrimitiveGeneric, WithFeatures, WithGeneric, keep, release, schema_of, unwatched},
};

struct Panel;
type GenericDeclaration = PrimitiveGeneric<bool, (), bool, bool, ()>;

impl Primitive for Panel {
    const NAME: &'static str = "panel";
    type Options = bool;
    type State = bool;
    type Key = ();

    fn state(options: &bool) -> bool {
        *options
    }

    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(SlotDefinition::new(
            "panel",
            |open, _: &PartContext<Self, ()>| *open,
        ))
    }
}

#[test]
fn renderer_factory_preserves_slots_and_watchers_with_a_generic_declaration() {
    let factory = WithFeatures::<Panel>::default();
    let slots = Rc::clone(&factory.slots);
    let earlier = factory.create("earlier", false);
    let events = Rc::new(RefCell::new(Vec::new()));
    let observer = factory.watch({
        let events = Rc::clone(&events);
        move |instance| {
            let id = instance.id().clone();
            events.borrow_mut().push(format!("keep {id}"));
            let events = Rc::clone(&events);
            Subscription::new(move || events.borrow_mut().push(format!("release {id}")))
        }
    });
    assert_eq!(*events.borrow(), ["keep earlier"]);

    let generic: WithGeneric<Panel, GenericDeclaration> = factory.with_generic();
    assert!(Rc::ptr_eq(&slots, &generic.slots));
    assert!(schema_of(&generic).slots.contains_key("panel"));
    let later = unwatched(|| generic.create("later", true));
    assert!(later.get());
    assert_eq!(*events.borrow(), ["keep earlier"]);

    keep(&later);
    release(&earlier);
    drop(observer);
    release(&later);
    keep(&earlier);
    assert_eq!(
        *events.borrow(),
        [
            "keep earlier",
            "keep later",
            "release earlier",
            "release later"
        ]
    );
}

#[test]
fn a_custom_missing_item_skips_the_renderer_key_callback_but_an_empty_key_does_not() {
    use gpui_ui_sdk::{kernel::ItemKey, renderer::item_key};

    struct Choice(Option<&'static str>);
    impl ItemKey for Choice {
        fn item_key(&self) -> gpui::SharedString {
            self.0.unwrap_or_default().into()
        }

        fn is_null_item(&self) -> bool {
            self.0.is_none()
        }
    }

    let custom = |item: &Choice| {
        assert!(item.0.is_some());
        "custom".into()
    };
    assert_eq!(item_key(&Choice(None), Some(&custom)), "");
    assert_eq!(item_key(&Choice(Some("")), Some(&custom)), "custom");
}

#[gpui::test]
fn a_renderer_scope_shares_the_groups_stop_before_and_after_selection(
    cx: &mut gpui::TestAppContext,
) {
    use gpui_ui_sdk::{
        focus::{
            RovingFocusItem, RovingFocusKey, RovingFocusOptions, RovingMember, RovingOrientation,
            create_roving_focus,
        },
        kernel::Parts,
        renderer::RovingScope,
    };
    let stop = Rc::new(RefCell::new(None));
    let key = RovingFocusKey {
        get: Rc::new({
            let stop = stop.clone();
            move || stop.borrow().clone()
        }),
        set: Rc::new({
            let stop = stop.clone();
            move |value| *stop.borrow_mut() = value
        }),
    };
    let scope = RovingScope {
        group: create_roving_focus(RovingFocusOptions::new("item", key)),
        orientation: Rc::new(|| RovingOrientation::Vertical),
        disabled: Rc::new(|| false),
        follow: Rc::new(|_, _| gpui::Subscription::new(|| {})),
    };
    cx.update(|app| {
        let parts = Parts::default();
        let mut item = |key: &'static str| RovingFocusItem {
            key: key.into(),
            props: Rc::new(RovingMember::default()),
            el: parts.ensure("item", &key.into(), app),
        };
        let first = item("first");
        let second = item("second");
        assert!(scope.claim(&first));
        assert!(!scope.claim(&second));
        stop.replace(Some(second.key.clone()));
        assert_eq!(scope.stop(), Some(second.key.clone()));
        assert!(!scope.claim(&first));
        assert!(scope.claim(&second));
    });
}

#[cfg(feature = "test-support")]
mod mounted {
    use super::*;
    use gpui_ui_sdk::renderer::create_list_snapshots;
    use gpui_ui_sdk::{
        kernel::ListSnapshotKind,
        listbox::{
            Listbox, ListboxController, ListboxOptions, ListboxValue, create_listbox_controller,
        },
        lists::{ListData, ListItem},
        testing::{Mounted, mount},
    };

    type ItemSource = Rc<RefCell<Vec<ListItem>>>;

    struct DataListView<F> {
        source: ItemSource,
        snapshot: F,
        controller: ListboxController,
        rendered: Option<ListData>,
        selected: Rc<[String]>,
    }

    impl<F> gpui::Render for DataListView<F>
    where
        F: FnMut(&ItemSource) -> ListData + 'static,
    {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let items = (self.snapshot)(&self.source);
            self.rendered = Some(Rc::clone(&items));
            let mut options = ListboxOptions::default();
            options.multiple = true;
            options.value = Some(ListboxValue::Multiple(
                self.selected.iter().cloned().map(Into::into).collect(),
            ));
            Listbox::with_options(options)
                .controller(self.controller.clone())
                .items(items)
        }
    }

    fn highlight_b<V: gpui::Render + 'static>(
        view: &mut Mounted<V>,
        controller: &ListboxController,
    ) -> bool {
        view.settle();
        view.context()
            .update(|window, app| controller.highlight(Some(&"b".into()), window, app))
    }

    fn option_label<V: gpui::Render + 'static>(view: &mut Mounted<V>) -> String {
        let tree = view.accessibility_tree().unwrap();
        let option = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "ListBoxOption")
            .unwrap();
        option["aria"]["label"].as_str().unwrap().to_owned()
    }

    #[gpui::test]
    fn renderer_list_snapshot_updates_mounted_listbox_when_data_is_mutated_or_replaced(
        cx: &mut gpui::TestAppContext,
    ) {
        let items = |disabled| {
            Rc::new(RefCell::new(vec![
                ListItem::new("b", "Banana").disabled(disabled),
            ]))
        };
        let controller = create_listbox_controller();
        let mut controlled = create_list_snapshots(
            ListSnapshotKind::Controlled,
            |values: &RefCell<Vec<String>>| values.borrow().clone(),
        );
        let values = Rc::new(RefCell::new(vec!["b".to_string()]));
        let selected = controlled(&values);
        assert!(Rc::ptr_eq(
            &selected,
            &controlled(&Rc::new(RefCell::new(vec!["b".to_string()])))
        ));
        let mut view = mount(cx, |_, _| DataListView {
            source: items(false),
            selected,
            snapshot: create_list_snapshots(
                ListSnapshotKind::Data,
                |items: &RefCell<Vec<ListItem>>| {
                    items.borrow().iter().cloned().map(Into::into).collect()
                },
            ),
            controller: controller.clone(),
            rendered: None,
        });
        let root = view.root().clone();
        assert_eq!(
            controller.get_value(),
            Some(ListboxValue::Multiple(vec!["b".into()]))
        );
        assert_eq!(option_label(&mut view), "Banana");
        let initial = view.read(|view, _, _| view.rendered.clone().unwrap());
        assert!(highlight_b(&mut view, &controller));
        assert!(Rc::ptr_eq(
            &initial,
            &view.read(|view, _, _| view.rendered.clone().unwrap())
        ));

        root.update(view.context(), |view, cx| {
            values.borrow_mut().clear();
            view.selected = controlled(&values);
            let mut items = view.source.borrow_mut();
            items[0].disabled = true;
            items[0].label = "Changed".into();
            cx.notify();
        });
        assert!(!highlight_b(&mut view, &controller));
        assert_eq!(controller.get_value(), Some(ListboxValue::Multiple(vec![])));
        assert_eq!(option_label(&mut view), "Changed");
        let mutated = view.read(|view, _, _| view.rendered.clone().unwrap());
        assert!(!Rc::ptr_eq(&initial, &mutated));

        root.update(view.context(), |view, cx| {
            let replacement = view.source.borrow().clone();
            view.source = Rc::new(RefCell::new(replacement));
            cx.notify();
        });
        assert!(!highlight_b(&mut view, &controller));
        let replaced = view.read(|view, _, _| view.rendered.clone().unwrap());
        assert_eq!(mutated, replaced);
        assert!(!Rc::ptr_eq(&mutated, &replaced));

        root.update(view.context(), |view, cx| {
            view.source = items(false);
            cx.notify();
        });
        assert!(highlight_b(&mut view, &controller));
        assert_eq!(option_label(&mut view), "Banana");
    }
}
