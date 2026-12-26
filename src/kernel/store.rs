//! Upstream `foundation/kernel/store.ts`. Write typed fields with `store.set(patch, false)`.
//! Numeric fields follow Object.is. Other Rust values supply their own equality.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// A committed store write, including the state immediately before the write.
#[derive(Clone, Debug)]
pub struct StoreUpdate<S, K> {
    /// The previous state.
    pub previous: S,
    /// The keys changed by the write.
    pub changed: Vec<K>,
    /// Whether the write touched only live fields.
    pub live_only: bool,
    /// Whether the renderer already received the values through its own inputs.
    pub delivered: bool,
}

/// Drops a store or controller subscription. Callbacks already running can finish.
#[must_use]
pub struct Subscription(Option<Box<dyn FnOnce()>>);

impl Subscription {
    /// Runs the returned binding's cleanup when its guard is dropped.
    pub fn new(cleanup: impl FnOnce() + 'static) -> Self {
        Self(Some(Box::new(cleanup)))
    }
}

impl std::fmt::Debug for Subscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subscription").finish_non_exhaustive()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}

type Callback<E> = Rc<dyn Fn(&E)>;

pub(super) struct Listeners<E>(Rc<RefCell<BTreeMap<u64, Callback<E>>>>, u64);

impl<E> std::fmt::Debug for Listeners<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listeners")
            .field("count", &self.0.borrow().len())
            .finish_non_exhaustive()
    }
}

impl<E> Default for Listeners<E> {
    fn default() -> Self {
        Self(Rc::default(), 0)
    }
}

impl<E: 'static> Listeners<E> {
    pub(super) fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    pub(super) fn subscribe(&mut self, listener: impl Fn(&E) + 'static) -> Subscription {
        let id = self.1;
        self.1 += 1;
        self.0.borrow_mut().insert(id, Rc::new(listener));
        let source = Rc::downgrade(&self.0);
        Subscription(Some(Box::new(move || {
            if let Some(source) = source.upgrade() {
                let removed = source.borrow_mut().remove(&id);
                drop(removed);
            }
        })))
    }

    pub(super) fn snapshot(&self) -> impl FnOnce(&E) + use<E> {
        let callbacks = self.snapshot_callbacks();
        move |event| callbacks.for_each(|listener| listener(event))
    }

    pub(super) fn live(&self) -> impl FnOnce(&E) + use<E> {
        let callbacks = self.callbacks(u64::MAX);
        move |event| callbacks.for_each(|listener| listener(event))
    }

    // selects.ts stores the first subscriber directly. The second promotes
    // it to a live Set, which stays a Set until this selector is removed.
    pub(super) fn selector(&self) -> impl FnOnce(&E) + use<E> {
        let callbacks = self.callbacks(if self.1 == 1 { 1 } else { u64::MAX });
        move |event| callbacks.for_each(|listener| listener(event))
    }

    pub(super) fn snapshot_callbacks(&self) -> impl Iterator<Item = Callback<E>> + use<E> {
        self.callbacks(self.1)
    }

    // Core iterates live sets during a write. Resume after the last id so
    // removals, new subscriptions and nested writes need no outstanding borrow.
    fn callbacks(&self, end: u64) -> impl Iterator<Item = Callback<E>> + use<E> {
        let source = self.0.clone();
        let mut next = 0;
        std::iter::from_fn(move || {
            let listeners = source.borrow();
            let (&id, listener) = listeners.range(next..end).next()?;
            next = id + 1;
            Some(listener.clone())
        })
    }
}

/// A shared, UI-thread state container. Component listeners run before part listeners.
#[derive(Debug)]
pub struct Store<S, K>(Rc<RefCell<Inner<S, K>>>);

/// Observes a write, including its changed keys and delivery flags.
pub type Listener<S, K> = dyn Fn(&StoreUpdate<S, K>);

type WriteField<S> = Rc<dyn Fn(&mut S) -> bool>;

/// The fields supplied by a renderer. Keeping their setters separate lets a local
/// write take precedence over a followed value for the same key.
pub struct StatePatch<S, K>(Vec<(K, WriteField<S>)>);

