use gpui::{App, EntityId};
use std::{
    cell::{Cell, RefCell},
    ops::Deref,
    rc::Rc,
};

use super::{Store, part::Parts};

/// One component's options, state and behavior, without any elements.
///
/// The implementing type is the component's API. `setup` makes it for each
/// instance and keeps the [`PrimitiveContext`] it reads and writes through.
/// [`Slot`](super::Slot)s describe the parts, and an adapter renders them.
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

    /// The state an instance starts with.
    fn state(options: &Self::Options) -> Self::State;

    /// Makes the API of a new instance.
    fn setup(context: &PrimitiveContext<Self>) -> Self;

    /// Applies options that just arrived, such as controlled values.
    fn sync(&self, _previous: &Self::Options, _context: &PrimitiveContext<Self>) {}
}

type Cleanup = Box<dyn FnOnce()>;

struct Effect {
    start: Box<dyn FnMut() -> Option<Cleanup>>,
    stop: Option<Cleanup>,
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Effect").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Lifecycle {
    Released,
    Kept,
    Destroyed,
}

thread_local! {
    static DESTROYING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn is_destroying() -> bool {
    DESTROYING.get()
}

struct Shared<P: Primitive> {
    options: RefCell<Rc<P::Options>>,
    store: Store<P::State, P::Key>,
    parts: Parts,
    view: Cell<Option<EntityId>>,
    effects: RefCell<Vec<Effect>>,
    cleanups: RefCell<Vec<Cleanup>>,
    lifecycle: Cell<Lifecycle>,
}

impl<P: Primitive> std::fmt::Debug for Shared<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("parts", &self.parts)
            .field("view", &self.view)
            .field("effects", &self.effects)
            .field("lifecycle", &self.lifecycle)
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
    pub fn attach(&self, view: EntityId) {
        self.0.view.set(Some(view));
    }

    /// Starts external work whenever the renderer keeps this instance.
    /// The returned cleanup runs on release or destruction.
    pub fn when_kept<C: FnOnce() + 'static>(&self, mut start: impl FnMut() -> Option<C> + 'static) {
        let mut start =
            move || -> Option<Cleanup> { start().map(|cleanup| Box::new(cleanup) as Cleanup) };
        let stop = match self.0.lifecycle.get() {
            Lifecycle::Destroyed => return,
            Lifecycle::Kept => start(),
            Lifecycle::Released => None,
        };
        self.0.effects.borrow_mut().push(Effect {
            start: Box::new(start),
            stop,
        });
    }

    /// Registers a cleanup owned by the instance.
    #[doc(alias = "onDestroy")]
    pub fn on_destroy(&self, cleanup: impl FnOnce() + 'static) {
        if self.0.lifecycle.get() != Lifecycle::Destroyed {
            self.0.cleanups.borrow_mut().push(Box::new(cleanup));
        }
    }

    // Effects can register more work, so none run while the list is borrowed.
    fn each_effect(&self, mut run: impl FnMut(&mut Effect)) {
        let mut effects = self.0.effects.take();
        effects.iter_mut().for_each(&mut run);
        let added = self.0.effects.replace(effects);
        self.0.effects.borrow_mut().extend(added);
    }

    fn release(&self) {
        if self.0.lifecycle.get() == Lifecycle::Kept {
            self.0.lifecycle.set(Lifecycle::Released);
            self.each_effect(|effect| {
                if let Some(stop) = effect.stop.take() {
                    stop();
                }
            });
        }
    }
}

/// One renderer's instance of a primitive. It dereferences to the API.
#[derive(Debug)]
pub struct Instance<P: Primitive> {
    api: P,
    context: PrimitiveContext<P>,
}

impl<P: Primitive> Instance<P> {
    /// Makes an instance with its own state. It starts no external work until `keep`.
    pub fn new(options: P::Options) -> Self {
        let store = Store::new(P::state(&options), P::LIVE.iter().cloned());
        let context = PrimitiveContext(Rc::new(Shared {
            options: RefCell::new(Rc::new(options)),
            store,
            parts: Parts::default(),
            view: Cell::new(None),
            effects: RefCell::default(),
            cleanups: RefCell::default(),
            lifecycle: Cell::new(Lifecycle::Released),
        }));
        Self {
            api: P::setup(&context),
            context,
        }
    }

    /// The options, state and parts.
    pub fn context(&self) -> &PrimitiveContext<P> {
        &self.context
    }

    /// The state shared by the instance's parts.
    pub fn store(&self) -> &Store<P::State, P::Key> {
        self.context.store()
    }

    /// The options the renderer supplied most recently.
    pub fn options(&self) -> Rc<P::Options> {
        self.context.options()
    }

    /// Applies new options and synchronizes controlled state.
    pub fn set_options(&self, options: P::Options) {
        if self.context.0.lifecycle.get() != Lifecycle::Destroyed {
            let previous = self.context.0.options.replace(Rc::new(options));
            self.api.sync(&previous, &self.context);
        }
    }

    /// Keeps and releases a child with this instance. The child retains its
    /// own lifecycle and can be destroyed independently.
    pub fn keep_child<C: Primitive>(&self, child: Rc<Instance<C>>) {
        self.context.when_kept(move || {
            child.keep();
            let child = child.clone();
            Some(move || child.release())
        });
    }

    /// Starts effects after the renderer commits to holding this instance.
    pub fn keep(&self) {
        if self.context.0.lifecycle.get() == Lifecycle::Released {
            self.context.0.lifecycle.set(Lifecycle::Kept);
            self.context
                .each_effect(|effect| effect.stop = (effect.start)());
        }
    }

    /// Whether the instance was destroyed, because its root left the tree.
    pub fn is_destroyed(&self) -> bool {
        self.context.0.lifecycle.get() == Lifecycle::Destroyed
    }

    /// Stops external work while retaining state and options for a later keep.
    pub fn release(&self) {
        self.context.release();
    }

    /// Releases effects and runs instance cleanups once.
    pub fn destroy(&self) {
        if self.context.0.lifecycle.get() == Lifecycle::Destroyed {
            return;
        }
        self.release();
        self.context.0.lifecycle.set(Lifecycle::Destroyed);
        self.context.0.effects.take();
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                DESTROYING.set(self.0);
            }
        }
        let _restore = Restore(DESTROYING.replace(true));
        for cleanup in self.context.0.cleanups.take() {
            cleanup();
        }
    }
}

impl<P: Primitive> Deref for Instance<P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.api
    }
}

impl<P: Primitive> Drop for Instance<P> {
    fn drop(&mut self) {
        self.destroy();
    }
}
