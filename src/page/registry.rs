use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ops::Bound::{Excluded, Unbounded},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

/// One imperative overlay, with its host-specific render data.
#[derive(Debug, Clone)]
pub struct OverlayEntry {
    /// Unique mount identity.
    pub id: String,
    /// Selects a renderer on the host.
    pub r#type: String,
    /// Native data, retained until the last snapshot is released.
    pub data: Rc<dyn Any>,
}

#[derive(Default)]
struct Registry {
    entries: RefCell<Rc<Vec<OverlayEntry>>>,
    hosts: Cell<usize>,
    listeners: RefCell<BTreeMap<u64, Rc<dyn Fn()>>>,
}
/// Shared handle to a host registry.
#[derive(Clone, Default)]
pub struct Overlays(Rc<Registry>);
impl std::fmt::Debug for Overlays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Overlays")
            .field("entries", &self.entries())
            .field("hosts", &self.0.hosts.get())
            .finish_non_exhaustive()
    }
}
thread_local! {
    #[doc(alias = "overlays")]
    /// Shared registry for the GPUI thread.
    pub static OVERLAYS:Overlays=create_overlays();
}
/// Creates an independent overlay host registry.
#[must_use]
#[doc(alias = "createOverlays")]
pub fn create_overlays() -> Overlays {
    Overlays::default()
}

