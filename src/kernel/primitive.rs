use gpui::{
    App, ClickEvent, Context, ElementId, Entity, FocusHandle, InteractiveElement, Stateful,
    StatefulInteractiveElement, WeakEntity, Window,
    accesskit::{Action, Role},
    div,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::{ChangeReason, ChangeSource, EventDetails, Store, Subscription, store::Listeners};

/// The state and option synchronization contract for a primitive.
pub struct Primitive<O, S, K> {
    initial: fn(&O) -> S,
    sync: fn(&O, &O, &Store<S, K>),
    live: Vec<K>,
}

impl<O, S: Clone + PartialEq + 'static, K: Clone + PartialEq + 'static> Primitive<O, S, K> {
    /// Defines how options initialize and update a primitive's state.
    pub fn new(initial: fn(&O) -> S, sync: fn(&O, &O, &Store<S, K>), live: Vec<K>) -> Self {
        Self {
            initial,
            sync,
            live,
        }
    }

    /// Creates independent stores for each renderer instance.
    pub fn create(&self, options: O) -> PrimitiveInstance<O, S, K> {
        let store = Store::new((self.initial)(&options), self.live.clone());
        PrimitiveInstance {
            options,
            store,
            sync: self.sync,
            effects: Vec::new(),
            cleanups: Vec::new(),
            lifecycle: Lifecycle::Released,
        }
    }
}

type Cleanup = Box<dyn FnOnce()>;

struct Effect {
    start: Box<dyn FnMut() -> Option<Cleanup>>,
    stop: Option<Cleanup>,
}

#[derive(Clone, Copy, PartialEq)]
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

/// A renderer's instance of a primitive definition.
pub struct PrimitiveInstance<O, S, K> {
    options: O,
    store: Store<S, K>,
    sync: fn(&O, &O, &Store<S, K>),
    effects: Vec<Effect>,
    cleanups: Vec<Cleanup>,
    lifecycle: Lifecycle,
}

impl<O, S, K> PrimitiveInstance<O, S, K> {
    /// Returns the options most recently supplied by the renderer.
    pub fn options(&self) -> &O {
        &self.options
    }

    /// Returns the state store shared by the instance's parts.
    pub fn store(&self) -> &Store<S, K> {
        &self.store
    }

    /// Applies new options and synchronizes derived or controlled state.
    pub fn set_options(&mut self, options: O) {
        if self.lifecycle == Lifecycle::Destroyed {
            return;
        }
        let previous = std::mem::replace(&mut self.options, options);
        (self.sync)(&previous, &self.options, &self.store);
    }

    /// Starts external work whenever the renderer keeps this instance.
    /// The returned cleanup runs on release or destruction.
    pub fn when_kept<C: FnOnce() + 'static>(
        &mut self,
        mut start: impl FnMut() -> Option<C> + 'static,
    ) {
        if self.lifecycle == Lifecycle::Destroyed {
            return;
        }
        let stop = if self.lifecycle == Lifecycle::Kept {
            start().map(|cleanup| Box::new(cleanup) as Cleanup)
        } else {
            None
        };
        self.effects.push(Effect {
            start: Box::new(move || start().map(|cleanup| Box::new(cleanup) as Cleanup)),
            stop,
        });
    }

    /// Keeps and releases a child with this instance. The child retains its
    /// own lifecycle and can be destroyed independently.
    pub fn keep_child<ChildOptions: 'static, ChildState: 'static, ChildKey: 'static>(
        &mut self,
        child: Rc<RefCell<PrimitiveInstance<ChildOptions, ChildState, ChildKey>>>,
    ) {
        self.when_kept(move || {
            child.borrow_mut().keep();
            let child = child.clone();
            Some(move || child.borrow_mut().release())
        });
    }

    /// Registers a cleanup owned by the instance.
    pub fn on_destroy(&mut self, cleanup: impl FnOnce() + 'static) {
        if self.lifecycle != Lifecycle::Destroyed {
            self.cleanups.push(Box::new(cleanup));
        }
    }

    /// Starts effects after the renderer commits to holding this instance.
    pub fn keep(&mut self) {
        if self.lifecycle != Lifecycle::Released {
            return;
        }
        self.lifecycle = Lifecycle::Kept;
        for effect in &mut self.effects {
            effect.stop = (effect.start)();
        }
    }

    /// Stops external work while retaining state and options for a later keep.
    pub fn release(&mut self) {
        if self.lifecycle != Lifecycle::Kept {
            return;
        }
        self.lifecycle = Lifecycle::Released;
        for effect in &mut self.effects {
            if let Some(stop) = effect.stop.take() {
                stop();
            }
        }
    }

    /// Releases effects and runs instance cleanups once.
    pub fn destroy(&mut self) {
        if self.lifecycle == Lifecycle::Destroyed {
            return;
        }
        self.release();
        self.lifecycle = Lifecycle::Destroyed;
        self.effects.clear();
        struct Restore(bool);
        impl Drop for Restore {
            fn drop(&mut self) {
                DESTROYING.set(self.0);
            }
        }
        let _restore = Restore(DESTROYING.replace(true));
        for cleanup in self.cleanups.drain(..) {
            cleanup();
        }
    }
}

