//! Upstream `foundation/kernel/keep.ts`. Call `keep(&instance)` after committing its mount.
//! The GPUI adapter defers external work until it attaches a view.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::{Primitive, PrimitiveInstance};

type Stop = Box<dyn FnOnce()>;
type Start = Box<dyn FnMut() -> Option<Stop>>;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Released,
    Kept,
    Destroyed,
}

#[derive(Default)]
pub(super) struct Lifecycle {
    phase: Cell<Phase>,
    starts: RefCell<Vec<Start>>,
    stops: RefCell<Vec<Stop>>,
    next: Cell<usize>,
    running: Cell<bool>,
}

impl Lifecycle {
    pub(super) fn destroyed(&self) -> bool {
        self.phase.get() == Phase::Destroyed
    }

    pub(super) fn add(&self, start: Start) {
        if !self.destroyed() {
            self.starts.borrow_mut().push(start);
            self.start_pending();
        }
    }

    pub(super) fn keep(&self) {
        if self.phase.get() == Phase::Released {
            self.phase.set(Phase::Kept);
            self.start_pending();
        }
    }

    // A start may register work or release its own instance. Keep completed
    // stops accessible during the callback and check for cancellation on return.
    fn start_pending(&self) {
        if self.phase.get() != Phase::Kept || self.running.replace(true) {
            return;
        }
        let mut starts = self.starts.take();
        while self.phase.get() == Phase::Kept && self.next.get() < starts.len() {
            let index = self.next.get();
            self.next.set(index + 1);
            if let Some(stop) = starts[index]() {
                // Release resets the cursor, even if a new keep was requested.
                if self.next.get() == 0 {
                    stop();
                } else {
                    self.stops.borrow_mut().push(stop);
                }
            }
            starts.append(&mut self.starts.borrow_mut());
        }
        if !self.destroyed() {
            self.starts.replace(starts);
        }
        self.running.set(false);
    }

    pub(super) fn release(&self) {
        if self.phase.get() == Phase::Kept {
            self.phase.set(Phase::Released);
            self.stop();
        }
    }

    pub(super) fn destroy(&self) {
        self.phase.set(Phase::Destroyed);
        self.stop();
        self.starts.take();
    }

    fn stop(&self) {
        self.next.set(0);
        for stop in self.stops.take() {
            stop();
        }
    }
}

thread_local! {
    static DEFER: Cell<bool> = const { Cell::new(false) };
    static MAKING: RefCell<Option<Rc<Lifecycle>>> = const { RefCell::new(None) };
}

/// Starts the effects that wait for the renderer to keep the instance.
/// Repeated calls leave its effects running.
pub fn keep<P: Primitive>(instance: &PrimitiveInstance<P>) {
    instance.keep();
}

/// Stops effects while retaining state for a later keep.
pub fn release<P: Primitive>(instance: &PrimitiveInstance<P>) {
    instance.release();
}

/// Constructs instances whose external effects wait for the renderer to keep them.
pub fn unwatched<T>(make: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            DEFER.set(self.0);
        }
    }

    let _restore = Restore(DEFER.replace(true));
    make()
}

pub(super) fn in_scope<T>(lifecycle: &Rc<Lifecycle>, make: impl FnOnce() -> T) -> T {
    struct Restore(Option<Rc<Lifecycle>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            MAKING.replace(self.0.take());
        }
    }

    let _restore = Restore(MAKING.replace(Some(lifecycle.clone())));
    make()
}

pub(super) fn with_lifecycle<P: Primitive>(
    make: impl FnOnce(Rc<Lifecycle>) -> Rc<PrimitiveInstance<P>>,
) -> Rc<PrimitiveInstance<P>> {
    let lifecycle = Rc::new(Lifecycle::default());
    let instance = in_scope(&lifecycle, || make(lifecycle.clone()));
    if let Some(parent) = MAKING.with_borrow(Clone::clone) {
        let child = instance.clone();
        parent.add(Box::new(move || {
            keep(&child);
            let child = child.clone();
            Some(Box::new(move || release(&child)))
        }));
    } else if !DEFER.get() {
        keep(&instance);
    }
    instance
}
