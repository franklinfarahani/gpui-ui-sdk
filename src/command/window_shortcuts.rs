//! Let the window root dispatch shortcuts while focus is outside the palette.
//! The view can survive an unmount, so registrations belong to the element.
use super::*;
use crate::shortcuts::{SHORTCUTS, ShortcutId, ShortcutLayer, ShortcutOptions, Shortcuts};
use std::cell::Cell;

#[derive(Default)]
struct Bindings {
    keys: Vec<(String, String)>,
    ids: Vec<ShortcutId>,
    layer: Rc<Cell<ShortcutLayer>>,
}

fn collect(items: &CommandData, keys: &mut Vec<(String, String)>) {
    for (item, _) in commands(items) {
        if !item.disabled
            && let Some(shortcut) = item
                .shortcut
                .as_ref()
                .filter(|keys| !keys.trim().is_empty())
        {
            keys.push((item.value.clone(), shortcut.clone()));
        }
        if let Some(children) = &item.items {
            collect(children, keys);
        }
    }
}

impl Bindings {
    fn clear(&mut self, registry: &mut Shortcuts) {
        for id in self.ids.drain(..) {
            registry.unregister(id);
        }
    }
}

impl Command {
    pub(super) fn bind_shortcuts(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut keys = vec![];
        collect(&self.options.items, &mut keys);
        let engine = self.engine.read(cx);
        if !engine.showing_empty_items()
            && let Some(page) = self.composed_page(engine.pages())
        {
            collect(&page.entries, &mut keys);
        }
        // Omitting the state on a frame also releases any previous bindings.
        if keys.is_empty() {
            return;
        }
        let api = CommandApi(cx.weak_entity());
        let registry = SHORTCUTS(window, cx);
        let bindings = window.use_keyed_state(("command-shortcuts", api.id()), cx, |_, cx| {
            let registry = registry.downgrade();
            cx.on_release(move |bindings: &mut Bindings, cx| {
                let _ = registry.update(cx, |registry, _| bindings.clear(registry));
            })
            .detach();
            Bindings::default()
        });
        // GPUI publishes the focus tree after paint. A panel can open or move
        // without the palette changing any of its keys.
        let focus = self.engine.read(cx).focus.clone();
        let layer = bindings.read(cx).layer.clone();
        window.defer(cx, move |window, cx| {
            let order = crate::platform::dialog_order_for(&focus, window, cx);
            layer.set(match order {
                Some(order) => ShortcutLayer::Popup(Some(order)),
                None => ShortcutLayer::Page,
            });
        });
        if bindings.read(cx).keys == keys {
            return;
        }
        bindings.update(cx, |bindings, cx| {
            registry.update(cx, |registry, _| {
                bindings.clear(registry);
                let layer = bindings.layer.clone();
                let resolve: Rc<dyn Fn() -> ShortcutLayer> = Rc::new(move || layer.get());
                for (key, shortcut) in &keys {
                    let api = api.clone();
                    let key = key.clone();
                    bindings.ids.push(registry.register(
                        shortcut.clone(),
                        move |event, _, cx| {
                            if let Some(engine) = api.write_target(
                                CommandValueChangeReason::Shortcut,
                                Some(InputEvent::Key(event.clone())),
                                cx,
                            ) {
                                engine.update(cx, |engine, cx| engine.run(&key, cx));
                            }
                        },
                        ShortcutOptions {
                            layer: Some(resolve.clone()),
                            ..Default::default()
                        },
                    ));
                }
            });
            bindings.keys = keys;
        });
    }
}