impl<S, K> Default for StatePatch<S, K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}
impl<S, K: Clone> Clone for StatePatch<S, K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<S, K: std::fmt::Debug> std::fmt::Debug for StatePatch<S, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(key, _)| key))
            .finish()
    }
}
impl<S: Clone + 'static, K: Clone + PartialEq> StatePatch<S, K> {
    /// Supplies a field by key, including values that currently match held state.
    pub fn set<V: PartialEq + Clone + 'static>(
        &mut self,
        key: K,
        field: fn(&mut S) -> &mut V,
        value: V,
    ) {
        let write: WriteField<S> = Rc::new(move |state| {
            let current = field(state);
            if same_value(current, &value) {
                return false;
            }
            current.clone_from(&value);
            true
        });
        self.insert(key, write);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn extend(&mut self, patch: Self) {
        for (key, write) in patch.0 {
            self.insert(key, write);
        }
    }

    fn insert(&mut self, key: K, write: WriteField<S>) {
        if let Some((_, old)) = self.0.iter_mut().find(|(k, _)| *k == key) {
            *old = write;
        } else {
            self.0.push((key, write));
        }
    }

    pub(super) fn merge(&self, state: &S, exclude: &[K]) -> Option<(S, Vec<K>)> {
        if self.0.is_empty() {
            return None;
        }
        let mut next = state.clone();
        let mut keys = Vec::new();
        for (key, write) in &self.0 {
            if !exclude.contains(key) && write(&mut next) {
                keys.push(key.clone());
            }
        }
        (!keys.is_empty()).then_some((next, keys))
    }
}

type Follow<S, K> = Rc<dyn Fn(&S) -> StatePatch<S, K>>;

#[derive(Default)]
struct Following<S, K> {
    read: Option<Follow<S, K>>,
    reading: Rc<std::cell::Cell<bool>>,
}

impl<S, K> std::fmt::Debug for Following<S, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Following")
            .field(&self.read.is_some())
            .finish()
    }
}

enum Fanout<S, K> {
    Parts(super::selects::Narrowed<S, K>),
    Custom(Box<Listener<S, K>>),
}

impl<S, K> std::fmt::Debug for Fanout<S, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parts(parts) => parts.fmt(f),
            Self::Custom(_) => f.write_str("Custom"),
        }
    }
}

type Skipping<S, K> = BTreeMap<u64, (Vec<K>, Listeners<StoreUpdate<S, K>>)>;

#[derive(Debug)]
struct Inner<S, K> {
    state: S,
    viewed: Option<S>,
    following: Following<S, K>,
    live: Vec<K>,
    renders: u64,
    writes: u64,
    revision: u64,
    component: Listeners<StoreUpdate<S, K>>,
    parts: Skipping<S, K>,
    next_group: u64,
    selections: Listeners<StoreUpdate<S, K>>,
    fanout: Option<Rc<Fanout<S, K>>>,
}

impl<S, K> Clone for Store<S, K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S: Clone + PartialEq + 'static, K: Clone + PartialEq + 'static> Store<S, K> {
    /// Creates a store with the supplied live keys.
    pub fn new(initial: S, live: impl IntoIterator<Item = K>) -> Self {
        Self(Rc::new(RefCell::new(Inner {
            state: initial,
            viewed: None,
            following: Following {
                read: None,
                reading: Rc::default(),
            },
            live: live.into_iter().collect(),
            renders: 0,
            writes: 0,
            revision: 0,
            component: Listeners::default(),
            parts: BTreeMap::new(),
            next_group: 0,
            selections: Listeners::default(),
            fanout: None,
        })))
    }

    /// Returns a snapshot of the current state.
    #[must_use]
    pub fn get(&self) -> S {
        let inner = self.0.borrow();
        if let Some(viewed) = &inner.viewed {
            return viewed.clone();
        }
        let state = inner.state.clone();
        drop(inner);
        self.followed(&state, &[]).map_or(state, |(next, _)| next)
    }

    /// Reads a partial state ahead of delivery. Local writes own the keys they change.
    pub fn follow(&self, read: impl Fn(&S) -> StatePatch<S, K> + 'static) {
        let previous = self.0.borrow_mut().following.read.replace(Rc::new(read));
        drop(previous);
    }

    fn followed(&self, state: &S, exclude: &[K]) -> Option<(S, Vec<K>)> {
        let inner = self.0.borrow();
        let read = inner.following.read.clone()?;
        let reading = inner.following.reading.clone();
        drop(inner);
        if reading.replace(true) {
            return None;
        }
        struct Restore(Rc<std::cell::Cell<bool>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _restore = Restore(reading);
        read(state).merge(state, exclude)
    }

    pub(super) fn held(&self) -> S {
        self.0.borrow().state.clone()
    }

    /// Runs a render against preview state. Patches still apply to held state.
    pub fn view<R>(&self, preview: S, render: impl FnOnce() -> R) -> R {
        struct Restore<'a, S, K>(&'a RefCell<Inner<S, K>>, Option<S>);

        impl<S, K> Drop for Restore<'_, S, K> {
            fn drop(&mut self) {
                self.0.borrow_mut().viewed = self.1.take();
            }
        }

