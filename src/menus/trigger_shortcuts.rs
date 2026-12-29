//! Each mounted trigger owns its chord and the data menu's item shortcuts.
use super::*;
use crate::menu::MenuTriggerProps;
use crate::shortcuts::{SHORTCUTS, ShortcutLayer};
use gpui::ElementId;

#[derive(Default)]
pub(super) struct ItemKeys {
    // Keep listening when all shortcuts are behind disabled submenus.
    has_shortcuts: bool,
    enabled: Vec<(usize, SharedString)>,
    mounts: Vec<gpui::WeakEntity<Bindings>>,
}

struct Bindings {
    registry: gpui::WeakEntity<Shortcuts>,
    props: MenuTriggerProps,
    trigger: Option<ShortcutId>,
    item_ids: Vec<ShortcutId>,
    layer: Rc<Cell<ShortcutLayer>>,
}

impl Bindings {
    fn options(&self, menu: &gpui::WeakEntity<Menu>) -> impl Fn() -> ShortcutOptions + use<> {
        let menu = menu.clone();
        let layer = self.layer.clone();
        let live: Rc<dyn Fn() -> bool> = Rc::new(move || menu.upgrade().is_some());
        let resolve: Rc<dyn Fn() -> ShortcutLayer> = Rc::new(move || layer.get());
        move || ShortcutOptions {
            when: Some(live.clone()),
            layer: Some(resolve.clone()),
            ..Default::default()
        }
    }

    fn replace_items(
        &mut self,
        menu: &gpui::WeakEntity<Menu>,
        items: &[(usize, SharedString)],
        cx: &mut App,
    ) {
        let options = self.options(menu);
        _ = self.registry.update(cx, |registry, _| {
            for id in self.item_ids.drain(..) {
                registry.unregister(id);
            }
            for &(row, ref keys) in items {
                let menu = menu.clone();
                self.item_ids.push(registry.register(
                    keys.to_string(),
                    move |_, _, cx| {
                        _ = menu.update(cx, |menu, cx| menu.item_shortcut(row, cx));
                    },
                    options(),
                ));
            }
        });
    }
}

impl MenuState {
    pub(super) fn bind_shortcuts(
        &self,
        opener: Option<ElementId>,
        props: &MenuTriggerProps,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut items = self.item_keys.borrow_mut();
        let keys = props.shortcut.as_ref().filter(|s| !s.trim().is_empty());
        if keys.is_none() && !items.has_shortcuts {
            return;
        }
        let mut mounted = false;
        let bindings = window.use_keyed_state(
            ("menu-shortcuts", self.entity.entity_id()),
            cx,
            |window, cx| {
                mounted = true;
                let registry = SHORTCUTS(window, cx).downgrade();
                cx.on_release(move |bindings: &mut Bindings, cx| {
                    _ = bindings.registry.update(cx, |registry, _| {
                        for id in bindings
                            .trigger
                            .take()
                            .into_iter()
                            .chain(bindings.item_ids.drain(..))
                        {
                            registry.unregister(id);
                        }
                    });
                })
                .detach();
                Bindings {
                    registry,
                    props: Default::default(),
                    trigger: None,
                    item_ids: Vec::new(),
                    layer: Default::default(),
                }
            },
        );
        // GPUI publishes the trigger's focus ancestry after painting.
        let layer = bindings.read(cx).layer.clone();
        let focus = focus.clone();
        window.defer(cx, move |window, cx| {
            let order = crate::platform::dialog_order_for(&focus, window, cx);
            layer.set(order.map_or(ShortcutLayer::Page, |order| {
                ShortcutLayer::Popup(Some(order))
            }));
        });
        if mounted && items.has_shortcuts {
            items.mounts.retain(|mount| mount.upgrade().is_some());
            items.mounts.push(bindings.downgrade());
        }
        bindings.update(cx, |bindings, cx| {
            let changed = bindings.props.shortcut != props.shortcut;
            bindings.props = props.clone();
            if changed {
                let binding = cx.weak_entity();
                let options = bindings.options(&self.entity);
                _ = bindings.registry.update(cx, |registry, _| {
                    if let Some(id) = bindings.trigger.take() {
                        registry.unregister(id);
                    }
                    if let Some(keys) = keys {
                        let menu = self.entity.clone();
                        let toggle =
                            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                                let Some(binding) = binding.upgrade() else {
                                    return;
                                };
                                let button = opener
                                    .clone()
                                    .map(|id| (id, binding.read(cx).props.clone()));
                                _ = menu.update(cx, |menu, cx| {
                                    menu.trigger_shortcut(0, button, event, window, cx);
                                });
                            };
                        bindings.trigger =
                            Some(registry.register(keys.to_string(), toggle, options()));
                    }
                });
            }
            // Items come last on mount. Later trigger edits only replace the trigger.
            if mounted && !items.enabled.is_empty() {
                bindings.replace_items(&self.entity, &items.enabled, cx);
            }
        });
    }
}

