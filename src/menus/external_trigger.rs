//! A trigger mounted independently of its menu content.

use super::*;
use crate::menu::{MenuContextTrigger, MenuContextTriggerState, MenuController, MenuTrigger};
use gpui::{Div, ElementId, Subscription, canvas};

// Selection belongs to the menu and can outlive a particular mounted button.
// Preserve registration order within each kind for a controller open.
#[derive(Default)]
pub(super) struct Triggers {
    pub(super) selected: RefCell<Option<ElementId>>,
    mounted: RefCell<Vec<Rc<Trigger>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Button,
    Context,
}

pub(super) struct Trigger {
    kind: Kind,
    key: ElementId,
    focus: FocusHandle,
    disabled: Cell<bool>,
    focusable: Cell<bool>,
    rendered: Rc<crate::platform::TriggerBox>,
}

struct ActiveTrigger {
    element: Option<Rc<Trigger>>,
    context: bool,
}

impl Trigger {
    pub(super) fn return_trigger(self: &Rc<Self>) -> super::ReturnTrigger {
        super::ReturnTrigger {
            handle: self.focus.clone(),
            focusable: self.focusable.get(),
            visible: self.rendered.bounds.get().is_some(),
            binding: Some(Rc::downgrade(self)),
        }
    }
}

impl Triggers {
    pub(super) fn binding_order(&self, focus: &FocusHandle) -> usize {
        self.mounted
            .borrow()
            .iter()
            .position(|button| &button.focus == focus)
            .unwrap_or_default()
    }

    fn active(&self) -> ActiveTrigger {
        let selected = self.selected.borrow();
        let mounted = self.mounted.borrow();
        if let Some(key) = selected.as_ref() {
            let element = mounted.iter().find(|t| &t.key == key);
            // A selected key with no button still names a context trigger,
            // even if that area isn't mounted.
            return ActiveTrigger {
                context: element.is_none_or(|t| t.kind == Kind::Context),
                element: element.cloned(),
            };
        }
        // With no selection, even a fallback area acts as a button anchor.
        ActiveTrigger {
            element: mounted
                .iter()
                .find(|t| t.kind == Kind::Button)
                .or_else(|| mounted.first())
                .cloned(),
            context: false,
        }
    }

    pub(super) fn focus(&self) -> Option<FocusHandle> {
        let trigger = self.active().element?;
        trigger.focusable.get().then(|| trigger.focus.clone())
    }

    pub(super) fn return_trigger(&self) -> Option<super::ReturnTrigger> {
        let trigger = self.active().element?;
        Some(trigger.return_trigger())
    }

    pub(super) fn trigger_box(&self) -> Option<Rc<crate::platform::TriggerBox>> {
        Some(self.active().element?.rendered.clone())
    }

    pub(super) fn native_part(&self) -> Option<crate::menu::MenuNativePart> {
        let trigger = self.active().element?;
        Some(crate::menu::MenuNativePart {
            focus: trigger.focus.clone(),
            bounds: trigger.rendered.bounds.get().unwrap_or_default(),
        })
    }

    pub(super) fn is_context(&self) -> bool {
        self.active().context
    }

    fn at(&self, point: Point<Pixels>, matches: impl Fn(&Trigger) -> bool) -> bool {
        self.mounted.borrow().iter().any(|t| {
            t.rendered
                .bounds
                .get()
                .is_some_and(|bounds| bounds.contains(&point))
                && matches(t)
        })
    }

    pub(super) fn on_enabled_context(&self, point: Point<Pixels>) -> bool {
        self.at(point, |t| t.kind == Kind::Context && !t.disabled.get())
    }

    pub(super) fn contains(&self, point: Point<Pixels>, button: Option<MouseButton>) -> bool {
        let Some(button) = button else {
            return self.at(point, |_| true);
        };
        let active = self.active();
        self.at(point, |t| t.kind == Kind::Button && !t.disabled.get())
            || (!active.context || button == MouseButton::Right)
                && active.element.is_some_and(|t| {
                    t.rendered
                        .bounds
                        .get()
                        .is_some_and(|bounds| bounds.contains(&point))
                })
    }

    fn expanded(&self, key: &ElementId) -> bool {
        self.selected
            .borrow()
            .as_ref()
            .is_none_or(|selected| selected == key)
    }
}

struct BoundTrigger {
    trigger: Rc<Trigger>,
    window: AnyWindowHandle,
    menu: Weak<MenuState>,
    watch: Option<Subscription>,
}

struct BarButton {
    label: SharedString,
    disabled: bool,
    payload: Option<crate::lists::Value>,
    scope: Weak<MenubarInstance>,
    bar_disabled: bool,
    binding: gpui::EntityId,
}

impl BarButton {
    fn join(&self, trigger: &Trigger, state: &MenuState, cx: &mut App) {
        let Some(menu) = state.entity.upgrade() else {
            return;
        };
        let menu = menu.read(cx);
        let bar = menu.menubar_scope();
        if let Some(bar) = &bar {
            bar.join(menu.bar_member(
                trigger.focus.clone(),
                self.label.clone(),
                self.disabled,
                trigger.rendered.bounds.get().unwrap_or_default(),
                Some((trigger.key.clone(), self.payload.clone())),
            ));
        }
        // bind constructs a Div before GPUI lays out the owner. If the owner
        // just acquired or lost a bar, refresh its already-built button.
        if !self
            .scope
            .ptr_eq(&bar.as_ref().map_or_else(Weak::new, Rc::downgrade))
            || self.bar_disabled != bar.as_ref().is_some_and(|bar| bar.state().disabled)
        {
            let binding = self.binding;
            cx.defer(move |cx| cx.notify(binding));
        }
    }
}

