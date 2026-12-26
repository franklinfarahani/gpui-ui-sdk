//! Upstream `foundation/kernel/keep.ts`. Call `keep(&instance)` after committing its mount.
//! The GPUI adapter defers external work until it attaches a view.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    rc::Rc,
};

use super::{Primitive, PrimitiveInstance};

type Stop = Box<dyn FnOnce()>;
type Start = Box<dyn FnMut() -> Option<Stop>>;

#[derive(Default)]
pub(super) struct CleanupFailures(Option<Box<dyn Any + Send>>);

impl CleanupFailures {
    pub(super) fn run<T>(&mut self, callback: impl FnOnce() -> T) -> Option<T> {
        match catch_unwind(AssertUnwindSafe(callback)) {
            Ok(value) => Some(value),
            Err(panic) => {
                if self.0.is_none() {
                    self.0 = Some(panic);
                }
                None
            }
        }
    }

    pub(super) fn finish(self) {
        if let Some(panic) = self.0
            && !std::thread::panicking()
        {
            resume_unwind(panic);
        }
    }
}

// An attachment is visible before its observers run. If one panics, the
// lifecycle won't receive the stop, so undo the attachment here instead.
pub(super) fn attach<C: FnOnce()>(start: impl FnOnce(), stop: C) -> Option<C> {
    let mut failures = CleanupFailures::default();
    if failures.run(start).is_some() {
        return Some(stop);
    }
    failures.run(stop);
    failures.finish();
    None
}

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

    pub(super) fn active(&self) -> bool {
        self.phase.get() == Phase::Kept && self.next.get() != 0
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
        let mut failures = CleanupFailures::default();
        while self.phase.get() == Phase::Kept && self.next.get() < starts.len() {
            let index = self.next.get();
            self.next.set(index + 1);
            if let Some(stop) = failures.run(|| starts[index]()).flatten() {
                // Release resets the cursor, even if a new keep was requested.
                if self.next.get() == 0 {
                    let _ = failures.run(stop);
                } else {
                    self.stops.borrow_mut().push(stop);
                }
            }
            starts.append(&mut self.starts.borrow_mut());
        }
        if self.destroyed() {
            for start in starts {
                let _ = failures.run(|| drop(start));
            }
        } else {
            self.starts.replace(starts);
        }
        self.running.set(false);
        failures.finish();
    }

    pub(super) fn release(&self) {
        if self.phase.get() == Phase::Kept {
            self.phase.set(Phase::Released);
            let mut failures = CleanupFailures::default();
            self.stop(&mut failures);
            failures.finish();
        }
    }

    pub(super) fn destroy(&self, failures: &mut CleanupFailures) {
        self.phase.set(Phase::Destroyed);
        self.stop(failures);
        for start in self.starts.take() {
            let _ = failures.run(|| drop(start));
        }
    }

    fn stop(&self, failures: &mut CleanupFailures) {
        self.next.set(0);
        // A stop may request a new keep. Finish detaching the previous
        // generation before any effect can attach to the same instance again.
        let running = self.running.replace(true);
        for stop in self.stops.take() {
            let _ = failures.run(stop);
        }
        self.running.set(running);
        if !running && self.phase.get() == Phase::Kept {
            failures.run(|| self.start_pending());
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
            let held = child.clone();
            attach(|| keep(&child), move || release(&held)).map(|stop| Box::new(stop) as Stop)
        }));
    } else if !DEFER.get() {
        keep(&instance);
    }
    instance
}