static NEXT: AtomicU64 = AtomicU64::new(1);
impl Overlays {
    /// Add an entry and notify hosts synchronously.
    pub fn mount(&self, r#type: impl Into<String>, data: impl Any) -> String {
        self.mount_before_notify(r#type, data, |_| {})
    }

    // The caller can store the id before a host is able to remove this entry.
    pub(crate) fn mount_before_notify(
        &self,
        r#type: impl Into<String>,
        data: impl Any,
        mounted: impl FnOnce(&str),
    ) -> String {
        let r#type = r#type.into();
        let id = format!("{}-{}", r#type, NEXT.fetch_add(1, Ordering::Relaxed));
        Rc::make_mut(&mut self.0.entries.borrow_mut()).push(OverlayEntry {
            id: id.clone(),
            r#type,
            data: Rc::new(data),
        });
        mounted(&id);
        self.notify();
        id
    }
    // Queue entry points with a GPUI executor can check after the host has had
    // a chance to mount. A placed region may also render the entry by then.
    #[cfg(debug_assertions)]
    pub(crate) fn check_host(
        &self,
        kind: &'static str,
        id: String,
        rendered: impl FnOnce() -> bool + 'static,
        cx: &mut gpui::App,
    ) {
        if !crate::kernel::dev::enabled() {
            return;
        }
        let registry = Rc::downgrade(&self.0);
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_secs(1));
        cx.spawn(async move |_| {
            timer.await;
            if let Some(registry) = registry.upgrade().map(Overlays)
                && !registry.has_host()
                && !rendered()
                && registry.entries().iter().any(|entry| entry.id == id)
            {
                crate::kernel::warn(
                    format_args!("A {kind} opened, but no host renders it. Mount an overlay host once in your app."),
                    Some((kind, Some(&id))),
                );
            }
        }).detach();
    }

    /// Remove an entry, ignoring a stale id.
    pub fn unmount(&self, id: &str) {
        let Some(index) = self.entries().iter().position(|e| e.id == id) else {
            return;
        };
        let removed = Rc::make_mut(&mut self.0.entries.borrow_mut()).remove(index);
        self.notify();
        drop(removed);
    }
    /// Oldest first. Identity stays stable between changes.
    #[must_use]
    pub fn entries(&self) -> Rc<Vec<OverlayEntry>> {
        self.0.entries.borrow().clone()
    }
    fn notify(&self) {
        // Core's Set visits live subscribers in registration order. Release
        // the borrow so listeners can subscribe, unsubscribe, or mutate entries.
        let mut previous = 0;
        loop {
            let next = self
                .0
                .listeners
                .borrow()
                .range((Excluded(previous), Unbounded))
                .next()
                .map(|(&id, listener)| (id, Rc::clone(listener)));
            let Some((id, listener)) = next else {
                break;
            };
            previous = id;
            listener();
        }
    }
    /// Register a listener and return an idempotent unsubscribe function.
    pub fn subscribe<F: Fn() + 'static>(&self, listener: F) -> impl Fn() + use<F> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.0.listeners.borrow_mut().insert(id, Rc::new(listener));
        let registry = Rc::downgrade(&self.0);
        move || {
            if let Some(registry) = registry.upgrade() {
                let removed = registry.listeners.borrow_mut().remove(&id);
                drop(removed);
            }
        }
    }
    /// Count one mounted host until the release function runs.
    #[doc(alias = "attachHost")]
    pub fn attach_host(&self) -> impl Fn() + use<> {
        self.0.hosts.set(self.0.hosts.get() + 1);
        let registry = Rc::downgrade(&self.0);
        let attached = Cell::new(true);
        move || {
            if let Some(registry) = registry.upgrade()
                && attached.replace(false)
            {
                registry.hosts.set(registry.hosts.get() - 1);
            }
        }
    }
    /// Whether a host currently renders this registry.
    #[must_use]
    #[doc(alias = "hasHost")]
    pub fn has_host(&self) -> bool {
        self.0.hosts.get() > 0
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "page")))]
mod tests {
    use super::*;
    #[test]
    fn overlay_snapshots_change_only_on_real_mutations() {
        let registry = create_overlays();
        let calls = Rc::new(Cell::new(0));
        let stop = registry.subscribe({
            let calls = calls.clone();
            move || calls.set(calls.get() + 1)
        });
        let first = registry.mount("confirm", 42);
        let snapshot = registry.entries();
        registry.unmount("missing");
        assert!(Rc::ptr_eq(&snapshot, &registry.entries()));
        let next = registry.mount("confirm", 7);
        assert_ne!(first, next);
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].data.downcast_ref::<i32>(), Some(&42));
        assert_eq!(registry.entries()[0].id, first);
        registry.unmount(&first);
        assert_eq!(registry.entries()[0].id, next);
        stop();
        stop();
        registry.unmount(&next);
        assert_eq!(calls.get(), 3);
    }
    #[test]
    fn host_release_is_idempotent_and_registries_are_independent() {
        let registry = create_overlays();
        let a = registry.attach_host();
        let b = registry.attach_host();
        a();
        a();
        assert!(registry.has_host());
        assert!(!create_overlays().has_host());
        b();
        assert!(!registry.has_host());
    }

    #[test]
    fn notification_reentry_visits_new_listeners_and_skips_removed_ones() {
        let registry = create_overlays();
        let events = Rc::new(RefCell::new(Vec::new()));
        let stop_second = Rc::new(RefCell::new(None::<Box<dyn Fn()>>));
        let nested = Cell::new(false);
        let stop_first = registry.subscribe({
            let registry = registry.clone();
            let events = events.clone();
            let stop_second = stop_second.clone();
            move || {
                events
                    .borrow_mut()
                    .push(("first", registry.entries().len()));
                if !nested.replace(true) {
                    stop_second.borrow_mut().take().unwrap()();
                    let _stop_third = registry.subscribe({
                        let registry = Rc::downgrade(&registry.0);
                        let events = events.clone();
                        move || {
                            let registry = Overlays(registry.upgrade().unwrap());
                            events
                                .borrow_mut()
                                .push(("third", registry.entries().len()));
                        }
                    });
                    registry.mount("nested", ());
                }
            }
        });
        let stop = registry.subscribe({
            let events = events.clone();
            move || events.borrow_mut().push(("second", 0))
        });
        stop_second.replace(Some(Box::new(stop)));

        registry.mount("outer", ());
        assert_eq!(
            *events.borrow(),
            [("first", 1), ("first", 2), ("third", 2), ("third", 2)]
        );
        stop_first();
    }
}
