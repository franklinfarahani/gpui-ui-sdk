//! A trigger mounted independently of its menu content.

use super::*;
use crate::menu::{MenuController, MenuTrigger};
use gpui::{Div, ElementId, EntityId, Subscription, canvas};

pub(super) type TriggerBounds = Rc<RefCell<HashMap<EntityId, Weak<Cell<Bounds<Pixels>>>>>>;

pub(super) fn contains(triggers: &TriggerBounds, point: Point<Pixels>) -> bool {
    triggers
        .borrow()
        .values()
        .filter_map(Weak::upgrade)
        .any(|bounds| bounds.get().contains(&point))
}

struct BoundTrigger {
    id: EntityId,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    menu: Option<gpui::WeakEntity<Menu>>,
    watch: Option<Subscription>,
}

impl Menu {
    /// Places the menu content independently of its triggers. Render the
    /// triggers with [`MenuTrigger::bind`] using the same controller.
    #[must_use]
    pub fn external_triggers(mut self) -> Self {
        self.external_triggers = true;
        self
    }

    fn opened_by(&self, opener: EntityId) -> bool {
        self.state
            .external_opener
            .borrow()
            .as_ref()
            .is_some_and(|(id, _)| *id == opener)
    }

    fn press_external_trigger(
        &mut self,
        opener: EntityId,
        focus: FocusHandle,
        payload: Option<crate::lists::Value>,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_open() && self.opened_by(opener) {
            self.request_close(ChangeReason::TriggerPress, event, cx);
            return;
        }
        let was_open = self.is_open();
        let request = RootOpen {
            placement: Placement::Trigger,
            opener: Some((opener, focus)),
            payload,
            reason: ChangeReason::TriggerPress,
            payload_reason: ChangeReason::TriggerPress,
            event,
        };
        if self.request_root_open(0, None, request, cx) && !was_open && self.is_open() {
            self.focus.focus(window, cx);
        }
    }
}

