//! Upstream `foundation/kernel/primitive.ts`. Create with `define_primitive::<P>().create(id, options)`.
//! Rust implements the API on P and projects typed state instead of spreading partial objects.

use gpui::{App, EntityId, SharedString};
use std::{
    cell::{Cell, OnceCell, RefCell},
    ops::Deref,
    rc::Rc,
};

use super::{
    ChangeSource, Controller, Feature, PartHandle, PropSchema, SlotFactory, SlotName, StatePatch,
    Store, Subscription, TypesOf,
    keep::{CleanupFailures, Lifecycle},
    part::Parts,
    with_source,
};

/// One component's options, state and behavior, without any elements.
///
/// The implementing type is the component's API. `setup` makes it for each
/// instance and keeps the [`PrimitiveContext`] it reads and writes through.
/// [`SlotDefinition`](super::SlotDefinition)s describe the parts, and an adapter renders them.
#[diagnostic::on_unimplemented(
    message = "implement Primitive with state and setup to define the component API"
)]
pub trait Primitive: Sized + 'static {
    /// The component's name, such as `select`. Part names start with it.
    const NAME: &'static str;
    /// State keys that parts follow on their own, so a write to them leaves the
    /// component's full render valid.
    const LIVE: &'static [Self::Key] = &[];
    /// What the app passes on every render.
    type Options: 'static;
    /// What the parts show.
    type State: Clone + PartialEq + 'static;
    /// Names the fields of the state in store updates.
    type Key: Clone + PartialEq + 'static;

    /// Diagnostic label, which defaults to the component name.
    const LABEL: &'static str = Self::NAME;

    /// The options schema for this primitive.
    #[must_use]
    fn options() -> PropSchema {
        PropSchema::default()
    }

    /// Reports each controlled key, whether its value is supplied and whether
    /// its default is supplied. Rust cannot inspect the option fields by name.
    fn controlled(_: &Self::Options, _: impl FnMut(&'static str, bool, bool)) {}

    /// The public slots, indexed by name.
    #[must_use]
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
    }

    /// Controller supplied by the current options.
    #[must_use]
    fn controller(_: &Self::Options) -> Option<Controller<Self>> {
        None
    }

    /// Whether the API can wait until its first use.
    #[must_use]
    fn asleep(_: &Self::Options) -> bool {
        false
    }

    /// Projects synchronized fields onto held state without performing a write.
    /// Supply only the fields controlled or derived from the current options.
    #[must_use]
    fn project(_: &Self::Options, _: &Self::State) -> StatePatch<Self::State, Self::Key> {
        StatePatch::default()
    }

    /// The state an instance starts with.
    fn state(options: &Self::Options) -> Self::State;

    /// Makes the API of a new instance.
    fn setup(context: &PrimitiveContext<Self>) -> Self;

    /// Applies options that just arrived, such as controlled values.
    fn sync(&self, _previous: &Self::Options, _context: &PrimitiveContext<Self>) {}
}

type Cleanup = Box<dyn FnOnce()>;

thread_local! {
    static DESTROYING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn is_destroying() -> bool {
    DESTROYING.get()
}

type OptionsListener<P> = Rc<
    dyn Fn(&<P as Primitive>::Options, Option<&<P as Primitive>::State>) -> Option<ChangeSource>,
>;
type ViewedProps = (SlotName, SharedString, Rc<dyn std::any::Any>);

type Patch<P> = StatePatch<<P as Primitive>::State, <P as Primitive>::Key>;
type Derivation<P> = Rc<
    dyn Fn(
        &<P as Primitive>::Options,
        &<P as Primitive>::State,
        &<P as Primitive>::State,
        bool,
    ) -> Patch<P>,
>;

struct Shared<P: Primitive> {
    derivations: RefCell<Vec<Derivation<P>>>,
    id: SharedString,
    listeners: RefCell<Vec<OptionsListener<P>>>,
    viewed: RefCell<Vec<ViewedProps>>,
    options: RefCell<Rc<P::Options>>,
    store: Store<P::State, P::Key>,
    parts: Parts,
    view: Cell<Option<EntityId>>,
    cleanups: RefCell<Vec<Cleanup>>,
    lifecycle: Rc<Lifecycle>,
}

impl<P: Primitive> std::fmt::Debug for Shared<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("parts", &self.parts)
            .field("view", &self.view)
            .field("destroyed", &self.lifecycle.destroyed())
            .finish_non_exhaustive()
    }
}

