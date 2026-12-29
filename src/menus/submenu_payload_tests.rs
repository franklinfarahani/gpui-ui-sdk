use super::{Menu, MenuItem, MenuParts};
use crate::kernel::ChangeSource;
use crate::lists::Value;
use crate::menu::{
    MenuCloseOptions, MenuController, MenuOpenChangeReason, MenuOpenOptions, MenuOptions,
    MenuPayloadChangeReason, create_menu_controller,
};
use crate::testing::mount;
use gpui::{SharedString, TestAppContext, div};
use std::{cell::RefCell, rc::Rc};

#[derive(Debug, PartialEq)]
enum ChildChange {
    Payload {
        proposed: Option<Value>,
        previous: Option<Value>,
    },
    Open(Option<Value>),
}

#[gpui::test]
fn submenu_payload_callbacks_and_reads_are_local_while_content_inherits_root(
    cx: &mut TestAppContext,
) {
    let root = create_menu_controller();
    let child_handle = Rc::new(RefCell::new(None::<MenuController>));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let nested_content = Rc::new(RefCell::new(Vec::new()));
    let root_payloads = Rc::new(RefCell::new(Vec::new()));
    let actions = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount(cx, |window, cx| {
        let child = MenuItem::submenu(
            "share",
            "Share",
            vec![MenuItem::action("email", "Email").into()],
        )
        .on_submenu_payload_change({
            let child_handle = child_handle.clone();
            let changes = changes.clone();
            move |proposed, details| {
                let previous = child_handle.borrow().as_ref().unwrap().get_payload();
                assert_eq!(details.reason, MenuPayloadChangeReason::Imperative);
                assert_eq!(details.source, ChangeSource::Programmatic);
                assert!(details.event.is_none());
                if proposed == Some(&Value::from("veto"))
                    || previous == Some(Value::from("rollback"))
                {
                    details.cancel();
                }
                changes.borrow_mut().push(ChildChange::Payload {
                    proposed: proposed.cloned(),
                    previous,
                });
            }
        })
        .on_submenu_open_change({
            let child_handle = child_handle.clone();
            let changes = changes.clone();
            move |open, details| {
                if open {
                    assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                    let payload = child_handle.borrow().as_ref().unwrap().get_payload();
                    if payload == Some(Value::from("rollback")) {
                        details.cancel();
                    }
                    changes.borrow_mut().push(ChildChange::Open(payload));
                }
            }
        });
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                items: vec![child.into()],
                on_payload_change: Some(Rc::new({
                    let root_payloads = root_payloads.clone();
                    move |payload, _| root_payloads.borrow_mut().push(payload.cloned())
                })),
                on_action: Some(Rc::new({
                    let actions = actions.clone();
                    let root = root.clone();
                    move |value, _| {
                        actions
                            .borrow_mut()
                            .push((value.clone(), root.get_payload()));
                        None
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            content: Rc::new({
                let nested_content = nested_content.clone();
                move |state| {
                    if state.nested {
                        nested_content.borrow_mut().push(state.payload);
                    }
                    div()
                }
            }),
            ..Default::default()
        })
    });

    let child = view.read(|_, _, cx| root.submenu(&["File", "share"], cx).unwrap());
    child_handle.replace(Some(child.clone()));
    let payload = |value: &'static str| Some(Value::from(value));
    let options = |value| MenuOpenOptions {
        payload: Some(value),
        ..Default::default()
    };
    view.context().update(|window, cx| {
        drop(root.open(options(payload("Ada")), window, cx));
        assert!(root.is_open());
        assert!(!child.is_open());
        drop(child.open(Default::default(), window, cx));
        assert!(child.is_open());
        assert_eq!(child.get_payload(), None);
    });
    // A root payload followed by a no-payload child open produces no child
    // payload notification. The open notification confirms the child was entered.
    assert_eq!(changes.take(), [ChildChange::Open(None)]);

    view.context().update(|window, cx| {
        drop(child.open(options(payload("Grace")), window, cx));
        drop(child.open(Default::default(), window, cx));
        assert_eq!(child.get_payload(), payload("Grace"));
        drop(child.open(options(payload("veto")), window, cx));
        assert_eq!(child.get_payload(), payload("Grace"));
        assert_eq!(root.get_payload(), payload("Ada"));
    });
    view.settle();
    assert!(view.read(|_, _, cx| child.popup_element(cx).is_some()));
    let rendered = nested_content.take();
    assert!(!rendered.is_empty());
    assert!(rendered.iter().all(|value| *value == payload("Ada")));

    view.context().update(|window, cx| {
        drop(child.open(options(None), window, cx));
        assert_eq!(child.get_payload(), None);
        assert!(child.close(MenuCloseOptions::default(), cx));
        assert!(!child.is_open());
        assert!(root.is_open());
        drop(child.open(options(payload("rollback")), window, cx));
        assert!(!child.is_open());
        assert_eq!(child.get_payload(), None);
        drop(child.open(options(payload("Lin")), window, cx));
        assert!(child.is_open());
        assert_eq!(child.get_payload(), payload("Lin"));
        child.action(Some("email".into()), None, cx);
        assert!(!root.is_open());
        assert!(!child.is_open());
        assert_eq!(root.get_payload(), payload("Ada"));
        assert_eq!(child.get_payload(), None);
    });
    let proposed = |proposed, previous| ChildChange::Payload { proposed, previous };
    assert_eq!(
        changes.take(),
        [
            proposed(payload("Grace"), None),
            proposed(payload("veto"), payload("Grace")),
            proposed(None, payload("Grace")),
            proposed(payload("rollback"), None),
            ChildChange::Open(payload("rollback")),
            proposed(None, payload("rollback")),
            proposed(payload("Lin"), None),
            ChildChange::Open(payload("Lin")),
        ],
    );
    assert_eq!(root_payloads.take(), [payload("Ada")]);
    assert_eq!(
        actions.take(),
        [(SharedString::from("email"), payload("Ada"))]
    );
}
