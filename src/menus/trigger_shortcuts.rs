//! Each mounted trigger owns its chord and the data menu's item shortcuts.
use super::*;
use crate::menu::MenuTriggerProps;
use crate::shortcuts::{SHORTCUTS, ShortcutLayer};
use gpui::ElementId;

#[derive(Default)]
struct Bindings {
    props: MenuTriggerProps,
    trigger: Option<ShortcutId>,
    items: Vec<(usize, SharedString)>,
    item_ids: Vec<ShortcutId>,
    layer: Rc<Cell<ShortcutLayer>>,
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
        let items = self.item_keys.borrow();
        let keys = props.shortcut.as_ref().filter(|s| !s.trim().is_empty());
        if keys.is_none() && items.is_empty() {
            return;
        }
        let registry = SHORTCUTS(window, cx);
        let bindings =
            window.use_keyed_state(("menu-shortcuts", self.entity.entity_id()), cx, |_, cx| {
                let registry = registry.downgrade();
                cx.on_release(move |bindings: &mut Bindings, cx| {
                    _ = registry.update(cx, |registry, _| {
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
                Bindings::default()
            });
        // GPUI publishes the trigger's focus ancestry after painting.
        let layer = bindings.read(cx).layer.clone();
        let focus = focus.clone();
        window.defer(cx, move |window, cx| {
            let order = crate::platform::dialog_order_for(&focus, window, cx);
            layer.set(order.map_or(ShortcutLayer::Page, |order| {
                ShortcutLayer::Popup(Some(order))
            }));
        });
        bindings.update(cx, |bindings, cx| {
            let changed = bindings.props.shortcut != props.shortcut;
            bindings.props = props.clone();
            if !changed && bindings.items == *items {
                return;
            }
            let binding = cx.weak_entity();
            let layer = bindings.layer.clone();
            let resolve: Rc<dyn Fn() -> ShortcutLayer> = Rc::new(move || layer.get());
            let target = self.entity.clone();
            let live: Rc<dyn Fn() -> bool> = Rc::new(move || target.upgrade().is_some());
            let options = || ShortcutOptions {
                when: Some(live.clone()),
                layer: Some(resolve.clone()),
                ..Default::default()
            };
            registry.update(cx, |registry, _| {
                // Last registration wins in a layer. Items come last on mount.
                // Replacing just the trigger chord makes it the newest one.
                if changed {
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
                }
                if bindings.items != *items {
                    for id in bindings.item_ids.drain(..) {
                        registry.unregister(id);
                    }
                    for (row, keys) in items.iter() {
                        let menu = self.entity.clone();
                        let row = *row;
                        bindings.item_ids.push(registry.register(
                            keys.to_string(),
                            move |_, _, cx| {
                                _ = menu.update(cx, |menu, cx| menu.item_shortcut(row, cx));
                            },
                            options(),
                        ));
                    }
                    bindings.items.clone_from(&items);
                }
            });
        });
    }
}

impl Menu {
    pub(super) fn collect_item_keys(&self) {
        fn visit(rows: &[Row], panel: &[PanelRow], out: &mut Vec<(usize, SharedString)>) {
            for id in items(panel) {
                let row = &rows[id];
                if row.item.disabled {
                    continue;
                }
                if matches!(row.item.kind, MenuItemKind::Action)
                    && let Some(keys) = &row.item.shortcut
                    && !keys.trim().is_empty()
                {
                    out.push((id, keys.clone()));
                }
                visit(rows, &row.children, out);
            }
        }
        let mut keys = self.state.item_keys.borrow_mut();
        keys.clear();
        if self.item_shortcuts {
            visit(&self.rows, &self.panels[0], &mut keys);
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
            || self
                .menubar
                .upgrade()
                .is_some_and(|bar| bar.state().disabled)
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
        if self.request_root_open(root, MenuInitialFocus::First, request, cx)
            && self.is_open()
            && self.active.is_some()
        {
            self.focus.focus(window, cx);
        }
    }
}