/// What an instance's API works with: its options, state and parts.
#[derive(Debug)]
pub struct PrimitiveContext<P: Primitive>(Rc<Shared<P>>);

impl<P: Primitive> Clone for PrimitiveContext<P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<P: Primitive> PrimitiveContext<P> {
    /// Registers a projection from arriving options, the synchronized state
    /// so far and the original state. Projections compose in registration order.
    #[doc(alias = "deriveFromOptions")]
    pub fn derive_from_options(
        &self,
        derive: impl Fn(&P::Options, &P::State, &P::State) -> Patch<P> + 'static,
    ) {
        self.0
            .derivations
            .borrow_mut()
            .push(Rc::new(move |options, next, held, _| {
                derive(options, next, held)
            }));
    }

    /// Keeps dependent fields current on local writes and in option previews.
    /// Pass false to ignore changes confined to live fields on a local write.
    #[doc(alias = "deriveState")]
    pub fn derive_state(&self, live: bool, derive: impl Fn(&P::State) -> Patch<P> + 'static) {
        let derive = Rc::new(derive);
        let weak = Rc::downgrade(&self.0);
        let read = derive.clone();
        let subscription = self.store().subscribe(move |update| {
            if (live || !update.live_only)
                && let Some(shared) = weak.upgrade()
            {
                let patch = read(&shared.store.get());
                if !patch.is_empty() {
                    shared.store.set(patch, false);
                }
            }
        });
        self.on_destroy(move || drop(subscription));
        let weak = Rc::downgrade(&self.0);
        self.0
            .derivations
            .borrow_mut()
            .push(Rc::new(move |_, next, _, synced| {
                if synced && let Some(shared) = weak.upgrade() {
                    return shared.store.view(next.clone(), || derive(next));
                }
                StatePatch::default()
            }));
    }

    fn project(&self, options: &P::Options, held: &P::State) -> Patch<P> {
        let mut patch = P::project(options, held);
        for derive in self.0.derivations.borrow().iter() {
            let next = patch.merge(held, &[]);
            let state = next.as_ref().map_or(held, |(state, _)| state);
            patch.extend(derive(options, state, held, !patch.is_empty()));
        }
        patch
    }

    pub(crate) fn is_destroyed(&self) -> bool {
        self.0.lifecycle.destroyed()
    }

    #[cfg(debug_assertions)]
    pub(super) fn alive(&self) -> impl Fn() -> bool + use<P> {
        let weak = Rc::downgrade(&self.0);
        move || {
            weak.upgrade()
                .is_some_and(|shared| !shared.lifecycle.destroyed())
        }
    }

