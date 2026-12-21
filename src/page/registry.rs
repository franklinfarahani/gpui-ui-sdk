use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::BTreeMap,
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
        let r#type = r#type.into();
        let id = format!("{}-{}", r#type, NEXT.fetch_add(1, Ordering::Relaxed));
        Rc::make_mut(&mut self.0.entries.borrow_mut()).push(OverlayEntry {
            id: id.clone(),
            r#type,
            data: Rc::new(data),
        });
        self.notify();
        id
    }
    /// Remove an entry, ignoring a stale id.
    pub fn unmount(&self, id: &str) {
        let Some(index) = self.entries().iter().position(|e| e.id == id) else {
            return;
        };
        Rc::make_mut(&mut self.0.entries.borrow_mut()).remove(index);
        self.notify();
    }
    /// Oldest first. Identity stays stable between changes.
    #[must_use]
    pub fn entries(&self) -> Rc<Vec<OverlayEntry>> {
        self.0.entries.borrow().clone()
    }
    fn notify(&self) {
        let listeners = self.0.listeners.borrow().clone();
        for (id, listener) in listeners {
            if self.0.listeners.borrow().contains_key(&id) {
                listener();
            }
        }
    }
    /// Register a listener and return an idempotent unsubscribe function.
    pub fn subscribe<F: Fn() + 'static>(&self, listener: F) -> impl Fn() + use<F> {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.0.listeners.borrow_mut().insert(id, Rc::new(listener));
        let registry = Rc::downgrade(&self.0);
        move || {
            if let Some(registry) = registry.upgrade() {
                registry.listeners.borrow_mut().remove(&id);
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
}