impl MenuTrigger {
    /// Renders an independently mounted trigger for a menu configured with
    /// [`Menu::external_triggers`]. Give every simultaneously mounted
    /// trigger its own stable element ID.
    pub fn bind(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        controller: &MenuController,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<Div> {
        let id = id.into();
        let label = label.into();
        let binding = window.use_keyed_state(id.clone(), cx, |_, cx| {
            cx.on_release(|binding: &mut BoundTrigger, cx| {
                if let Some(menu) = binding.menu.clone() {
                    let opener = binding.id;
                    cx.defer(move |cx| {
                        _ = menu.update(cx, |menu, cx| {
                            menu.state
                                .external_trigger_bounds
                                .borrow_mut()
                                .remove(&opener);
                            if menu.opened_by(opener) {
                                menu.request_close(ChangeReason::AnchorHidden, None, cx);
                            }
                        });
                    });
                }
            })
            .detach();
            BoundTrigger {
                id: cx.entity_id(),
                focus: cx.focus_handle(),
                bounds: Rc::default(),
                menu: None,
                watch: None,
            }
        });
        let target = controller.target();
        let (opener, focus, bounds) = binding.update(cx, |binding, cx| {
            if binding.menu != target {
                if let Some(previous) = binding.menu.as_ref().and_then(gpui::WeakEntity::upgrade) {
                    previous
                        .read(cx)
                        .state
                        .external_trigger_bounds
                        .borrow_mut()
                        .remove(&binding.id);
                }
                binding.watch = target
                    .as_ref()
                    .and_then(gpui::WeakEntity::upgrade)
                    .map(|menu| {
                        menu.read(cx)
                            .state
                            .external_trigger_bounds
                            .borrow_mut()
                            .insert(binding.id, Rc::downgrade(&binding.bounds));
                        cx.observe(&menu, |_, _, cx| cx.notify())
                    });
                binding.menu.clone_from(&target);
            }
            (binding.id, binding.focus.clone(), binding.bounds.clone())
        });
        let open = target.and_then(|menu| menu.upgrade()).is_some_and(|menu| {
            let menu = menu.read(cx);
            menu.is_open() && menu.opened_by(opener)
        });
        let disabled = self.props.disabled;
        let focused = focus.is_focused(window);
        let measure = bounds.clone();
        let controller = controller.clone();
        let payload = self.props.payload.clone();
        let activate = Rc::new(move |event, window: &mut Window, cx: &mut App| {
            let menu = controller.target();
            if let Some(menu) = menu {
                _ = menu.update(cx, |menu, cx| {
                    menu.press_external_trigger(
                        opener,
                        focus.clone(),
                        payload.clone(),
                        event,
                        window,
                        cx,
                    );
                });
            }
        });
        let keyboard = activate.clone();
        let accessible = activate.clone();
        (self.render)(MenuTriggerState {
            label: label.clone(),
            open,
            focused,
            disabled,
        })
        .relative()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .aria_expanded(open)
        .track_focus(
            &binding
                .read(cx)
                .focus
                .clone()
                .tab_stop(!disabled || self.props.focusable_when_disabled),
        )
        .child(
            canvas(move |bounds, _, _| measure.set(bounds), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        )
        .when(disabled, |element| {
            element.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
        })
        .when(!disabled, |element| {
            element
                .on_click(move |event, window, cx| {
                    activate(Some(InputEvent::Click(event.clone())), window, cx)
                })
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    accessible(None, window, cx)
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "down" | "up") {
                        keyboard(Some(InputEvent::Key(event.clone())), window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;
    use crate::menu::{MenuOptions, MenuTriggerProps};
    use gpui::{Modifiers, Render, TestAppContext};

    struct Fixture {
        menu: Entity<Menu>,
        controller: MenuController,
        first: bool,
        second: bool,
    }

    impl Render for Fixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut row = div().flex().gap_2().child(self.menu.clone());
            for (label, shown) in [("First", self.first), ("Second", self.second)] {
                if shown {
                    row = row.child(
                        MenuTrigger::new(
                            MenuTriggerProps {
                                payload: Some(label.into()),
                                ..Default::default()
                            },
                            |state| div().size(px(60.)).child(state.label),
                        )
                        .bind(label, label, &self.controller, window, cx)
                        .debug_selector(move || label.into()),
                    );
                }
            }
            row
        }
    }

    #[gpui::test]
    fn menu_trigger_takeover_moves_before_payload_veto(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |window, cx| {
            let menu = cx.new(|cx| {
                Menu::from_options(
                    "External",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        items: vec![MenuItem::action("copy", "Copy").into()],
                        on_payload_change: Some(Rc::new({
                            let controller = controller.clone();
                            let proposals = proposals.clone();
                            move |payload, details| {
                                if payload == Some(&"Second".into()) {
                                    assert!(controller.is_open());
                                    assert_eq!(
                                        details.reason,
                                        MenuPayloadChangeReason::TriggerPress
                                    );
                                    assert!(matches!(details.event, Some(InputEvent::Click(_))));
                                    proposals.borrow_mut().push(controller.anchor().unwrap());
                                    details.cancel();
                                }
                            }
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .external_triggers()
            });
            Fixture {
                menu,
                controller: controller.clone(),
                first: true,
                second: true,
            }
        });
        let first = view.part("First").unwrap();
        let second = view.part("Second").unwrap();
        view.click(first, Modifiers::default());
        view.settle();
        assert!(controller.anchor().unwrap().contains(&first));
        view.context().update(|window, cx| {
            drop(controller.open(
                crate::menu::MenuOpenOptions {
                    anchor: Some(point(px(180.), px(200.)).into()),
                    payload: Some(Some("temporary".into())),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        assert_eq!(controller.anchor().unwrap().origin.x, px(180.));
        view.click(second, Modifiers::default());
        view.settle();
        assert!(controller.anchor().unwrap().contains(&second));
        assert_eq!(*proposals.borrow(), [controller.anchor().unwrap()]);
        assert_eq!(controller.get_payload(), Some("temporary".into()));
        view.click(second, Modifiers::default());
        view.settle();
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn menu_opener_leases_survive_another_trigger_leaving(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let mut view = crate::testing::mount(cx, |window, cx| {
            let menu = cx.new(|cx| {
                Menu::from_options(
                    "External",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        items: vec![MenuItem::action("copy", "Copy").into()],
                        on_open_change: Some(Rc::new({
                            let changes = changes.clone();
                            move |open, details| changes.borrow_mut().push((open, details.reason))
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .external_triggers()
            });
            Fixture {
                menu,
                controller: controller.clone(),
                first: true,
                second: true,
            }
        });

        let first = view.part("First").unwrap();
        view.click(first, Modifiers::default());
        view.settle();
        assert!(controller.is_open());
        assert_eq!(controller.get_payload(), Some("First".into()));

        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.second = false;
            cx.notify();
        });
        view.settle();
        assert!(controller.is_open());
        root.update(view.context(), |root, cx| {
            root.first = false;
            cx.notify();
        });
        view.settle();
        assert!(!controller.is_open());
        assert_eq!(
            *changes.borrow(),
            [
                (true, MenuOpenChangeReason::TriggerPress),
                (false, MenuOpenChangeReason::AnchorHidden),
            ]
        );
    }
}
