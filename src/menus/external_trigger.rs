//! A trigger mounted independently of its menu content.

use super::*;
use crate::menu::{MenuChangeOptions, MenuController, MenuOpenOptions, MenuTrigger};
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

    fn press_external_trigger(
        &mut self,
        opener: EntityId,
        focus: FocusHandle,
        options: MenuOpenOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open
            && self
                .external_opener
                .as_ref()
                .is_some_and(|(id, _)| *id == opener)
        {
            self.request_close(ChangeReason::TriggerPress, options.event, cx);
            return;
        }
        if self.open {
            self.write_payload(
                options.payload,
                ChangeReason::TriggerPress,
                options.event,
                cx,
            );
            self.controller_anchor = options.anchor;
        } else {
            let change = MenuChangeOptions {
                reason: Some(MenuOpenChangeReason::TriggerPress),
                event: options.event.clone(),
            };
            if !self.request_controller_open(options, change, window, cx) {
                return;
            }
        }
        self.external_opener = Some((opener, focus));
        cx.notify();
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
                            menu.external_trigger_bounds.borrow_mut().remove(&opener);
                            if menu
                                .external_opener
                                .as_ref()
                                .is_some_and(|(id, _)| *id == opener)
                            {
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
        let target = controller.0.borrow().clone();
        let (opener, focus, bounds) = binding.update(cx, |binding, cx| {
            if binding.menu != target {
                if let Some(previous) = binding.menu.as_ref().and_then(gpui::WeakEntity::upgrade) {
                    previous
                        .read(cx)
                        .external_trigger_bounds
                        .borrow_mut()
                        .remove(&binding.id);
                }
                binding.watch = target
                    .as_ref()
                    .and_then(gpui::WeakEntity::upgrade)
                    .map(|menu| {
                        menu.read(cx)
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
            menu.open
                && menu
                    .external_opener
                    .as_ref()
                    .is_some_and(|(id, _)| *id == opener)
        });
        let disabled = self.props.disabled;
        let focused = focus.is_focused(window);
        let measure = bounds.clone();
        let controller = controller.clone();
        let payload = self.props.payload.clone();
        let activate = Rc::new(move |event, window: &mut Window, cx: &mut App| {
            let menu = controller.0.borrow().clone();
            if let Some(menu) = menu {
                let bounds = bounds.clone();
                let options = MenuOpenOptions {
                    payload: payload.clone(),
                    anchor: Some(
                        crate::platform::VirtualAnchor::Rect(Rc::new(move || bounds.get())).into(),
                    ),
                    event,
                    ..Default::default()
                };
                _ = menu.update(cx, |menu, cx| {
                    menu.press_external_trigger(opener, focus.clone(), options, window, cx);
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
        view.context().update(|_, cx| {
            assert!(controller.is_open(cx));
            assert_eq!(controller.get_payload(cx), Some("First".into()));
        });

        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.second = false;
            cx.notify();
        });
        view.settle();
        view.context()
            .update(|_, cx| assert!(controller.is_open(cx)));
        root.update(view.context(), |root, cx| {
            root.first = false;
            cx.notify();
        });
        view.settle();
        view.context()
            .update(|_, cx| assert!(!controller.is_open(cx)));
        assert_eq!(
            *changes.borrow(),
            [
                (true, MenuOpenChangeReason::TriggerPress),
                (false, MenuOpenChangeReason::AnchorHidden),
            ]
        );
    }
}
