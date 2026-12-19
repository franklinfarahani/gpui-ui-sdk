use std::{any::Any, cell::RefCell, rc::Rc};

/// What the elements around a part provide to it, such as its root.
///
/// Upstream's renderers have a component context. GPUI has none, so a part's
/// element makes its scope current while GPUI works on what is inside it.
#[derive(Debug, Clone, Default)]
pub struct Scope(Option<Rc<Provided>>);

#[derive(Debug)]
struct Provided {
    value: Rc<dyn Any>,
    outer: Scope,
}

thread_local! {
    static CURRENT: RefCell<Scope> = RefCell::default();
}

impl Scope {
    /// The scope around the element that is laying out, prepainting or painting now.
    pub fn current() -> Self {
        CURRENT.with_borrow(Self::clone)
    }

    /// This scope with one more value in it. The nearest value of a type wins.
    #[must_use]
    pub fn with<T: 'static>(self, value: Rc<T>) -> Self {
        Self(Some(Rc::new(Provided { value, outer: self })))
    }

    /// The nearest value of a type.
    #[must_use]
    pub fn find<T: 'static>(&self) -> Option<Rc<T>> {
        self.find_where(|_: &T| true)
    }

    /// The nearest value of a type that `accept` takes.
    pub fn find_where<T: 'static>(&self, accept: impl Fn(&T) -> bool) -> Option<Rc<T>> {
        let mut scope = self;
        while let Some(provided) = &scope.0 {
            if let Ok(value) = provided.value.clone().downcast::<T>()
                && accept(&value)
            {
                return Some(value);
            }
            scope = &provided.outer;
        }
        None
    }

    /// Runs `run` with this scope current.
    pub fn enter<R>(&self, run: impl FnOnce() -> R) -> R {
        struct Restore(Scope);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.replace(std::mem::take(&mut self.0));
            }
        }
        let _restore = Restore(CURRENT.replace(self.clone()));
        run()
    }
}