        let previous = self.0.borrow_mut().viewed.replace(preview);
        let _restore = Restore(&self.0, previous);
        render()
    }

    /// Returns a version that advances for writes that can change a whole render.
    #[must_use]
    pub fn renders(&self) -> u64 {
        self.0.borrow().renders
    }

    /// Writes only changed fields. A delivered patch already reached the renderer.
    pub fn set(&self, patch: StatePatch<S, K>, delivered: bool) {
        if !delivered {
            let owned = patch
                .0
                .iter()
                .map(|(key, _)| key.clone())
                .collect::<Vec<_>>();
            self.land_followed(&owned);
        }
        if let Some((next, keys)) = patch.merge(&self.held(), &[]) {
            self.commit(keys, delivered, next);
        }
    }

    /// Replaces the final dispatcher. It runs after component and skipping listeners.
    #[doc(alias = "setFanout")]
    pub fn set_fanout(&self, next: impl Fn(&StoreUpdate<S, K>) + 'static) {
        let next = Rc::new(Fanout::Custom(Box::new(next)));
        let previous = self.0.borrow_mut().fanout.replace(next);
        drop(previous);
    }

    pub(super) fn narrowed(&self) -> super::selects::Narrowed<S, K> {
        let mut inner = self.0.borrow_mut();
        if let Some(Fanout::Parts(registry)) = inner.fanout.as_deref() {
            return registry.clone();
        }
        let registry = super::selects::Narrowed::default();
        let previous = inner
            .fanout
            .replace(Rc::new(Fanout::Parts(registry.clone())));
        drop(inner);
        drop(previous);
        registry
    }

    fn land_followed(&self, owned: &[K]) {
        if self.0.borrow().following.read.is_some()
            && let Some((next, keys)) = self.followed(&self.held(), owned)
        {
            self.commit(keys, true, next);
        }
    }

    /// Applies a patch and reports whether state changed. Supply the keys changed
    /// by the patch. Pass an empty list to invalidate all parts.
    pub fn update(&self, changed: Vec<K>, delivered: bool, patch: impl FnOnce(&mut S)) -> bool {
        if !delivered {
            self.land_followed(&changed);
        }
        let mut next = self.held();
        patch(&mut next);
        if same_value(&next, &self.0.borrow().state) {
            return false;
        }
        self.commit(changed, delivered, next);
        true
    }

    // Includes delivered and live writes so options listeners can invalidate
    // a projection even when the state uses a coarser equality than its fields.
    pub(super) fn revision(&self) -> u64 {
        self.0.borrow().revision
    }

    // A merged patch already compared each field. Whole-state PartialEq can
    // erase a signed-zero change or report a spurious change for a NaN.
    pub(super) fn commit(&self, changed: Vec<K>, delivered: bool, next: S) {
        let mut inner = self.0.borrow_mut();
        inner.revision += 1;
        let previous = std::mem::replace(&mut inner.state, next);
        drop(inner);
        self.notify(previous, changed, delivered);
    }

    /// Invalidates all parts without changing state.
    pub fn touch(&self) {
        self.notify(self.held(), Vec::new(), false);
    }

    fn notify(&self, previous: S, changed: Vec<K>, delivered: bool) {
        let mut inner = self.0.borrow_mut();
        let live_only = !changed.is_empty() && changed.iter().all(|key| inner.live.contains(key));
        inner.renders += u64::from(!live_only);
        inner.writes += u64::from(!delivered);
        let component = inner.component.live();
        drop(inner);
        let update = StoreUpdate {
            previous,
            changed,
            live_only,
            delivered,
        };
        component(&update);
        let mut next = 0;
        loop {
            let parts = self.0.borrow();
            let Some((&id, (_, group))) = parts.parts.range(next..).find(|(_, (skip, _))| {
                update.changed.is_empty() || update.changed.iter().any(|key| !skip.contains(key))
            }) else {
                break;
            };
            next = id + 1;
            let send = group.live();
            drop(parts);
            send(&update);
        }
        let selections = self.0.borrow().selections.snapshot();
        selections(&update);
        let fanout = self.0.borrow().fanout.clone();
        match fanout.as_deref() {
            Some(Fanout::Custom(send)) => send(&update),
            Some(Fanout::Parts(parts)) if !parts.is_empty() => parts.notify(&update, &self.get()),
            _ => {}
        }
    }

    /// Subscribes to every write, including live and renderer-delivered writes.
    pub fn subscribe(&self, listener: impl Fn(&StoreUpdate<S, K>) + 'static) -> Subscription {
        self.0.borrow_mut().component.subscribe(listener)
    }

    /// Subscribes after component listeners, skipping writes whose keys are all in `skip`.
    pub fn subscribe_skipping(
        &self,
        skip: Vec<K>,
        listener: impl Fn(&StoreUpdate<S, K>) + 'static,
    ) -> Subscription {
        let mut inner = self.0.borrow_mut();
        let id = inner
            .parts
            .iter()
            .find_map(|(&id, (keys, _))| (*keys == skip).then_some(id))
            .unwrap_or_else(|| {
                let id = inner.next_group;
                inner.next_group += 1;
                id
            });
        let guard = inner
            .parts
            .entry(id)
            .or_insert_with(|| (skip, Listeners::default()))
            .1
            .subscribe(listener);
        let weak = Rc::downgrade(&self.0);
        Subscription::new(move || {
            drop(guard);
            if let Some(store) = weak.upgrade()
                && store
                    .borrow()
                    .parts
                    .get(&id)
                    .is_some_and(|(_, group)| group.is_empty())
            {
                let removed = store.borrow_mut().parts.remove(&id);
                drop(removed);
            }
        })
    }

    /// Watches an individual projection, including updates to live fields.
    pub fn select<V: Clone + PartialEq + 'static>(
        &self,
        read: impl Fn(&S) -> V + 'static,
        listener: impl Fn(&V) + 'static,
    ) -> Subscription {
        self.select_with_update(read, move |current, _| listener(current))
    }

    /// Watches a projection of the supplied keys. Compares each relevant write's
    /// previous state with the state after component listeners have run.
    pub fn select_keys<V: PartialEq + 'static>(
        &self,
        keys: Vec<K>,
        read: impl Fn(&S) -> V + 'static,
        listener: impl Fn(&V, &StoreUpdate<S, K>) + 'static,
    ) -> Subscription {
        let weak = Rc::downgrade(&self.0);
        self.0.borrow_mut().selections.subscribe(move |update| {
            if !update.changed.is_empty() && !update.changed.iter().any(|key| keys.contains(key)) {
                return;
            }
            let Some(inner) = weak.upgrade() else { return };
            let current = read(&inner.borrow().state);
            if !same_value(&read(&update.previous), &current) {
                listener(&current, update);
            }
        })
    }

    /// Watches a projection and supplies the write metadata to its listener.
    pub fn select_with_update<V: Clone + PartialEq + 'static>(
        &self,
        read: impl Fn(&S) -> V + 'static,
        listener: impl Fn(&V, &StoreUpdate<S, K>) + 'static,
    ) -> Subscription {
        let previous = RefCell::new(read(&self.held()));
        let weak = Rc::downgrade(&self.0);
        self.0.borrow_mut().selections.subscribe(move |update| {
            let Some(inner) = weak.upgrade() else { return };
            let current = read(&inner.borrow().state);
            if !same_value(&*previous.borrow(), &current) {
                previous.replace(current.clone());
                listener(&current, update);
            }
        })
    }
}

