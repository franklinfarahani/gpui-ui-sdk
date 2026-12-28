use super::*;
use crate::menu::{
    MenuController, MenuOptions, MenuTrigger, MenuTriggerProps, create_menu_controller,
};
use crate::testing::{Mounted, mount};
use gpui::{Modifiers, TestAppContext};

struct TriggerRow {
    menus: [Entity<Menu>; 2],
    controllers: [MenuController; 2],
    owner: Option<usize>,
    trigger_left: Pixels,
}

impl Render for TriggerRow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().children(self.menus.iter().cloned());
        if let Some(owner) = self.owner {
            let label = ["First menu trigger", "Second menu trigger"][owner];
            row = row.child(
                MenuTrigger::new(
                    MenuTriggerProps {
                        payload: Some(label.into()),
                        ..Default::default()
                    },
                    |state| div().w(px(128.)).h(px(32.)).child(state.label),
                )
                .bind("shared-key", label, &self.controllers[owner], window, cx)
                .ml(self.trigger_left)
                .debug_selector(move || label.into()),
            );
        }
        row
    }
}

fn mount_trigger_row(
    cx: &mut TestAppContext,
    on_open_change: Rc<OnMenuOpenChange>,
) -> Mounted<TriggerRow> {
    mount(cx, move |window, cx| {
        let controllers = [create_menu_controller(), create_menu_controller()];
        let menus = [0, 1].map(|index| {
            let controller = controllers[index].clone();
            cx.new(|cx| {
                Menu::from_options(
                    ["First menu", "Second menu"][index],
                    MenuOptions {
                        controller: Some(controller),
                        items: vec![MenuItem::action("copy", "Copy").into()],
                        on_open_change: (index == 0).then(|| on_open_change.clone()),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .external_triggers()
            })
        });
        TriggerRow {
            menus,
            controllers,
            owner: Some(0),
            trigger_left: px(0.),
        }
    })
}

#[gpui::test]
fn reassigning_an_external_trigger_closes_its_old_menu_unless_vetoed(cx: &mut TestAppContext) {
    for veto in [false, true] {
        let closes = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_trigger_row(
            cx,
            Rc::new({
                let closes = closes.clone();
                move |open, details| {
                    if !open {
                        closes
                            .borrow_mut()
                            .push((details.reason, details.event.is_some()));
                        if veto {
                            details.cancel();
                        }
                    }
                }
            }),
        );
        let [first, second] = view.read(|row, _, _| row.controllers.clone());
        let trigger = view.part("First menu trigger").unwrap();
        view.click(trigger, Modifiers::default());
        view.settle();
        assert!(first.is_open());
        assert!(first.anchor().unwrap().contains(&trigger));

        let root = view.root().clone();
        root.update(view.context(), |row, cx| {
            row.owner = Some(1);
            cx.notify();
        });
        view.settle();
        assert_eq!(
            *closes.borrow(),
            [(MenuOpenChangeReason::Imperative, false)]
        );
        assert_eq!(first.is_open(), veto);
        assert_eq!(first.anchor(), None);
        assert!(!second.is_open());

        if !veto {
            let trigger = view.part("Second menu trigger").unwrap();
            view.click(trigger, Modifiers::default());
            view.settle();
            assert!(!first.is_open());
            assert!(second.is_open());
            assert_eq!(second.get_payload(), Some("Second menu trigger".into()));
            assert!(second.anchor().unwrap().contains(&trigger));
        }
    }
}

#[gpui::test]
fn same_menu_external_trigger_can_rebind_before_teardown_runs(cx: &mut TestAppContext) {
    check_rebind(cx, false);
}

#[gpui::test]
fn same_menu_external_trigger_can_rebind_after_two_deferred_updates(cx: &mut TestAppContext) {
    check_rebind(cx, true);
}

fn check_rebind(cx: &mut TestAppContext, deferred: bool) {
    let closes = Rc::new(RefCell::new(Vec::new()));
    let mut view = mount_trigger_row(
        cx,
        Rc::new({
            let closes = closes.clone();
            move |open, details| {
                if !open {
                    closes.borrow_mut().push(details.reason);
                }
            }
        }),
    );
    let first = view.read(|row, _, _| row.controllers[0].clone());
    let trigger = view.part("First menu trigger").unwrap();
    view.click(trigger, Modifiers::default());
    view.settle();
    assert!(first.is_open());

    let panel = view.read(|_, _, cx| first.popup_element(cx).unwrap().bounds);

    // Draw a frame without the keyed trigger. Put it back before running tasks.
    let root = view.root().clone();
    view.context().update(|window, cx| {
        root.update(cx, |row, cx| {
            row.owner = None;
            cx.notify();
        });
        window.refresh();
        window.draw(cx).clear(cx);
    });
    assert!(view.part("First menu trigger").is_none());
    assert!(view.read(|_, _, cx| first.trigger_element(cx).is_none()));
    let rebind = move |window: &mut Window, cx: &mut App| {
        root.update(cx, |row, cx| {
            row.owner = Some(0);
            row.trigger_left = px(150.);
            cx.notify();
        });
        window.refresh();
        window.draw(cx).clear(cx);
    };
    view.context().update(|window, cx| {
        if deferred {
            window.defer(cx, move |window, cx| window.defer(cx, rebind));
        } else {
            rebind(window, cx);
        }
    });
    view.settle();
    assert!(first.is_open());
    assert!(closes.borrow().is_empty());
    assert_eq!(first.get_payload(), Some("First menu trigger".into()));
    let rebound = view.part("First menu trigger").unwrap();
    assert!(rebound.x > trigger.x);
    assert!(first.anchor().unwrap().contains(&rebound));
    let moved = view.read(|_, _, cx| first.popup_element(cx).unwrap().bounds);
    assert!(moved.origin.x > panel.origin.x);
    view.click(rebound, Modifiers::default());
    view.settle();
    assert!(!first.is_open());
    assert_eq!(*closes.borrow(), [MenuOpenChangeReason::TriggerPress]);
}
