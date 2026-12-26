//! Upstream `foundation/kernel/watchers.ts`. Use `factory.watch(add)` before or after mounting.
//! A typed factory is the observation boundary. GPUI has no global page of component instances.

use super::{Primitive, PrimitiveInstance, Subscription, WithFeatures, store::Listeners};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

type Instance<P> = PrimitiveInstance<P>;
type Visit<P> = (usize, Option<Rc<Instance<P>>>);

#[derive(Debug)]
pub(super) struct Watchers<P: Primitive> {
    next: Cell<usize>,
    kept: RefCell<BTreeMap<usize, Weak<Instance<P>>>>,
    listeners: RefCell<Listeners<Visit<P>>>,
}

impl<P: Primitive> Default for Watchers<P> {
    fn default() -> Self {
        Self {
            next: Cell::new(0),
            kept: RefCell::default(),
            listeners: RefCell::default(),
        }
    }
}

impl<P: Primitive> Watchers<P> {
    pub(super) fn watch_while_kept(self: &Rc<Self>, instance: &Rc<Instance<P>>) {
        let registry = Rc::downgrade(self);
        let weak = Rc::downgrade(instance);
        instance.context().when_kept(move || {
            let registry = registry.upgrade()?;
            let instance = weak.upgrade()?;
            // A release followed by keep during add is a new observation, even
            // for the same instance. Sequence numbers also preserve mount order.
            let key = registry.next.get();
            registry.next.set(key + 1);
            registry.kept.borrow_mut().insert(key, weak.clone());
            let send = registry.listeners.borrow().snapshot();
            super::keep::attach(
                || send(&(key, Some(instance))),
                move || {
                    registry.kept.borrow_mut().remove(&key);
                    let listeners = registry.listeners.borrow().snapshot_callbacks();
                    let mut failures = super::keep::CleanupFailures::default();
                    for listener in listeners {
                        failures.run(|| listener(&(key, None)));
                    }
                    failures.finish();
                },
            )
        });
    }
}

impl<P: Primitive, G> WithFeatures<P, G> {
    /// Observes kept instances of this definition, including those already mounted.
    /// To observe roots mounted by GPUI, call
    /// `cx.default_global::<WithFeatures<P>>().watch(add)` on the app.
    /// Return a guard for the instance's listeners. Release drops that guard,
    /// and keeping the instance again starts a new observation.
    pub fn watch(
        &self,
        add: impl Fn(&Rc<PrimitiveInstance<P>>) -> Subscription + 'static,
    ) -> Subscription {
        let active = RefCell::new(BTreeMap::new());
        let registry = &self.watchers;
        let kept = Rc::downgrade(registry);
        let visit = Rc::new(move |(key, instance): &Visit<P>| {
            let previous = active.borrow_mut().remove(key);
            drop(previous);
            if let Some(instance) = instance
                && instance.is_kept()
            {
                let guard = add(instance);
                if kept
                    .upgrade()
                    .is_some_and(|registry| registry.kept.borrow().contains_key(key))
                {
                    active.borrow_mut().insert(*key, guard);
                }
            }
        });
        let join = visit.clone();
        let listener = registry
            .listeners
            .borrow_mut()
            .subscribe(move |event| join(event));
        let earlier = registry.kept.borrow().clone();
        for (key, weak) in earlier {
            if let Some(instance) = weak.upgrade()
                && registry.kept.borrow().contains_key(&key)
            {
                visit(&(key, Some(instance)));
            }
        }
        let registry = registry.clone();
        Subscription::new(move || drop((listener, registry)))
    }
}