/// Number of local writes, excluding options already delivered by the renderer.
#[must_use]
pub fn writes<S, K>(store: &Store<S, K>) -> u64 {
    store.0.borrow().writes
}

/// Whether a field would stay unchanged on assignment, including list contents.
/// For floats and their vectors and slices, NaNs match and signed zeros differ.
/// Other types, including user-defined records, supply their own `PartialEq`.
#[must_use]
#[doc(alias = "sameValue")]
pub fn same_value<T: PartialEq + ?Sized + 'static>(a: &T, b: &T) -> bool {
    // Downcast the comparator so callers can still pass unsized fields such as str.
    fn comparator<T: ?Sized + 'static, U: ?Sized + 'static>(
        compare: fn(&U, &U) -> bool,
    ) -> Option<fn(&T, &T) -> bool> {
        (&compare as &dyn std::any::Any).downcast_ref().copied()
    }

    fn list<T: PartialEq + 'static>(a: &[T], b: &[T]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b))
    }

    let compare = comparator(|x: &f32, y| x.to_bits() == y.to_bits() || x.is_nan() && y.is_nan())
        .or_else(|| comparator(|x: &f64, y| x.to_bits() == y.to_bits() || x.is_nan() && y.is_nan()))
        .or_else(|| comparator(list::<f32>))
        .or_else(|| comparator(list::<f64>))
        .or_else(|| comparator(|x: &Vec<f32>, y| list(x, y)))
        .or_else(|| comparator(|x: &Vec<f64>, y| list(x, y)));
    compare.map_or_else(|| a == b, |eq| eq(a, b))
}

/// Compares a slot's projected state, including nested fields and lists.
/// Use identity-based equality for opaque handles in the projection.
#[must_use]
#[doc(alias = "sameSlotState")]
pub fn same_slot_state<T: PartialEq + ?Sized + 'static>(a: &T, b: &T) -> bool {
    same_value(a, b)
}