impl<O, S, K> Drop for PrimitiveInstance<O, S, K> {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// A pure part definition. GPUI renderers supply their own styling and event listeners.
pub struct Slot<S, P, V> {
    project: fn(&S, &P) -> V,
    present: fn(&S, &P) -> bool,
    role: Role,
}

impl<S, P, V> Slot<S, P, V> {
    /// Defines a part's accessibility role, presence predicate, and projected state.
    pub fn new(role: Role, present: fn(&S, &P) -> bool, project: fn(&S, &P) -> V) -> Self {
        Self {
            project,
            present,
            role,
        }
    }

    /// Resolves the slot for an individual part. Supply a stable and unique GPUI element ID.
    pub fn part(&self, id: impl Into<ElementId>, state: &S, props: &P) -> Option<Part<V>> {
        (self.present)(state, props).then(|| Part {
            id: id.into(),
            role: self.role,
            state: (self.project)(state, props),
        })
    }

    /// Observes part presence and projected state, including live fields. Hold
    /// the subscription while the native binding uses these props.
    pub fn subscribe<K>(
        &self,
        store: &Store<S, K>,
        props: P,
        update: impl Fn(Option<&V>) + 'static,
    ) -> Subscription
    where
        S: Clone + PartialEq + 'static,
        K: Clone + PartialEq + 'static,
        P: 'static,
        V: Clone + PartialEq + 'static,
    {
        let present = self.present;
        let project = self.project;
        store.select(
            move |state| present(state, &props).then(|| project(state, &props)),
            move |value| update(value.as_ref()),
        )
    }
}

/// One part's native identity, semantics, and projected state for this render.
pub struct Part<V> {
    id: ElementId,
    role: Role,
    state: V,
}

impl<V> Part<V> {
    /// Returns the part's renderer-facing state.
    pub fn state(&self) -> &V {
        &self.state
    }

    /// Returns the part's stable native identifier.
    pub fn id(&self) -> &ElementId {
        &self.id
    }

    /// Creates a native GPUI element with identity, role, and optional keyboard focus.
    pub fn element(&self, focus: Option<&FocusHandle>) -> Stateful<gpui::Div> {
        let element = div().id(self.id.clone()).role(self.role);
        match focus {
            Some(focus) => element.track_focus(focus).tab_stop(true),
            None => element,
        }
    }