impl Menu {
    pub(super) fn refresh_item_shortcuts(&self, cx: &mut App) {
        fn visit(rows: &[Row], panel: &[PanelRow], enabled: bool, out: &mut ItemKeys) {
            for id in items(panel) {
                let row = &rows[id];
                if !row.item.disabled
                    && matches!(row.item.kind, MenuItemKind::Action)
                    && let Some(keys) = &row.item.shortcut
                    && !keys.trim().is_empty()
                {
                    out.has_shortcuts = true;
                    if enabled {
                        out.enabled.push((id, keys.clone()));
                    }
                }
                visit(rows, &row.children, enabled && !row.item.disabled, out);
            }
        }
        if !self.item_shortcuts {
            return;
        }
        let mut keys = self.state.item_keys.borrow_mut();
        keys.has_shortcuts = false;
        keys.enabled.clear();
        visit(&self.rows, &self.panels[0], true, &mut keys);
        // Core re-registers the whole data set in subscription order, including
        // surviving chords. A later dispatch in this update must see that order.
        for mount in &keys.mounts {
            _ = mount.update(cx, |bindings, cx| {
                bindings.replace_items(&self.state.entity, &keys.enabled, cx);
            });
        }
    }

    // Data shortcuts call onAction directly, even with the menu open. The key
    // was pressed outside the item, so only its source reaches the callback.
    fn item_shortcut(&mut self, row: usize, cx: &mut Context<Self>) {
        let key = ActionKey::Shortcut(self.rows[row].item.value.clone());
        if self.pending_actions.contains_key(&key) {
            return;
        }
        if self.action_errors.remove(&key).is_some() {
            cx.notify();
        }
        if let Some(action) = &self.on_action
            && let Some(task) = action(
                &self.rows[row].item.value,
                MenuActionDetails {
                    event: None,
                    source: crate::kernel::ChangeSource::Keyboard,
                },
            )
        {
            self.wait_for_action(key, task, None, cx);
        }
    }

    pub(super) fn trigger_shortcut(
        &mut self,
        root: usize,
        button: Option<(ElementId, MenuTriggerProps)>,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Inline setters take effect immediately, before the next paint.
        let (opener, props) = match &button {
            Some((key, props)) => (Some(key.clone()), props),
            None => (None, &self.trigger_props),
        };
        if props.disabled
            || !self.has_panel(root)
            || self.menubar_scope().is_some_and(|bar| bar.state().disabled)
        {
            return;
        }
        let event = Some(InputEvent::Key(event.clone()));
        if self.is_open() {
            self.request_close(ChangeReason::Shortcut, event, cx);
            return;
        }
        let request = RootOpen {
            placement: Placement::Trigger,
            opener,
            payload: props.payload.clone(),
            reason: ChangeReason::Shortcut,
            payload_reason: ChangeReason::Shortcut,
            event,
        };
        if self.request_root_open(root, MenuInitialFocus::First, request, Some(window), cx)
            && self.is_open()
            && self.active.is_some()
        {
            self.focus.focus(window, cx);
        }
    }
}
