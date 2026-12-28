use super::*;
use crate::{
    menu::{MenuController, MenuOptions, create_menu_controller},
    platform::prepare_announcements,
    testing::{Mounted, mount},
};
use gpui::TestAppContext;

// Mounted::accessibility_tree advances two frames. Draw directly after initial
// activation to distinguish the action deadline from live region delivery.
fn tree(view: &mut Mounted<impl Render>) -> Value {
    view.context().update(|window, cx| {
        window.draw(cx).clear(cx);
        serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap()
    })
}

pub(super) fn announcement_regions(view: &mut Mounted<impl Render>) -> (String, String) {
    let tree = tree(view);
    let nodes = tree["nodes"].as_object().unwrap();
    let text = |role: &str| {
        let aria = nodes
            .values()
            .map(|node| &node["aria"])
            .find(|aria| aria["role"] == role)
            .unwrap();
        aria["label"].as_str().unwrap_or_default().to_owned()
    };
    (text("Status"), text("Alert"))
}

struct Page(Entity<Menu>);

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(prepare_announcements(window, cx))
            .child(self.0.clone())
    }
}

type Finish = futures_channel::oneshot::Sender<Result<(), SharedString>>;

fn wait(view: &mut Mounted<Page>, controller: &MenuController, path: &[&str]) -> Finish {
    let (send, receive) = futures_channel::oneshot::channel();
    view.context().update(|_, cx| {
        let task = cx.spawn(async move |_| receive.await.unwrap());
        assert!(controller.wait(path, task, |_| {}, cx));
    });
    view.context().run_until_parked();
    send
}

#[gpui::test]
fn overlapping_menu_waits_share_one_deadline_but_submenus_announce_independently(
    cx: &mut TestAppContext,
) {
    let clock = cx.executor();
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Page(cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    pending_announcement: "Working".into(),
                    items: vec![
                        MenuItem::action("save", "Save").into(),
                        MenuItem::action("print", "Print").into(),
                        MenuItem::submenu(
                            "more",
                            "More",
                            vec![MenuItem::action("send", "Send").into()],
                        )
                        .into(),
                    ],
                    ..Default::default()
                },
                window,
                cx,
            )
            .controller(controller.clone(), cx)
        }))
    });
    view.accessibility_tree().unwrap();
    let first = wait(&mut view, &controller, &["File", "save"]);
    clock.advance_clock(Duration::from_millis(300));
    let second = wait(&mut view, &controller, &["File", "print"]);
    clock.advance_clock(Duration::from_millis(200));
    first.send(Err("Offline".into())).unwrap();
    view.context().run_until_parked();
    let child = wait(&mut view, &controller, &["File", "more", "send"]);
    let empty = (String::new(), String::new());
    let working = ("Working".to_owned(), String::new());
    clock.advance_clock(Duration::from_millis(500));
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(announcement_regions(&mut view), working);
    // Starting a new timer for Print would clear the live region at 1300 ms.
    clock.advance_clock(Duration::from_millis(200));
    assert_eq!(announcement_regions(&mut view), working);
    clock.advance_clock(Duration::from_millis(200));
    assert_eq!(announcement_regions(&mut view), empty);
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(announcement_regions(&mut view), working);
    // A continuous pending period doesn't repeat after the region clears.
    clock.advance_clock(Duration::from_secs(8));
    assert_eq!(announcement_regions(&mut view), empty);
    second.send(Ok(())).unwrap();
    child.send(Ok(())).unwrap();
    view.context().run_until_parked();
}

// GPUI 0.3 omits busy and disabled from debug_a11y_tree_json.
#[test]
fn unavailable_menu_items_only_report_busy_while_pending() {
    for pending in [false, true] {
        let mut node = gpui::accesskit::Node::new(Role::MenuItem);
        mark_disabled_item(&mut node, pending);
        assert!(node.is_disabled());
        assert_eq!(node.is_busy(), pending);
    }
}

#[gpui::test]
fn pending_menu_item_blocks_reentry_without_a_spoken_description(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let calls = Rc::new(RefCell::new(Vec::<Finish>::new()));
    let state = Rc::new(RefCell::new(None));
    let mut view = mount(cx, |window, cx| {
        Page(cx.new(|cx| {
            let calls = calls.clone();
            let state = state.clone();
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new(move |item| {
                    state.replace(Some((item.pending, item.disabled, item.error)));
                    div().child(item.item.label)
                }),
                ..Default::default()
            })
            .with_async_action(move |_| {
                let (send, receive) = futures_channel::oneshot::channel();
                calls.borrow_mut().push(send);
                async move { receive.await.unwrap() }
            })
        }))
    });
    view.accessibility_tree().unwrap();
    view.keys("tab down enter enter");
    assert_eq!(calls.borrow().len(), 1);
    assert_eq!(*state.borrow(), Some((true, false, None)));
    let pending_tree = tree(&mut view);
    let row = pending_tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|node| &node["aria"])
        .find(|aria| aria["role"] == "MenuItem" && aria["label"] == "Save")
        .unwrap();
    assert!(row["description"].is_null(), "{row}");
    assert!(row["on_action"].is_null(), "{row}");
    clock.advance_clock(Duration::from_millis(999));
    calls
        .borrow_mut()
        .pop()
        .unwrap()
        .send(Err("Offline".into()))
        .unwrap();
    view.context().run_until_parked();
    assert_eq!(
        announcement_regions(&mut view),
        (String::new(), String::new())
    );
    assert_eq!(
        *state.borrow(),
        Some((false, false, Some("Offline".into())))
    );
    view.keys("enter");
    assert_eq!(*state.borrow(), Some((true, false, None)));
    clock.advance_clock(Duration::from_millis(999));
    assert_eq!(
        announcement_regions(&mut view),
        (String::new(), String::new())
    );
    clock.advance_clock(Duration::from_millis(1));
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(
        announcement_regions(&mut view),
        ("Loading".into(), String::new())
    );
    assert_eq!(*state.borrow(), Some((true, false, None)));
    calls.borrow_mut().pop().unwrap().send(Ok(())).unwrap();
    view.context().run_until_parked();
    view.read(|page, _, cx| {
        assert!(!page.0.read(cx).action_pending(&["File", "save"]));
        assert!(!page.0.read(cx).is_open());
    });
    view.keys("down");
    assert_eq!(*state.borrow(), Some((false, false, None)));
    assert!(
        tree(&mut view)["nodes"]
            .as_object()
            .unwrap()
            .values()
            .any(|node| {
                let aria = &node["aria"];
                aria["label"] == "Save"
                    && aria["on_action"]
                        .as_array()
                        .is_some_and(|actions| actions.contains(&json!("Click")))
            })
    );
}

#[gpui::test]
fn empty_pending_announcement_leaves_the_polite_region_alone(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Page(cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    pending_announcement: "".into(),
                    items: vec![MenuItem::action("save", "Save").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
            .controller(controller.clone(), cx)
        }))
    });
    view.accessibility_tree().unwrap();
    view.context().update(|window, cx| {
        crate::platform::announce(
            "Earlier",
            crate::platform::AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        )
    });
    let send = wait(&mut view, &controller, &["File", "save"]);
    clock.advance_clock(Duration::from_millis(1000));
    clock.advance_clock(Duration::from_millis(100));
    assert_eq!(
        announcement_regions(&mut view),
        ("Earlier".into(), String::new())
    );
    send.send(Ok(())).unwrap();
    view.context().run_until_parked();
}