    /// The stable id supplied at creation.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        &self.0.id
    }

    /// Component label used in diagnostics.
    #[must_use]
    pub fn label(&self) -> &'static str {
        P::LABEL
    }

    /// Runs before synchronized fields land. The last returned source wins.
    #[doc(alias = "onOptions")]
    pub fn on_options(
        &self,
        listener: impl Fn(&P::Options, Option<&P::State>) -> Option<ChangeSource> + 'static,
    ) {
        self.0.listeners.borrow_mut().push(Rc::new(listener));
    }

    /// The connected element of a keyed part, or the first connected element in a slot.
    #[must_use]
    pub fn element(&self, slot: SlotName, key: Option<&str>) -> Option<Rc<PartHandle>> {
        self.parts().connected(slot, key)
    }

    /// Reads preview props first, then the last render of this key.
    /// A different concrete props type returns `None`. Name the type before reading a field.
    ///
    /// ```compile_fail,E0282
    /// # use gpui_ui_sdk::kernel::{Primitive, PrimitiveContext};
    /// fn disabled<P: Primitive>(context: &PrimitiveContext<P>) -> bool {
    ///     context.props("item", "a").unwrap().disabled
    /// }
    /// ```
    ///
    /// ```compile_fail,E0609
    /// # use gpui_ui_sdk::kernel::{Primitive, PrimitiveContext};
    /// struct Item { disabled: bool }
    /// fn disabled<P: Primitive>(context: &PrimitiveContext<P>) -> bool {
    ///     context.props::<Item>("item", "a").unwrap().disabeld
    /// }
    /// ```
    #[must_use]
    pub fn props<Props: 'static>(&self, slot: SlotName, key: &str) -> Option<Rc<Props>> {
        if let Some((_, _, props)) = self
            .0
            .viewed
            .borrow()
            .iter()
            .rev()
            .find(|(name, k, _)| *name == slot && k.as_ref() == key)
        {
            return props.clone().downcast().ok();
        }
        self.parts().lookup(slot, key)?.props()
    }

    /// Makes prospective props visible to reads during one render.
    pub fn view_props<Props: 'static, R>(
        &self,
        slot: SlotName,
        key: SharedString,
        props: Rc<Props>,
        read: impl FnOnce() -> R,
    ) -> R {
        struct Pop<'a, P: Primitive>(&'a Shared<P>);
        impl<P: Primitive> Drop for Pop<'_, P> {
            fn drop(&mut self) {
                self.0.viewed.borrow_mut().pop();
            }
        }
        self.0.viewed.borrow_mut().push((slot, key, props));
        let _pop = Pop(&self.0);
        read()
    }

    /// The options the renderer supplied most recently.
    #[must_use]
    pub fn options(&self) -> Rc<P::Options> {
        self.0.options.borrow().clone()
    }

    /// The state shared by the instance's parts.
    #[must_use]
    pub fn store(&self) -> &Store<P::State, P::Key> {
        &self.0.store
    }

    /// The parts that rendered, for focus and measured bounds.
    #[must_use]
    pub fn parts(&self) -> &Parts {
        &self.0.parts
    }

    /// Draws the instance again, with the views its parts are in, since GPUI
    /// skips a cached view until it is told to draw. Safe to call while GPUI draws.
    pub fn notify(&self, cx: &mut App) {
        let mut views = self.0.parts.views();
        views.extend(self.0.view.get());
        cx.defer(move |cx| views.into_iter().for_each(|view| cx.notify(view)));
    }

    /// Names the GPUI view that `notify` redraws.
    pub(crate) fn attach(&self, view: EntityId) {
        self.0.view.set(Some(view));
    }

    /// Starts external work whenever the renderer keeps this instance.
    /// The returned cleanup runs on release or destruction.
    pub(crate) fn when_kept<C: FnOnce() + 'static>(
        &self,
        mut start: impl FnMut() -> Option<C> + 'static,
    ) {
        self.0.lifecycle.add(Box::new(move || {
            start().map(|cleanup| Box::new(cleanup) as Cleanup)
        }));
    }

    /// Registers a cleanup owned by the instance.
    #[doc(alias = "onDestroy")]
    pub fn on_destroy(&self, cleanup: impl FnOnce() + 'static) {
        if !self.0.lifecycle.destroyed() {
            self.0.cleanups.borrow_mut().push(Box::new(cleanup));
        }
    }
}

/// One renderer's instance of a primitive. It dereferences to the API.
pub struct PrimitiveInstance<P: Primitive> {
    /// Name of the primitive.
    pub name: &'static str,
    /// Compile-time state, API and options information.
    pub types: TypesOf<P>,
    api: OnceCell<P>,
    pub(super) slots: Rc<SlotFactory<P>>,
    pub(super) features: RefCell<Vec<Rc<Feature<P>>>>,
    pending: RefCell<super::store::Listeners<()>>,
    #[cfg(debug_assertions)]
    controls: RefCell<super::dev::Controls>,
    context: PrimitiveContext<P>,
}

impl<P: Primitive> std::fmt::Debug for PrimitiveInstance<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrimitiveInstance")
            .field("name", &self.name)
            .field("id", &self.id())
            .field("awake", &self.api.get().is_some())
            .finish_non_exhaustive()
    }
}

