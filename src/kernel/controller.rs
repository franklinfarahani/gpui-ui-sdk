//! Upstream `foundation/kernel/controller.ts`.
//!
//! Use `create_controller::<MyApi>()` and pass the returned handle to the root.
//! Rust forwards through typed component methods and uses weak references to
//! follow an instance without extending its lifetime.

use super::{Primitive, PrimitiveInstance, Subscription, store::Listeners};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// A handle made outside any component and passed as its `controller` option.
/// Calls go to the instance it is attached to, and do nothing without one.
#[derive(Debug)]
pub struct Controller<P: Primitive>(Rc<RefCell<Attached<P>>>);

#[derive(Debug)]
struct Attached<P: Primitive> {
    current: Weak<PrimitiveInstance<P>>,
    // Only actions before the very first attachment warn, once per action.
    before_attach: Option<Vec<&'static str>>,
    heard: Option<Subscription>,
    listeners: Listeners<()>,
}

impl<P: Primitive> Clone for Controller<P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<P: Primitive> PartialEq for Controller<P> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<P: Primitive> Default for Controller<P> {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(Attached {
            current: Weak::new(),
            before_attach: Some(Vec::new()),
            heard: None,
            listeners: Listeners::default(),
        })))
    }
}

/// Creates a controller that can later be attached to a primitive instance.
///
/// Calls made through a controller can resolve its current target with
/// [`Controller::instance`], including after an instance is replaced.
#[must_use]
#[doc(alias = "createController")]
pub fn create_controller<P: Primitive>() -> Controller<P> {
    Controller::default()
}

impl<P: Primitive> Controller<P> {
    /// The instance that receives calls now. Custom Rust controllers forward
    /// their typed API through this handle because Rust has no method proxy.
    /// Attachment is managed by the primitive's controller option.
    ///
    /// ```compile_fail
    /// use gpui_ui_sdk::{kernel::create_controller, tabs::TabsApi};
    /// let controller = create_controller::<TabsApi>();
    /// let _ = controller.is_attached();
    /// ```
    #[must_use]
    pub fn instance(&self) -> Option<Rc<PrimitiveInstance<P>>> {
        self.0.borrow().current.upgrade()
    }

    pub(crate) fn for_action(&self, name: &'static str) -> Option<Rc<PrimitiveInstance<P>>> {
        if cfg!(debug_assertions)
            && let Some(warned) = &mut self.0.borrow_mut().before_attach
            && !warned.contains(&name)
        {
            warned.push(name);
            super::warn(
                format_args!("{name}() was called before its component attached and did nothing."),
                None,
            );
        }
        self.instance()
    }

    /// Whether an instance receives calls now.
    #[must_use]
    pub(crate) fn is_attached(&self) -> bool {
        self.instance().is_some()
    }

    /// Attaches an instance. A later attachment replaces it.
    pub(super) fn attach(&self, instance: &Rc<PrimitiveInstance<P>>) {
        if self
            .instance()
            .is_some_and(|current| Rc::ptr_eq(&current, instance))
        {
            return;
        }
        self.0.borrow_mut().before_attach = None;
        let weak = Rc::downgrade(&self.0);
        let target = Rc::downgrade(instance);
        let heard = instance.store().subscribe({
            let target = target.clone();
            move |_| {
                if let Some(attached) = weak.upgrade() {
                    let is_current = Weak::ptr_eq(&attached.borrow().current, &target);
                    if is_current {
                        Self::announce(&attached);
                    }
                }
            }
        });
        self.replace(target, Some(heard));
    }

    /// Detaches the instance if it still owns this controller.
    #[cfg(test)]
    pub(super) fn detach(&self, instance: &PrimitiveInstance<P>) {
        self.detach_ptr(std::ptr::from_ref(instance));
    }

    fn detach_ptr(&self, instance: *const PrimitiveInstance<P>) {
        if std::ptr::eq(self.0.borrow().current.as_ptr(), instance) {
            self.replace(Weak::new(), None);
        }
    }

    fn replace(&self, current: Weak<PrimitiveInstance<P>>, heard: Option<Subscription>) {
        let previous = {
            let mut attached = self.0.borrow_mut();
            attached.current = current;
            std::mem::replace(&mut attached.heard, heard)
        };
        drop(previous);
        Self::announce(&self.0);
    }

    fn announce(attached: &RefCell<Attached<P>>) {
        let listeners = attached.borrow().listeners.snapshot();
        listeners(&());
    }

    /// Listens across attachments: attaching, detaching and every state change.
    pub fn subscribe(&self, listener: impl Fn() + 'static) -> Subscription {
        self.0
            .borrow_mut()
            .listeners
            .subscribe(move |()| listener())
    }
}

/// Tracks the controller option for the lifetime of a kept instance.
pub(crate) fn connect_controller<P: Primitive>(
    instance: &Rc<PrimitiveInstance<P>>,
    controller: fn(&P::Options) -> Option<Controller<P>>,
) {
    let context = instance.context();
    let current = Rc::new(RefCell::new(controller(&context.options())));
    let kept = Rc::new(std::cell::Cell::new(false));
    let target = Rc::downgrade(instance);
    context.when_kept({
        let current = current.clone();
        let kept = kept.clone();
        let target = target.clone();
        move || {
            kept.set(true);
            let controller = current.borrow().clone();
            let (current, kept, target) = (current.clone(), kept.clone(), target.clone());
            let instance = target.upgrade();
            super::keep::attach(
                || {
                    if let (Some(controller), Some(instance)) = (controller, instance) {
                        controller.attach(&instance);
                    }
                },
                move || {
                    kept.set(false);
                    let controller = current.borrow().clone();
                    if let Some(controller) = controller {
                        controller.detach_ptr(target.as_ptr());
                    }
                },
            )
        }
    });
    context.on_options(move |options, _| {
        let next = controller(options);
        if *current.borrow() == next {
            return None;
        }

        let previous = current.replace(next.clone());
        if let Some(previous) = previous {
            previous.detach_ptr(target.as_ptr());
        }
        if kept.get()
            && *current.borrow() == next
            && let (Some(next), Some(instance)) = (next, target.upgrade())
        {
            next.attach(&instance);
        }
        None
    });
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
mod tests;