    /// Builds a focusable press part with mouse, touch, Enter, Space and
    /// assistive technology activation. Supply the reason appropriate to the part.
    pub fn press_element(
        &self,
        focus: &FocusHandle,
        reason: ChangeReason,
        press: impl Fn(EventDetails<ChangeReason, ClickEvent>, &mut Window, &mut App) + 'static,
    ) -> Stateful<gpui::Div> {
        let press = Rc::new(press);
        self.element(Some(focus))
            .on_click({
                let press = press.clone();
                move |event, window, cx| {
                    let source = match event {
                        ClickEvent::Mouse(_) => ChangeSource::Mouse,
                        ClickEvent::Touch(_) => ChangeSource::Touch,
                        ClickEvent::Keyboard(_) => ChangeSource::Keyboard,
                    };
                    press(
                        EventDetails {
                            reason,
                            event: Some(event.clone()),
                            source,
                        },
                        window,
                        cx,
                    );
                }
            })
            .on_a11y_action(Action::Click, move |_, window, cx| {
                press(
                    EventDetails {
                        reason,
                        event: None,
                        source: ChangeSource::Virtual,
                    },
                    window,
                    cx,
                );
            })
    }
}

/// A stable imperative handle for the currently attached GPUI view.
pub struct Controller<T>(Rc<RefCell<ControllerState<T>>>);

struct ControllerState<T> {
    current: Option<WeakEntity<T>>,
    observation: Option<(gpui::Subscription, gpui::Subscription)>,
    listeners: Listeners<()>,
}

impl<T> Clone for Controller<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Controller<T> {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(ControllerState {
            current: None,
            observation: None,
            listeners: Listeners::default(),
        })))
    }
}

impl<T: 'static> Controller<T> {
    /// Whether a live GPUI view currently receives calls.
    pub fn is_attached(&self) -> bool {
        self.entity().is_some()
    }

    fn entity(&self) -> Option<Entity<T>> {
        self.0.borrow().current.as_ref()?.upgrade()
    }

    /// Attaches a rendered view. A later attachment replaces it.
    pub fn attach(&self, entity: &Entity<T>, cx: &mut App) {
        if self.entity().as_ref() == Some(entity) {
            return;
        }
        let weak = Rc::downgrade(&self.0);
        let updated = cx.observe(entity, move |entity, _| {
            let Some(state) = weak.upgrade() else { return };
            let state = state.borrow();
            if state.current.as_ref() == Some(&entity.downgrade()) {
                let listeners = state.listeners.snapshot();
                drop(state);
                listeners(&());
            }
        });
        let weak = Rc::downgrade(&self.0);
        let attached = entity.downgrade();
        let released = cx.observe_release(entity, move |_, _| {
            let Some(state) = weak.upgrade() else { return };
            let was_current = state.borrow().current.as_ref() == Some(&attached);
            if was_current {
                Controller(state).replace(None, None);
            }
        });
        self.replace(Some(entity.downgrade()), Some((updated, released)));
    }

    /// Detaches the specified view if it still owns this controller.
    pub fn detach(&self, entity: &Entity<T>) {
        if self.entity().as_ref() == Some(entity) {
            self.replace(None, None);
        }
    }

    fn replace(
        &self,
        current: Option<WeakEntity<T>>,
        observation: Option<(gpui::Subscription, gpui::Subscription)>,
    ) {
        let mut state = self.0.borrow_mut();
        state.current = current;
        state.observation = observation;
        let listeners = state.listeners.snapshot();
        drop(state);
        listeners(&());
    }

    /// Calls a read method on the current view, if any.
    pub fn read<R>(&self, cx: &App, method: impl FnOnce(&T) -> R) -> Option<R> {
        Some(method(self.entity()?.read(cx)))
    }

    /// Calls an action on the current view, if any.
    pub fn update<R>(
        &self,
        cx: &mut App,
        method: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Option<R> {
        Some(self.entity()?.update(cx, method))
    }

    /// Listens across attachments, including attach, detach, and view notifications.
    pub fn subscribe(&self, listener: impl Fn() + 'static) -> Subscription {
        self.0
            .borrow_mut()
            .listeners
            .subscribe(move |()| listener())
    }
}