impl<P: Primitive> PrimitiveInstance<P> {
    pub(super) fn make(
        id: SharedString,
        options: P::Options,
        slots: Rc<SlotFactory<P>>,
        lifecycle: Rc<Lifecycle>,
    ) -> Self {
        let base = P::state(&options);
        let initial = P::project(&options, &base)
            .merge(&base, &[])
            .map_or(base, |(state, _)| state);
        let store = Store::new(initial, P::LIVE.iter().cloned());
        let context = PrimitiveContext(Rc::new(Shared {
            id,
            listeners: RefCell::default(),
            derivations: RefCell::default(),
            viewed: RefCell::default(),
            options: RefCell::new(Rc::new(options)),
            store,
            parts: Parts::default(),
            view: Cell::new(None),
            cleanups: RefCell::default(),
            lifecycle,
        }));
        let instance = Self {
            name: P::NAME,
            types: std::marker::PhantomData,
            slots,
            features: RefCell::default(),
            pending: RefCell::default(),
            #[cfg(debug_assertions)]
            controls: RefCell::default(),
            api: OnceCell::new(),
            context,
        };
        #[cfg(debug_assertions)]
        instance
            .controls
            .borrow_mut()
            .check::<P>(instance.id(), &instance.options());
        #[cfg(debug_assertions)]
        instance
            .controls
            .borrow()
            .report::<P>(instance.id(), "create");
        if !P::asleep(&instance.options()) {
            instance.api();
        }
        instance
    }

    /// Returns the stable instance id.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    /// Initializes the API on demand, then completes any sleeping bindings.
    pub fn api(&self) -> &P {
        if let Some(api) = self.api.get() {
            return api;
        }
        let api = self.api.get_or_init(|| {
            super::keep::in_scope(&self.context.0.lifecycle, || P::setup(&self.context))
        });
        self.pending.take().snapshot()(&());
        api
    }

    pub(super) fn awake(&self) -> Option<&P> {
        self.api.get()
    }

    pub(super) fn when_awake(&self, run: impl Fn() + 'static) -> Option<Subscription> {
        if self.awake().is_some() {
            run();
            None
        } else {
            Some(self.pending.borrow_mut().subscribe(move |()| run()))
        }
    }