impl Trigger {
    fn measure(
        self: Rc<Self>,
        target: Weak<MenuState>,
        button: Option<BarButton>,
        cx: &mut App,
    ) -> impl IntoElement {
        // A caller can apply hidden() even after bind returns. GPUI skips the
        // measuring canvas under display:none, but prepaints a zero-size box.
        // A later deferred surface can still measure the trigger. Commit a
        // missing box only after all of this draw's prepaint passes finish.
        if self.rendered.bounds.get().is_some() {
            self.rendered.pending.set(true);
            let trigger = self.clone();
            let target = target.clone();
            cx.defer(move |cx| {
                if trigger.rendered.pending.replace(false)
                    && trigger.rendered.bounds.take().is_some()
                    && let Some(state) = target.upgrade()
                    && state.open.get()
                    && state.external.expanded(&trigger.key)
                {
                    cx.notify(state.entity.entity_id());
                }
            });
        }
        canvas(
            move |bounds, window, cx| {
                window.with_global_id("menu-focus-hit".into(), |id, window| {
                    crate::parts::track_focus_hit(id, bounds, window, cx);
                });
                self.rendered.pending.set(false);
                let changed = self.rendered.bounds.replace(Some(bounds)) != Some(bounds);
                let Some(state) = target.upgrade() else {
                    return;
                };
                if let Some(button) = &button {
                    button.join(&self, &state, cx);
                    state.measure_button(Some(&self.key), bounds, window);
                }
                if changed && state.open.get() && state.external.expanded(&self.key) {
                    cx.notify(state.entity.entity_id());
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl BoundTrigger {
    fn register(
        id: &ElementId,
        kind: Kind,
        target: &Weak<MenuState>,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<Self>, Rc<Trigger>) {
        let binding = window.use_keyed_state(id.clone(), cx, |window, cx| {
            cx.on_release(BoundTrigger::unbind).detach();
            let focus = cx.focus_handle();
            if kind == Kind::Button {
                cx.on_focus_in(&focus, window, |binding: &mut BoundTrigger, _, cx| {
                    if let Some((bar, id)) = binding.member(cx) {
                        bar.remember(id, cx);
                    }
                })
                .detach();
                cx.on_blur(&focus, window, |binding: &mut BoundTrigger, _, cx| {
                    if let Some((bar, id)) = binding.member(cx) {
                        bar.release(id);
                    }
                })
                .detach();
            }
            BoundTrigger {
                trigger: Rc::new(Trigger {
                    kind,
                    key: id.clone(),
                    focus,
                    disabled: Cell::default(),
                    focusable: Cell::default(),
                    rendered: Rc::default(),
                }),
                window: window.window_handle(),
                menu: Weak::new(),
                watch: None,
            }
        });

        let trigger = binding.update(cx, |binding, cx| {
            if !binding.menu.ptr_eq(target) {
                binding.unbind(cx);
                if let Some(state) = target.upgrade()
                    && let Some(menu) = state.entity.upgrade()
                {
                    state
                        .external
                        .selected
                        .borrow_mut()
                        .get_or_insert_with(|| id.clone());
                    state
                        .external
                        .mounted
                        .borrow_mut()
                        .push(binding.trigger.clone());
                    binding.watch = Some(cx.observe(&menu, |_, _, cx| cx.notify()));
                    binding.menu = target.clone();
                }
            }
            binding.trigger.clone()
        });
        (binding, trigger)
    }

    fn member(&self, cx: &App) -> Option<(Rc<MenubarInstance>, gpui::EntityId)> {
        let menu = self.menu.upgrade()?.entity.upgrade()?;
        Some((menu.read(cx).menubar_scope()?, menu.entity_id()))
    }

    fn unbind(&mut self, cx: &mut App) {
        self.watch.take();
        let Some(state) = std::mem::take(&mut self.menu).upgrade() else {
            return;
        };
        let triggers = &state.external;
        state.unbind_opener(&self.trigger.key);
        triggers
            .mounted
            .borrow_mut()
            .retain(|t| !Rc::ptr_eq(t, &self.trigger));
        // Core only cancels the hold on context unbind. The selected
        // key, payload and popup survive even if no area replaces it.
        if self.trigger.kind == Kind::Context {
            return;
        }
        let key = self.trigger.key.clone();
        if triggers.selected.borrow().as_ref() != Some(&key) || triggers.active().element.is_some()
        {
            return;
        }
        if !state.open.get() {
            triggers.selected.take();
            return;
        }

        // A keyed GPUI state can be replaced during a redraw. Check the live
        // binding on the next foreground task, after synchronous/deferred binds.
        let menu = state.entity.clone();
        let window = self.window;
        cx.spawn(async move |cx| {
            _ = window.update(cx, |_, window, cx| {
                _ = menu.update(cx, |menu, cx| {
                    let triggers = &menu.state.external;
                    if menu.is_open()
                        && menu.focus.is_rendered(window)
                        && triggers.selected.borrow().as_ref() == Some(&key)
                        && triggers.active().element.is_none()
                    {
                        menu.request_close(ChangeReason::Imperative, None, cx);
                    }
                });
            });
        })
        .detach();
    }
}

impl Menu {
    /// Places the menu content independently of its triggers. Render the
    /// triggers with [`MenuTrigger::bind`] or [`MenuContextTrigger::bind`] using
    /// the same controller. The first trigger bound is the initial anchor.
    /// After the selected button leaves a closed menu, a controller open
    /// uses the first remaining button, then the first context area. The
    /// fallback area stays collapsed until activated. A takeover changes
    /// the anchor and payload without restarting the open presentation.
    #[must_use]
    pub fn external_triggers(mut self) -> Self {
        self.external_triggers = true;
        self
    }

    fn activate_external_trigger(
        &mut self,
        opener: ElementId,
        payload: Option<crate::lists::Value>,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(bar) = self.menubar_scope() {
            bar.stop_aim();
        }
        let was_open = self.is_open();
        let focus = trigger_focus(event.as_ref());
        // Only arrows arrive as keydown. Enter and Space produce a click,
        // which can close the menu or take it over from another trigger.
        if was_open && matches!(event, Some(InputEvent::Key(_))) {
            self.refocus_root(focus, window, cx);
            return;
        }
        let keep_open = self.consume_hover_press(event.as_ref());
        if was_open && self.state.external.expanded(&opener) {
            if keep_open {
                self.focus.focus(window, cx);
            } else {
                self.request_close(ChangeReason::TriggerPress, event, cx);
            }
            return;
        }
        let press = TriggerPress::new(event.as_ref(), Some(opener.clone()), cx);
        let request = RootOpen {
            placement: Placement::Trigger,
            opener: Some(opener),
            payload,
            reason: ChangeReason::TriggerPress,
            payload_reason: ChangeReason::TriggerPress,
            event,
        };
        if self.request_root_open(0, focus, request, Some(window), cx) {
            self.state.press.replace(press);
            if !was_open
                && self.is_open()
                && (focus == MenuInitialFocus::Popup || self.active.is_some())
            {
                self.focus.focus(window, cx);
            }
        }
    }
}

impl MenuContextTrigger {
    /// Binds a context area to a [`Menu::external_triggers`] menu. Give each
    /// mounted trigger a distinct, stable ID. Removing an area cancels its
    /// hold but preserves the selected ID and any open session. Binding the
    /// same ID again restores the area without changing the payload.
    ///
    /// Keyboard gestures use the measured area, including when a child has
    /// focus. GPUI key events do not carry a target rectangle.
    pub fn bind(
        &self,
        id: impl Into<ElementId>,
        controller: &MenuController,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        let id = id.into();
        let target = controller.binding();
        window.with_id(id.clone(), |window| {
            let (_, trigger) = BoundTrigger::register(&id, Kind::Context, &target, window, cx);
            let disabled = self.props.disabled;
            let open = target.upgrade().is_some_and(|state| {
                state.open.get() && state.external.selected.borrow().as_ref() == Some(&id)
            });
            let area = (self.render)(MenuContextTriggerState { open, disabled })
                .relative()
                .id(id.clone())
                .role(Role::Group)
                .aria_expanded(open)
                .when(disabled, |area| {
                    area.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                        .on_any_mouse_down(|_, window, _| window.prevent_default())
                });
            trigger.disabled.set(disabled);
            trigger.focusable.set(!disabled);
            let focus = trigger.focus.clone();
            let area = area.child(trigger.measure(target, None, cx));
            let Some(menu) = controller.target() else {
                return area.into_any_element();
            };
            ContextGesture {
                menu,
                opener: Some(id),
                payload: self.props.payload.clone(),
            }
            .bind(area, &focus, disabled, window, cx)
        })
    }
}

impl MenuTrigger {
    /// Renders an independently mounted trigger for a menu configured with
    /// [`Menu::external_triggers`]. Give every simultaneously mounted
    /// trigger its own stable element ID. Opening from another button
    /// selects it across closes. Removing the selected button requests an
    /// imperative close unless it rebinds before the next foreground task.
    ///
    /// The menu's enclosing menubar supplies the button role and keyboard
    /// navigation, even when the button renders elsewhere in the window.
    /// Each menu has one place in the bar. Its last bound button represents
    /// it until removed. Controller focus still follows the active opener.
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
        let target = controller.binding();
        let (binding, trigger) = BoundTrigger::register(&id, Kind::Button, &target, window, cx);
        if let Some(state) = target.upgrade() {
            window.with_id(("menu-button", binding.entity_id()), |window| {
                state.bind_shortcuts(Some(id.clone()), &self.props, &trigger.focus, window, cx);
            });
        }
        let active = target
            .upgrade()
            .filter(|state| state.external.expanded(&id));
        let open = active.as_ref().is_some_and(|state| state.open.get());
        let controls = active.map(|state| state.panel_target.clone());
        let menu = controller.target();
        let member = menu.as_ref().and_then(|target| {
            let menu = target.upgrade()?;
            let owner = menu.read(cx);
            Some((
                owner.menubar_scope()?,
                target.entity_id(),
                owner.options.rtl,
            ))
        });
        let in_bar = member.is_some();
        let keys = member
            .as_ref()
            .map(|(bar, id, rtl)| (Rc::downgrade(bar), *id, *rtl));
        let bar_disabled = member
            .as_ref()
            .is_some_and(|(bar, _, _)| bar.state().disabled);
        let disabled = self.props.disabled || bar_disabled;
        let focusable = in_bar || !disabled || self.props.focusable_when_disabled;
        let tab = member
            .as_ref()
            .map_or(focusable, |(bar, id, _)| bar.is_stop(*id, &trigger.focus));
        let button = BarButton {
            label: label.clone(),
            disabled: self.props.disabled,
            payload: self.props.payload.clone(),
            scope: member
                .as_ref()
                .map_or_else(Weak::new, |(bar, _, _)| Rc::downgrade(bar)),
            bar_disabled,
            binding: binding.entity_id(),
        };
        trigger.disabled.set(disabled);
        trigger.focusable.set(focusable);
        let focused = trigger.focus.is_focused(window);
        let opener = id.clone();
        let payload = self.props.payload.clone();
        let activate = Rc::new(move |event, window: &mut Window, cx: &mut App| {
            if let Some(menu) = &menu {
                _ = menu.update(cx, |menu, cx| {
                    menu.activate_external_trigger(
                        opener.clone(),
                        payload.clone(),
                        event,
                        window,
                        cx,
                    );
                });
            }
        });
        let press = activate.clone();
        let keyboard = activate.clone();
        let accessible = activate.clone();
        let release = target.clone();
        let key = id.clone();
        (self.render)(MenuTriggerState {
            label: label.clone(),
            open,
            focused,
            disabled,
        })
        .relative()
        .id(id)
        .role(if in_bar { Role::MenuItem } else { Role::Button })
        .when_some(member.as_ref(), |button, (bar, id, _)| {
            bar_pointer(button, bar, *id)
        })
        .aria_label(label)
        .aria_expanded(open)
        .when_some(
            shortcut_of(
                self.props.shortcut.as_deref(),
                ShortcutPlatform::current(cx),
            ),
            |button, info| button.aria_keyshortcuts(info.aria_keyshortcuts),
        )
        .capture_any_mouse_up(move |event, _, _| {
            if let Some(state) = release.upgrade() {
                state.hit_trigger(event, Some(&key));
            }
        })
        .track_focus(&trigger.focus.clone().tab_stop(tab))
        .child(trigger.clone().measure(target, Some(button), cx))
        .a11y_synthetic_children(move |tree| {
            super::menu_trigger_accessibility(tree.parent_node(), disabled, true);
            if let Some(controls) = &controls {
                controls.link(tree.parent_node());
            }
        })
        .when(!focusable, |element| {
            element.on_any_mouse_down(|_, window, _| window.prevent_default())
        })
        .when(!disabled, |element| {
            let controller = controller.clone();
            element
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    if window.default_prevented() {
                        return;
                    }
                    // Retain popup focus on takeover, including the synthetic
                    // mouse down that precedes a touch click.
                    let was_open = controller.is_open();
                    if !window.last_input_was_touch() {
                        press(Some(InputEvent::MouseDown(event.clone())), window, cx);
                    }
                    if in_bar || was_open || controller.is_open() {
                        window.prevent_default();
                    }
                })
                .on_click(move |event, window, cx| {
                    if let Some(input) = trigger_click(event, window) {
                        activate(Some(input), window, cx);
                    }
                })
                .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                    accessible(None, window, cx)
                })
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let stroke = &event.keystroke;
            let arrow = if let Some((bar, id, rtl)) = &keys {
                let Some(bar) = bar.upgrade() else { return };
                let modifiers = stroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
                    return;
                }
                let key = directional_key(&stroke.key, bar.rtl() || *rtl);
                match MenubarApi::trigger_key(&bar, *id, key, event, window, cx) {
                    TriggerKey::Moved => {
                        window.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                    TriggerKey::Open => true,
                    TriggerKey::Unhandled => false,
                }
            } else {
                matches!(stroke.key.as_str(), "down" | "up")
            };
            if disabled {
                return;
            }
            if stroke.key == "enter" && !stroke.modifiers.modified() && !window.default_prevented()
            {
                if !event.is_held {
                    keyboard(
                        Some(enter_click(
                            trigger.rendered.bounds.get().unwrap_or_default(),
                        )),
                        window,
                        cx,
                    );
                }
                window.prevent_default();
                cx.stop_propagation();
            } else if arrow {
                keyboard(Some(InputEvent::Key(event.clone())), window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;
    use crate::menu::{MenuContent, MenuContentProps, MenuOptions, MenuTriggerProps};
    use gpui::{Modifiers, Render, TestAppContext};

    struct Fixture {
        menu: Entity<Menu>,
        controller: MenuController,
        content: bool,
        first_disabled: bool,
        first_focusable_when_disabled: bool,
        first: bool,
        second: bool,
    }

    fn mount_external(
        cx: &mut TestAppContext,
        controller: &MenuController,
        options: MenuOptions,
    ) -> crate::testing::Mounted<Fixture> {
        mount_bound(
            cx,
            controller,
            MenuOptions {
                items: vec![
                    MenuItem::action("copy", "Copy").into(),
                    MenuItem::submenu(
                        "share",
                        "Share",
                        vec![MenuItem::action("link", "Link").into()],
                    )
                    .into(),
                ],
                ..options
            },
        )
    }

    fn mount_bound(
        cx: &mut TestAppContext,
        controller: &MenuController,
        options: MenuOptions,
    ) -> crate::testing::Mounted<Fixture> {
        mount_bound_content(cx, controller, options, None)
    }

    fn mount_bound_content(
        cx: &mut TestAppContext,
        controller: &MenuController,
        options: MenuOptions,
        content: Option<MenuContent>,
    ) -> crate::testing::Mounted<Fixture> {
        crate::testing::mount(cx, |window, cx| Fixture {
            menu: cx.new(|cx| {
                let menu = Menu::from_options(
                    "External",
                    MenuOptions {
                        controller: Some(controller.clone()),
                        ..options
                    },
                    window,
                    cx,
                )
                .external_triggers();
                if let Some(content) = content {
                    menu.content(content)
                } else {
                    menu
                }
            }),
            controller: controller.clone(),
            content: true,
            first_disabled: false,
            first_focusable_when_disabled: false,
            first: true,
            second: true,
        })
    }

    impl Render for Fixture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mut row = div()
                .flex()
                .gap_2()
                .when(self.content, |row| row.child(self.menu.clone()));
            for (label, shown) in [("First", self.first), ("Second", self.second)] {
                if shown {
                    row = row.child(
                        MenuTrigger::new(
                            MenuTriggerProps {
                                payload: Some(label.into()),
                                disabled: label == "First" && self.first_disabled,
                                focusable_when_disabled: self.first_focusable_when_disabled,
                                ..Default::default()
                            },
                            |state| {
                                div().size(px(60.)).child(
                                    div()
                                        .size_full()
                                        .when(state.open, |child| {
                                            child.debug_selector(|| format!("{}-open", state.label))
                                        })
                                        .child(state.label),
                                )
                            },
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
    fn default_open_uses_first_trigger_and_controller_reopens_at_last(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                default_open: true,
                ..Default::default()
            },
        );
        view.context().simulate_accessibility_activation();
        view.context().update(|window, _| window.activate_window());
        view.settle();
        crate::platform::assert_link(view.context(), Some("Menu"));
        let first = view.part("First").unwrap();
        let second = view.part("Second").unwrap();
        assert_eq!(view.part("First-open"), Some(first));
        assert_eq!(view.part("Second-open"), None);
        assert!(controller.anchor().unwrap().contains(&first));
        assert_eq!(controller.get_payload(), None);
        view.click(second, Modifiers::default());
        view.settle();
        crate::platform::assert_link(view.context(), Some("Menu"));
        assert_eq!(view.part("Second-open"), Some(second));
        assert_eq!(view.part("First-open"), None);
        view.context().update(|window, cx| {
            assert!(controller.hide(cx));
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .bounds
                    .contains(&second)
            );
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        crate::platform::assert_link(view.context(), Some("Menu"));
        assert_eq!(view.part("Second-open"), Some(second));
        assert!(controller.anchor().unwrap().contains(&second));
        assert_eq!(controller.get_payload(), None);
        view.context().update(|_, cx| assert!(controller.hide(cx)));
        view.settle();
        crate::platform::assert_link(view.context(), None);
        view.context().update(|window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    async fn controller_open_tracks_the_bound_button_separately_from_placement(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        let first = view.part("First").unwrap();
        view.context().update(|window, _| window.activate_window());
        view.settle();
        let result = view.context().update(|window, cx| {
            let button = controller.trigger_element(cx).unwrap();
            assert!(button.bounds.contains(&first));
            controller.focus_trigger(window, cx);
            assert!(button.focus.is_focused(window));
            controller.open(
                crate::menu::MenuOpenOptions {
                    anchor: Some(point(px(190.), px(200.)).into()),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        view.settle();
        assert_eq!(view.part("First-open"), Some(first));
        assert_eq!(controller.anchor().unwrap().origin.x, px(190.));
        view.context()
            .update(|window, cx| controller.focus(window, cx));
        view.settle();
        assert!(controller.is_open());
        assert!(view.read(|_, window, cx| {
            controller
                .trigger_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        }));
        assert!(view.read(|_, _, cx| {
            controller
                .trigger_element(cx)
                .unwrap()
                .bounds
                .contains(&first)
        }));
        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.first = false;
            cx.notify();
        });
        view.settle();
        assert!(!controller.is_open());
        assert!(view.part("Second").is_some());
        assert!(view.read(|_, _, cx| controller.trigger_element(cx).is_none()));
        let result = result.await;
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
        );
        assert_eq!(result.source, crate::kernel::ChangeSource::Programmatic);
        assert_eq!(result.return_value, None);
    }

    #[gpui::test]
    fn disabled_external_button_is_inside_only_when_it_owns_the_menu(cx: &mut TestAppContext) {
        for focusable in [false, true] {
            let controller = crate::menu::create_menu_controller();
            let mut view = mount_external(
                cx,
                &controller,
                MenuOptions {
                    on_open_change: Some(Rc::new(|open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::OutsidePress);
                        }
                    })),
                    ..Default::default()
                },
            );
            view.context().update(|window, _| window.activate_window());
            view.settle();
            let first = view.part("First").unwrap();
            let second = view.part("Second").unwrap();
            view.click(first, Modifiers::none());
            view.settle();
            assert!(controller.is_open());
            view.root().clone().update(view.context(), |host, cx| {
                host.first_disabled = true;
                host.first_focusable_when_disabled = focusable;
                cx.notify();
            });
            view.settle();
            view.click(first, Modifiers::none());
            view.settle();
            assert!(controller.is_open());
            view.click(second, Modifiers::none());
            view.settle();
            assert_eq!(view.part("Second-open"), Some(second));
            view.click(first, Modifiers::none());
            view.settle();
            assert!(!controller.is_open());
            assert_eq!(controller.get_payload(), Some("Second".into()));
            view.read(|_, window, cx| {
                assert!(
                    !controller
                        .trigger_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                )
            });
        }
    }

    #[gpui::test]
    fn disabled_external_button_remains_an_anchor_without_receiving_focus(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.first_disabled = true;
            cx.notify();
        });
        view.settle();
        let first = view.part("First").unwrap();
        view.context().update(|window, _| window.activate_window());
        view.settle();
        view.click(first, Modifiers::default());
        view.settle();
        assert!(!controller.is_open());
        view.context().update(|window, cx| {
            let button = controller.trigger_element(cx).unwrap();
            assert!(button.bounds.contains(&first));
            assert!(!button.focus.is_focused(window));
            controller.focus(window, cx);
            assert!(!button.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn detached_submenu_cannot_register_an_opener_on_the_root(cx: &mut TestAppContext) {
        let root = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &root, Default::default());
        assert!(view.read(|_, _, cx| root.trigger_element(cx).is_some()));
        let child = view.read(|_, _, cx| root.submenu(&["External", "share"], cx).unwrap());
        view.root().clone().update(view.context(), |fixture, cx| {
            fixture.controller = child;
            cx.notify();
        });
        view.settle();
        assert!(view.read(|_, _, cx| root.trigger_element(cx).is_none()));
    }

    #[gpui::test]
    fn scoped_controller_focus_stays_with_the_submenu_trigger(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        view.context().update(|window, cx| {
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        view.context().update(|window, cx| {
            let child = controller.submenu(&["External", "share"], cx).unwrap();
            let trigger = child.trigger_element(cx).unwrap();
            controller.focus(window, cx);
            assert!(!trigger.focus.is_focused(window));
            child.focus_trigger(window, cx);
            assert!(trigger.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn reopening_with_none_keeps_the_button_focused_while_popup_focus_returns_to_content(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        view.context().update(|window, cx| {
            window.activate_window();
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        view.context()
            .update(|window, cx| controller.focus_trigger(window, cx));
        for (focus, button_focused) in [
            (MenuInitialFocus::None, true),
            (MenuInitialFocus::Popup, false),
        ] {
            view.context().update(|window, cx| {
                drop(controller.show(
                    crate::menu::MenuOpenOptions {
                        focus,
                        ..Default::default()
                    },
                    None,
                    window,
                    cx,
                ));
            });
            view.settle();
            view.read(|host, window, cx| {
                let button = controller.trigger_element(cx).unwrap();
                let panel = controller.popup_element(cx).unwrap();
                assert_eq!(button.focus.is_focused(window), button_focused);
                assert_eq!(panel.focus.is_focused(window), !button_focused);
                assert_eq!(host.menu.read(cx).highlighted().unwrap().value, "copy");
            });
        }
    }

    #[gpui::test]
    fn closing_session_does_not_return_focus_over_a_new_controller_open(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        view.context().update(|window, cx| {
            drop(controller.open(Default::default(), window, cx));
        });
        view.settle();
        view.context().update(|window, cx| {
            assert!(controller.hide(cx));
            drop(controller.open(
                crate::menu::MenuOpenOptions {
                    focus: crate::menu::MenuInitialFocus::Popup,
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        assert!(view.read(|_, window, cx| {
            controller
                .popup_element(cx)
                .unwrap()
                .focus
                .is_focused(window)
        }));
    }

    #[gpui::test]
    fn controlled_pending_opener_leaves_before_owner_opens(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                open: Some(false),
                on_open_change: Some(Rc::new({
                    let changes = changes.clone();
                    move |open, details| changes.borrow_mut().push((open, details.reason))
                })),
                ..Default::default()
            },
        );
        let second = view.part("Second").unwrap();
        view.click(second, Modifiers::default());
        view.settle();
        assert!(controller.anchor().unwrap().contains(&second));
        assert!(!controller.is_open());
        let root = view.root().clone();
        let menu = root.update(view.context(), |root, cx| {
            root.second = false;
            cx.notify();
            root.menu.clone()
        });
        view.settle();
        let first = view.part("First").unwrap();
        assert!(controller.anchor().unwrap().contains(&first));
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(true, cx)
        });
        view.settle();
        assert_eq!(view.part("First-open"), Some(first));
        assert_eq!(controller.get_payload(), Some("Second".into()));
        assert_eq!(
            *changes.borrow(),
            [(true, MenuOpenChangeReason::TriggerPress)]
        );
        root.update(view.context(), |root, cx| {
            root.first = false;
            cx.notify();
        });
        view.settle();
        assert!(controller.is_open());
        assert_eq!(controller.anchor(), None);
        // Fallback while the key is null does not select a new opener.
        assert_eq!(changes.borrow().len(), 1);
    }

    #[gpui::test]
    fn composed_menu_follows_a_rebound_trigger_after_retaining_placement(cx: &mut TestAppContext) {
        for controlled in [false, true] {
            let controller = crate::menu::create_menu_controller();
            let closes = Rc::new(Cell::new(0));
            let mut view = mount_bound_content(
                cx,
                &controller,
                MenuOptions {
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    open: controlled.then_some(false),
                    presentation: crate::popups::Presentation::Popover,
                    on_open_change: Some(Rc::new({
                        let closes = closes.clone();
                        move |open, details| {
                            if !open {
                                assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                                assert!(details.event.is_none());
                                closes.set(closes.get() + 1);
                                if !controlled {
                                    details.cancel();
                                }
                            }
                        }
                    })),
                    ..Default::default()
                },
                Some(MenuContent::new(
                    MenuContentProps {
                        side: Some(crate::platform::Side::Right),
                        ..Default::default()
                    },
                    |_| div().w(px(90.)),
                )),
            );
            let root = view.root().clone();
            let menu = view.read(|root, _, _| root.menu.clone());
            view.context().update(|window, _| window.activate_window());
            view.settle();
            let old_trigger = view.part("Second").unwrap();
            view.click(old_trigger, Modifiers::default());
            if controlled {
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
            }
            view.settle();
            assert!(controller.anchor().unwrap().contains(&old_trigger));
            let old_panel = view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds);
            let old_row = view.part("menu-item-0").unwrap();
            assert!(old_panel.contains(&old_row));
            assert_eq!(closes.get(), 0);

            root.update(view.context(), |root, cx| {
                root.first = false;
                root.second = false;
                cx.notify();
            });
            view.settle();
            assert!(controller.is_open());
            assert_eq!(controller.anchor(), None);
            assert_eq!(view.part("Second"), None);
            assert_eq!(view.part("menu-item-0"), Some(old_row));
            assert_eq!(
                view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds),
                old_panel
            );
            assert_eq!(closes.get(), 1);

            root.update(view.context(), |root, cx| {
                root.second = true;
                cx.notify();
            });
            view.settle();
            let rebound = view.part("Second").unwrap();
            assert_ne!(rebound, old_trigger);
            assert!(controller.anchor().unwrap().contains(&rebound));
            let delta = rebound - old_trigger;
            assert_eq!(view.part("menu-item-0"), Some(old_row + delta));
            assert_eq!(
                view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds.origin),
                old_panel.origin + delta
            );
            assert!(controller.is_open());
            assert_eq!(closes.get(), 1);
        }
    }

    #[gpui::test]
    fn removing_an_external_trigger_without_mounted_content_does_not_request_close(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                default_open: true,
                on_open_change: Some(Rc::new(|_, _| panic!("no mounted popup to close"))),
                ..Default::default()
            },
        );
        assert!(controller.is_open());
        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.content = false;
            root.first = false;
            cx.notify();
        });
        view.settle();
        assert!(controller.is_open());
        assert_eq!(controller.anchor(), None);
        assert!(view.part("Second").is_some());
    }

    #[gpui::test]
    fn external_menu_press_hands_over_on_down_without_reopening(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let payloads = Rc::new(RefCell::new(Vec::new()));
        let opens = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |payload, details| {
                        assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                        assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                        payloads.borrow_mut().push(payload.unwrap().clone());
                    }
                })),
                on_open_change: Some(Rc::new({
                    let controller = controller.clone();
                    let opens = opens.clone();
                    move |open, details| {
                        assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                        assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                        opens.borrow_mut().push((open, controller.get_payload()));
                    }
                })),
                ..Default::default()
            },
        );
        view.context().update(|window, _| window.activate_window());
        view.settle();
        for (name, expanded) in [("First", "First-open"), ("Second", "Second-open")] {
            let point = view.part(name).unwrap();
            view.context()
                .simulate_mouse_down(point, MouseButton::Left, Modifiers::default());
            assert!(controller.is_open());
            assert_eq!(controller.get_payload(), Some(name.into()));
            assert!(controller.anchor().unwrap().contains(&point));
            view.settle();
            view.read(|view, window, cx| {
                let menu = view.menu.read(cx);
                assert!(menu.focus.is_focused(window));
                assert!(menu.highlighted().is_none());
            });
            view.context()
                .simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
            view.settle();
            assert!(controller.is_open());
            assert_eq!(view.part(expanded), Some(point));
        }
        assert_eq!(
            *payloads.borrow(),
            [crate::lists::Value::from("First"), "Second".into()]
        );
        assert_eq!(*opens.borrow(), [(true, Some("First".into()))]);
        let second = view.part("Second").unwrap();
        view.context()
            .simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
        assert!(!controller.is_open());
        view.context()
            .simulate_mouse_up(second, MouseButton::Left, Modifiers::default());
        view.settle();
        assert_eq!(
            *opens.borrow(),
            [(true, Some("First".into())), (false, Some("Second".into()))]
        );
        view.context().update(|window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn external_menu_release_away_leaves_the_next_keyboard_click_available(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        view.context().update(|window, _| window.activate_window());
        view.settle();
        let first = view.part("First").unwrap();
        view.context()
            .simulate_mouse_down(first, MouseButton::Left, Modifiers::default());
        view.context().simulate_mouse_up(
            point(px(500.), px(500.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        view.settle();
        assert!(controller.is_open());
        view.context().simulate_keystrokes("escape");
        view.settle();
        assert!(!controller.is_open());
        view.context().update(|window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
        view.keys("enter");
        view.settle();
        assert!(controller.is_open());
        view.read(|view, _, cx| {
            assert_eq!(view.menu.read(cx).highlighted().unwrap().value, "copy")
        });
    }

    #[gpui::test]
    fn external_menu_keyboard_opens_focus_the_requested_edge(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, Default::default());
        view.context().update(|window, cx| {
            window.activate_window();
            controller.focus_trigger(window, cx);
        });
        view.settle();
        for (key, expected) in [("up", "share"), ("down", "copy"), ("space", "copy")] {
            view.keys(key);
            view.settle();
            view.read(|view, window, cx| {
                let menu = view.menu.read(cx);
                assert!(menu.focus.is_focused(window));
                assert_eq!(menu.highlighted().unwrap().value, expected);
            });
            view.keys("escape");
            view.settle();
            assert!(!controller.is_open());
        }
    }

    fn assert_opener_focused(view: &mut crate::testing::Mounted<Fixture>) {
        view.read(|host, window, cx| {
            let button = host.controller.trigger_element(cx).unwrap();
            assert!(button.focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn only_the_current_external_trigger_controls_keyboard_modality(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mode = Rc::new(Cell::new(None));
        let mut view = mount_bound_content(
            cx,
            &controller,
            MenuOptions {
                items: vec![MenuItem::action("copy", "Copy").into()],
                ..Default::default()
            },
            Some(MenuContent::new(Default::default(), {
                let mode = mode.clone();
                move |state| {
                    mode.set(state.modality);
                    div().w(px(80.))
                }
            })),
        );
        view.context().update(|w, _| w.activate_window());
        view.settle();
        let first = view.part("First").unwrap();
        let second = view.part("Second").unwrap();
        view.click(first, Modifiers::none());
        let previous = view.read(|_, _, cx| controller.trigger_element(cx).unwrap().focus);
        view.click(second, Modifiers::none());
        view.context().update(|w, cx| previous.focus(w, cx));
        view.keys("f8");
        view.settle();
        assert_eq!(mode.get(), Some("pointer"));
        view.context()
            .update(|w, cx| controller.focus_trigger(w, cx));
        view.keys("f8");
        view.settle();
        assert_eq!(mode.get(), Some("keyboard"));
    }

    #[gpui::test]
    fn open_menu_arrows_refocus_without_pressing_either_trigger(cx: &mut TestAppContext) {
        use crate::kernel::ChangeSource;
        use futures_util::FutureExt;

        for controlled in [false, true] {
            let controller = crate::menu::create_menu_controller();
            let opens = Rc::new(RefCell::new(Vec::new()));
            let payloads = Rc::new(RefCell::new(Vec::new()));
            let mut view = mount_external(
                cx,
                &controller,
                MenuOptions {
                    open: controlled.then_some(false),
                    on_open_change: Some(Rc::new({
                        let opens = opens.clone();
                        move |open, details| {
                            assert_eq!(details.source, ChangeSource::Keyboard);
                            assert_eq!(
                                details.reason,
                                if open {
                                    MenuOpenChangeReason::TriggerPress
                                } else {
                                    MenuOpenChangeReason::EscapeKey
                                }
                            );
                            let Some(InputEvent::Key(event)) = &details.event else {
                                panic!("expected key")
                            };
                            opens.borrow_mut().push((open, event.keystroke.key.clone()));
                        }
                    })),
                    on_payload_change: Some(Rc::new({
                        let payloads = payloads.clone();
                        move |payload, _| payloads.borrow_mut().push(payload.cloned())
                    })),
                    ..Default::default()
                },
            );
            view.context().update(|window, cx| {
                window.activate_window();
                controller.focus_trigger(window, cx);
            });
            view.settle();
            view.keys("up");
            view.settle();
            let menu = view.read(|host, _, _| host.menu.clone());
            if controlled {
                assert!(!controller.is_open());
                assert_opener_focused(&mut view);
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
                view.settle();
            }
            view.read(|_, window, cx| {
                assert!(menu.read(cx).focus.is_focused(window));
                assert_eq!(menu.read(cx).highlighted().unwrap().value, "share");
            });
            let anchor = point(px(180.), px(200.));
            let result = view.context().update(|window, cx| {
                controller.open(
                    crate::menu::MenuOpenOptions {
                        anchor: Some(anchor.into()),
                        payload: Some(Some("current".into())),
                        focus: MenuInitialFocus::None,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let mut result = std::pin::pin!(result);
            view.settle();
            for other in [true, false] {
                for (key, edge) in [("down", "copy"), ("up", "share")] {
                    view.context()
                        .update(|window, cx| controller.focus_trigger(window, cx));
                    view.settle();
                    if other {
                        view.context().update(|window, cx| window.focus_next(cx));
                        view.settle();
                    }
                    view.read(|_, window, cx| {
                        let triggers = &menu.read(cx).state.external;
                        assert!(
                            triggers.mounted.borrow()[usize::from(other)]
                                .focus
                                .is_focused(window)
                        );
                    });
                    view.keys(key);
                    view.settle();
                    assert!(controller.is_open());
                    assert_eq!(controller.anchor().unwrap().origin, anchor);
                    assert_eq!(controller.get_payload(), Some("current".into()));
                    assert!(view.part("First-open").is_some());
                    assert!(view.part("Second-open").is_none());
                    assert!(result.as_mut().now_or_never().is_none());
                    view.read(|_, window, cx| {
                        assert!(menu.read(cx).focus.is_focused(window));
                        assert_eq!(menu.read(cx).highlighted().unwrap().value, edge);
                    });
                }
            }
            assert_eq!(*opens.borrow(), [(true, "up".into())]);
            assert_eq!(
                *payloads.borrow(),
                [Some("First".into()), Some("current".into())]
            );
            view.keys("escape");
            view.settle();
            if controlled {
                assert!(result.as_mut().now_or_never().is_none());
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(false, cx)
                });
                view.settle();
            }
            let result = result.now_or_never().unwrap();
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::EscapeKey)
            );
            assert_eq!(result.source, ChangeSource::Keyboard);
            assert_eq!(
                *opens.borrow(),
                [(true, "up".into()), (false, "escape".into())]
            );
            assert_opener_focused(&mut view);
        }
    }

    #[gpui::test]
    fn external_arrows_without_an_edge_leave_focus_on_the_button(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_bound(cx, &controller, Default::default());
        view.context().update(|window, cx| {
            window.activate_window();
            controller.focus_trigger(window, cx);
        });
        view.settle();
        for key in ["up", "down"] {
            view.keys(key);
            view.settle();
            assert!(controller.is_open());
            assert_opener_focused(&mut view);
        }
        view.keys("escape");
        view.settle();
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn external_keyboard_clicks_still_take_over_and_close(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let opens = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_open_change: Some(Rc::new({
                    let opens = opens.clone();
                    move |open, details| {
                        assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                        assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                        assert!(matches!(
                            details.event,
                            Some(InputEvent::Click(ClickEvent::Keyboard(_)))
                        ));
                        opens.borrow_mut().push(open);
                    }
                })),
                on_payload_change: Some(Rc::new(|_, details| {
                    assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    assert!(matches!(
                        details.event,
                        Some(InputEvent::Click(ClickEvent::Keyboard(_)))
                    ));
                })),
                ..Default::default()
            },
        );
        view.context().update(|window, cx| {
            window.activate_window();
            controller.focus_trigger(window, cx);
        });
        view.settle();
        view.keys("enter");
        view.settle();
        assert_eq!(controller.get_payload(), Some("First".into()));
        view.keys("end");
        view.context()
            .update(|window, cx| controller.focus_trigger(window, cx));
        view.settle();
        view.context().update(|window, cx| window.focus_next(cx));
        view.settle();
        view.keys("space");
        view.settle();
        assert_eq!(*opens.borrow(), [true]);
        assert_eq!(controller.get_payload(), Some("Second".into()));
        assert!(
            controller
                .anchor()
                .unwrap()
                .contains(&view.part("Second").unwrap())
        );
        view.read(|host, window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
            assert_eq!(host.menu.read(cx).highlighted().unwrap().value, "share");
        });
        view.keys("enter");
        view.settle();
        assert!(!controller.is_open());
        assert_eq!(*opens.borrow(), [true, false]);
    }

    #[gpui::test]
    fn focusable_disabled_external_trigger_ignores_arrows_and_clicks(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_open_change: Some(Rc::new(|_, _| panic!("disabled trigger proposed a change"))),
                ..Default::default()
            },
        );
        view.root().clone().update(view.context(), |host, cx| {
            host.first_disabled = true;
            host.first_focusable_when_disabled = true;
            cx.notify();
        });
        view.settle();
        view.context().update(|window, cx| {
            window.activate_window();
            controller.focus_trigger(window, cx);
        });
        view.settle();
        view.keys("up down enter space");
        view.settle();
        assert_opener_focused(&mut view);
        assert!(!controller.is_open());
        assert_eq!(controller.get_payload(), None);
    }

    #[gpui::test]
    fn external_menu_press_consumes_hover_even_on_takeover(cx: &mut TestAppContext) {
        for (name, refocus) in [
            ("First", false),
            ("Second", false),
            ("First", true),
            ("Second", true),
        ] {
            let controller = crate::menu::create_menu_controller();
            let mut view = mount_external(cx, &controller, Default::default());
            view.context().update(|window, cx| {
                window.activate_window();
                drop(controller.show(
                    crate::menu::MenuOpenOptions {
                        reason: Some(MenuPayloadChangeReason::TriggerHover),
                        focus: MenuInitialFocus::Popup,
                        ..Default::default()
                    },
                    None,
                    window,
                    cx,
                ));
            });
            view.settle();
            if refocus {
                view.context()
                    .update(|window, cx| controller.focus_trigger(window, cx));
                view.settle();
                view.keys("up");
                view.settle();
            }
            let trigger = view.part(name).unwrap();
            view.click(trigger, Modifiers::default());
            view.settle();
            assert!(controller.is_open());
            assert!(controller.anchor().unwrap().contains(&trigger));
            view.read(|host, _, cx| {
                assert_eq!(
                    host.menu
                        .read(cx)
                        .highlighted()
                        .map(|item| item.value.as_ref()),
                    refocus.then_some("share")
                )
            });
            assert!(view.read(|view, window, cx| view.menu.read(cx).focus.is_focused(window)));
            view.click(trigger, Modifiers::default());
            view.settle();
            assert!(!controller.is_open());
        }
    }

    #[gpui::test]
    fn external_menu_taps_open_take_over_and_close(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_open_change: Some(Rc::new(|_, details| {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Touch);
                    assert!(matches!(
                        details.event,
                        Some(InputEvent::Click(ClickEvent::Touch(_)))
                    ));
                })),
                on_payload_change: Some(Rc::new(|_, details| {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Touch);
                })),
                ..Default::default()
            },
        );
        view.context().update(|window, _| window.activate_window());
        view.settle();
        for (name, open) in [("First", true), ("Second", true), ("Second", false)] {
            let point = view.part(name).unwrap();
            crate::testing::tap(view.context(), point);
            view.settle();
            assert_eq!(controller.is_open(), open);
            assert!(controller.anchor().unwrap().contains(&point));
            assert_eq!(controller.get_payload(), Some(name.into()));
            if open {
                view.read(|view, window, cx| {
                    let menu = view.menu.read(cx);
                    assert!(menu.focus.is_focused(window));
                    assert!(menu.highlighted().is_none());
                });
            }
        }
    }

    #[gpui::test]
    async fn menu_trigger_takeover_moves_before_payload_veto(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_payload_change: Some(Rc::new({
                    let controller = controller.clone();
                    let proposals = proposals.clone();
                    move |payload, details| {
                        if payload == Some(&"Second".into()) {
                            assert!(controller.is_open());
                            assert_eq!(details.reason, MenuPayloadChangeReason::TriggerPress);
                            assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                            proposals.borrow_mut().push(controller.anchor().unwrap());
                            details.cancel();
                        }
                    }
                })),
                ..Default::default()
            },
        );
        view.context().update(|window, _| window.activate_window());
        view.settle();
        let first = view.part("First").unwrap();
        let second = view.part("Second").unwrap();
        view.click(first, Modifiers::default());
        view.settle();
        assert!(controller.anchor().unwrap().contains(&first));
        let result = view.context().update(|window, cx| {
            controller.open(
                crate::menu::MenuOpenOptions {
                    anchor: Some(point(px(180.), px(200.)).into()),
                    payload: Some(Some("temporary".into())),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        view.settle();
        assert_eq!(controller.anchor().unwrap().origin.x, px(180.));
        view.click(second, Modifiers::default());
        view.settle();
        assert!(controller.anchor().unwrap().contains(&second));
        assert_eq!(*proposals.borrow(), [controller.anchor().unwrap()]);
        assert!(controller.is_open());
        assert_eq!(controller.get_payload(), Some("temporary".into()));
        view.click(second, Modifiers::default());
        view.settle();
        assert!(!controller.is_open());
        let result = result.await;
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::TriggerPress)
        );
        assert_eq!(result.source, crate::kernel::ChangeSource::Mouse);
        assert_eq!(result.return_value, None);
    }

    #[gpui::test]
    fn menu_opener_leases_survive_another_trigger_leaving(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_open_change: Some(Rc::new({
                    let changes = changes.clone();
                    move |open, details| changes.borrow_mut().push((open, details.reason))
                })),
                ..Default::default()
            },
        );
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
                (false, MenuOpenChangeReason::Imperative),
            ]
        );
    }

    #[gpui::test]
    fn detached_release_does_not_follow_content_across_mounts(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_action: Some(Rc::new(|_, _| panic!("stale release"))),
                ..Default::default()
            },
        );
        let trigger = view.part("First").unwrap();
        view.context()
            .simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
        view.settle();
        assert!(controller.is_open());
        let root = view.root().clone();
        for content in [false, true] {
            root.update(view.context(), |root, cx| {
                root.content = content;
                cx.notify();
            });
            view.settle();
            assert_eq!(view.part("menu-item-0").is_some(), content);
        }
        let item = view.part("menu-item-0").unwrap();
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(200));
        view.context()
            .simulate_mouse_up(item, MouseButton::Left, Modifiers::default());
        assert!(controller.is_open());
    }

