use super::{Instance, Primitive, Subscription, store::Listeners};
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
    current: Weak<Instance<P>>,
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
            heard: None,
            listeners: Listeners::default(),
        })))
    }
}

impl<P: Primitive> Controller<P> {
    /// Makes a controller that nothing is attached to yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The instance that receives calls now.
    #[must_use]
    pub fn instance(&self) -> Option<Rc<Instance<P>>> {
        self.0.borrow().current.upgrade()
    }

    /// Whether an instance receives calls now.
    #[must_use]
    pub fn is_attached(&self) -> bool {
        self.instance().is_some()
    }

    /// Attaches an instance. A later attachment replaces it.
    pub fn attach(&self, instance: &Rc<Instance<P>>) {
        if self
            .instance()
            .is_some_and(|current| Rc::ptr_eq(&current, instance))
        {
            return;
        }
        let weak = Rc::downgrade(&self.0);
        let heard = instance.store().subscribe(move |_| {
            if let Some(attached) = weak.upgrade() {
                Self::announce(&attached);
            }
        });
        self.replace(Rc::downgrade(instance), Some(heard));
    }

    /// Detaches the instance if it still owns this controller.
    pub fn detach(&self, instance: &Instance<P>) {
        if std::ptr::eq(self.0.borrow().current.as_ptr(), instance) {
            self.replace(Weak::new(), None);
        }
    }

    fn replace(&self, current: Weak<Instance<P>>, heard: Option<Subscription>) {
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
