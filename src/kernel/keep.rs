//! Upstream `foundation/kernel/keep.ts`. Call `keep(&instance)` after committing its mount.
//! The GPUI adapter defers external work until it attaches a view.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::{Primitive, PrimitiveContext, PrimitiveInstance};

type Stop = Box<dyn FnOnce()>;
type Start = Box<dyn FnMut() -> Option<Stop>>;
type Register = Rc<dyn Fn(Start)>;

thread_local! {
    static DEFER: Cell<bool> = const { Cell::new(false) };
    static SETUP: RefCell<Option<Register>> = const { RefCell::new(None) };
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

pub(super) fn in_setup<P: Primitive, T>(
    context: &PrimitiveContext<P>,
    setup: impl FnOnce() -> T,
) -> T {
    struct Restore(Option<Register>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SETUP.replace(self.0.take());
        }
    }

    let context = context.clone();
    let _restore = Restore(SETUP.replace(Some(Rc::new(move |start| {
        context.when_kept(start);
    }))));
    setup()
}

pub(super) fn register_child<P: Primitive>(instance: &Rc<PrimitiveInstance<P>>) {
    if let Some(register) = SETUP.with_borrow(Clone::clone) {
        let instance = instance.clone();
        register(Box::new(move || {
            keep(&instance);
            let instance = instance.clone();
            Some(Box::new(move || release(&instance)))
        }));
    } else if !DEFER.get() {
        keep(instance);
    }
}