    #[gpui::test]
    fn controller_release_reason_does_not_override_its_default_return_focus(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let mut view = mount_external(cx, &controller, MenuOptions::default());
        view.context().update(|window, _| window.activate_window());
        let first = view.part("First").unwrap();
        view.click(first, Modifiers::default());
        view.context().update(|window, cx| {
            let focus = controller.trigger_element(cx).unwrap().focus;
            assert!(!focus.is_focused(window));
            assert!(controller.close(
                crate::menu::MenuCloseOptions {
                    reason: Some(MenuOpenChangeReason::TriggerRelease),
                    ..Default::default()
                },
                cx
            ));
        });
        view.settle();
        view.context().update(|window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    async fn external_takeover_selects_on_held_release(cx: &mut TestAppContext) {
        use crate::kernel::ChangeSource;

        let controller = crate::menu::create_menu_controller();
        let actions = Rc::new(RefCell::new(Vec::new()));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_action: Some(Rc::new({
                    let actions = actions.clone();
                    move |value, details| {
                        assert_eq!(value.as_str(), "copy");
                        assert_eq!(details.source, ChangeSource::Mouse);
                        let Some(InputEvent::MouseUp(event)) = details.event else {
                            panic!("expected the release event");
                        };
                        assert_eq!(event.button, MouseButton::Left);
                        actions.borrow_mut().push(event.position);
                        None
                    }
                })),
                ..Default::default()
            },
        );
        view.context().update(|window, _| window.activate_window());
        view.settle();
        let first = view.part("First").unwrap();
        view.click(first, Modifiers::default());
        let result = view
            .context()
            .update(|window, cx| controller.open(Default::default(), window, cx));
        view.settle();
        let second = view.part("Second").unwrap();
        view.context()
            .simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
        assert_eq!(controller.get_payload(), Some("Second".into()));
        view.settle();
        let item = view.part("menu-item-0").unwrap();
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(200));
        view.context()
            .simulate_mouse_up(item, MouseButton::Left, Modifiers::default());
        view.settle();
        assert!(!controller.is_open());
        assert_eq!(*actions.borrow(), [item]);
        let result = result.await;
        assert_eq!(
            result.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::ItemPress)
        );
        assert_eq!(result.source, ChangeSource::Mouse);
        assert_eq!(result.return_value, None);
        view.context().update(|window, cx| {
            assert!(
                controller
                    .trigger_element(cx)
                    .unwrap()
                    .focus
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    async fn held_external_release_outside_closes_without_refocusing_trigger(
        cx: &mut TestAppContext,
    ) {
        use crate::kernel::ChangeSource;

        for controlled in [false, true] {
            let controller = crate::menu::create_menu_controller();
            let outside = point(px(500.), px(500.));
            let mut view = mount_external(
                cx,
                &controller,
                MenuOptions {
                    open: controlled.then_some(false),
                    on_open_change: Some(Rc::new(move |open, details| {
                        if open {
                            assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                        } else {
                            assert_eq!(details.reason, MenuOpenChangeReason::TriggerRelease);
                            assert_eq!(details.source, ChangeSource::Mouse);
                            assert!(matches!(
                                &details.event,
                                Some(InputEvent::MouseUp(event)) if event.position == outside
                            ));
                        }
                    })),
                    ..Default::default()
                },
            );
            view.context().update(|window, _| window.activate_window());
            view.settle();
            let second = view.part("Second").unwrap();
            view.context()
                .simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
            let menu = view
                .root()
                .clone()
                .read_with(view.context(), |root, _| root.menu.clone());
            if controlled {
                assert!(!controller.is_open());
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(true, cx)
                });
            }
            assert!(controller.is_open());
            let result = view
                .context()
                .update(|window, cx| controller.open(Default::default(), window, cx));
            view.settle();
            view.context()
                .executor()
                .advance_clock(Duration::from_millis(200));
            view.context()
                .simulate_mouse_up(outside, MouseButton::Left, Modifiers::default());
            view.settle();
            if controlled {
                assert!(controller.is_open());
                menu.update(view.context(), |menu, cx| {
                    menu.set_controlled_open(false, cx)
                });
                view.settle();
            }
            assert!(!controller.is_open());
            let result = result.await;
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::TriggerRelease)
            );
            assert_eq!(result.source, ChangeSource::Mouse);
            assert_eq!(result.return_value, None);
            view.context().update(|window, cx| {
                assert!(
                    !controller
                        .trigger_element(cx)
                        .unwrap()
                        .focus
                        .is_focused(window)
                );
            });
            // The detached panel's handle can retain focus after an outside
            // release. It isn't an inline trigger when the menu is closed.
            view.keys("alt-up down enter space");
            view.settle();
            assert!(!controller.is_open());
        }
    }

    #[gpui::test]
    fn removing_held_external_trigger_cancels_selection_even_when_close_is_vetoed(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menu::create_menu_controller();
        let closes = Rc::new(Cell::new(0));
        let mut view = mount_external(
            cx,
            &controller,
            MenuOptions {
                on_open_change: Some(Rc::new({
                    let closes = closes.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::Imperative);
                            details.cancel();
                            closes.set(closes.get() + 1);
                        }
                    }
                })),
                on_action: Some(Rc::new(|_, _| panic!("released press of removed trigger"))),
                ..Default::default()
            },
        );
        view.context().update(|window, _| window.activate_window());
        view.settle();
        let second = view.part("Second").unwrap();
        view.context()
            .simulate_mouse_down(second, MouseButton::Left, Modifiers::default());
        let root = view.root().clone();
        root.update(view.context(), |root, cx| {
            root.second = false;
            cx.notify();
        });
        view.settle();
        assert_eq!(closes.get(), 1);
        assert!(controller.is_open());
        let item = view.part("menu-item-0").unwrap();
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(200));
        view.context()
            .simulate_mouse_up(item, MouseButton::Left, Modifiers::default());
        view.settle();
        assert!(controller.is_open());
        assert_eq!(closes.get(), 1);
    }
}