    /// Installs a feature once by identity, only on this instance.
    pub fn r#use(&self, feature: Rc<Feature<P>>) {
        if self
            .features
            .borrow()
            .iter()
            .any(|used| Rc::ptr_eq(used, &feature))
        {
            return;
        }
        self.features.borrow_mut().push(feature.clone());
        if feature.slots.needs_api() || feature.extend.is_some() {
            let api = self.api();
            if let Some(extend) = feature.extend {
                extend(api);
            }
        }
    }

    /// Current state, including any preview active during this read.
    #[must_use]
    pub fn get(&self) -> P::State {
        self.store().get()
    }

    /// Listens to component state changes.
    pub fn subscribe(&self, listener: impl Fn() + 'static) -> Subscription {
        self.store().subscribe(move |_| listener())
    }

    /// Returns the projected state only when it would change the render.
    #[must_use]
    pub fn preview(&self, next: &P::Options, rendering: bool) -> Option<P::State> {
        let current = self.get();
        let (state, keys) = self.context.project(next, &current).merge(&current, &[])?;
        (!rendering || keys.iter().any(|k| !P::LIVE.contains(k))).then_some(state)
    }

    /// Scopes a read to a preview, leaving writes based on held state.
    pub fn view<R>(&self, state: P::State, read: impl FnOnce() -> R) -> R {
        self.store().view(state, read)
    }

    /// Reads the renderer's current options ahead of delivery.
    pub fn follow(&self, current: impl Fn() -> Rc<P::Options> + 'static) {
        let shared = Rc::downgrade(&self.context.0);
        let last = RefCell::new(StatePatch::default());
        self.store().follow(move |state| {
            let Some(shared) = shared
                .upgrade()
                .filter(|shared| !shared.lifecycle.destroyed())
            else {
                return last.borrow().clone();
            };
            let projected = PrimitiveContext(shared).project(&current(), state);
            last.replace(projected.clone());
            projected
        });
    }

    /// The options, state and parts.
    pub fn context(&self) -> &PrimitiveContext<P> {
        &self.context
    }

    /// The state shared by the instance's parts.
    pub(crate) fn store(&self) -> &Store<P::State, P::Key> {
        self.context.store()
    }

    /// The options the renderer supplied most recently.
    pub(crate) fn options(&self) -> Rc<P::Options> {
        self.context.options()
    }

    /// Applies new options and synchronizes controlled state.
    #[doc(alias = "setOptions")]
    pub fn set_options(&self, options: P::Options) {
        if !self.is_destroyed() {
            #[cfg(debug_assertions)]
            self.controls.borrow_mut().check::<P>(self.id(), &options);
            let options = Rc::new(options);
            let previous = self.context.0.options.replace(options.clone());
            if !P::asleep(&options) {
                self.api();
            }
            let revision = self.store().revision();
            let held = self.store().held();
            let mut synced = self
                .context
                .project(&self.options(), &held)
                .merge(&held, &[]);
            let mut source = None;
            // Each delivery has its own preview, but a nested set_options can
            // replace the options seen by subsequent listeners and the landing.
            for index in 0.. {
                let listener = self.context.0.listeners.borrow().get(index).cloned();
                let Some(listener) = listener else { break };
                source = listener(&self.options(), synced.as_ref().map(|(s, _)| s)).or(source);
            }
            if self.store().revision() != revision {
                let landed = self.store().held();
                synced = self
                    .context
                    .project(&self.options(), &landed)
                    .merge(&landed, &[]);
            }
            with_source(source, || {
                if let Some((state, keys)) = synced {
                    self.store().commit(keys, true, state);
                }
                if let Some(api) = self.awake() {
                    api.sync(&previous, &self.context);
                }
            });
        }
    }

    /// Starts effects after the renderer commits to holding this instance.
    pub(super) fn keep(&self) {
        self.context.0.lifecycle.keep();
    }

    pub(super) fn is_kept(&self) -> bool {
        self.context.0.lifecycle.active()
    }

    /// Whether the instance was destroyed, because its root left the tree.
    pub fn is_destroyed(&self) -> bool {
        self.context.is_destroyed()
    }

    /// Stops external work while retaining state and options for a later keep.
    pub(super) fn release(&self) {
        self.context.0.lifecycle.release();
    }

    /// Releases effects and runs instance cleanups once.
    ///
    /// # Panics
    ///
    /// Resumes the first callback panic after cleanup finishes, unless the
    /// thread is already unwinding.
    pub fn destroy(&self) {
        if self.context.0.lifecycle.destroyed() {
            return;
        }
        let mut failures = CleanupFailures::default();
        self.context.0.lifecycle.destroy(&mut failures);
        let _ = failures.run(|| drop(self.pending.take()));
        let _ = failures.run(|| drop(self.context.0.listeners.take()));
        let _ = failures.run(|| drop(self.context.0.derivations.take()));
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                DESTROYING.set(self.0);
            }
        }
        {
            let _restore = Restore(DESTROYING.replace(true));
            for cleanup in self.context.0.cleanups.take() {
                let _ = failures.run(cleanup);
            }
        }
        #[cfg(debug_assertions)]
        let _ = failures.run(|| self.controls.borrow().report::<P>(self.id(), "destroy"));
        failures.finish();
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
#[path = "primitive_cleanup_tests.rs"]
mod cleanup_tests;

impl<P: Primitive> Deref for PrimitiveInstance<P> {
    type Target = P;

    fn deref(&self) -> &P {
        self.api()
    }
}

impl<P: Primitive> Drop for PrimitiveInstance<P> {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// Version advanced by writes that affect rendering.
#[must_use]
#[doc(alias = "renderVersion")]
pub fn render_version<P: Primitive>(instance: &PrimitiveInstance<P>) -> u64 {
    instance.store().renders()
}
