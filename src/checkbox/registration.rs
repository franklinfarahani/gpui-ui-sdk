// A native binding outlives individual renders, even when its value is
// replaced by another checkbox. Only a new registration can reclaim it.
use super::*;

#[derive(Debug)]
pub(super) struct Registration {
    owner: Weak<Children>,
    child: Weak<PrimitiveInstance<CheckboxApi>>,
    current: Cell<bool>,
}

impl Registration {
    fn leave(&self) {
        if self.current.replace(false)
            && let Some(owner) = self.owner.upgrade()
        {
            owner.refresh();
        }
    }

    pub(super) fn sync(self: &Rc<Self>, previous: &CheckboxOptions, options: &CheckboxOptions) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if options.parent
            || previous.group.as_ref().is_some_and(|old| {
                !options
                    .group
                    .as_ref()
                    .is_some_and(|next| Rc::ptr_eq(old, next))
            })
        {
            self.leave();
        } else if previous.value() != options.value() {
            owner.claim(self, &options.value());
        } else if previous.disabled != options.disabled
            || previous.field.disabled != options.field.disabled
        {
            owner.refresh();
        }
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.leave();
    }
}

#[derive(Debug)]
pub(super) struct Children {
    context: PrimitiveContext<CheckboxGroupApi>,
    members: Members<Registration>,
    pending: Cell<bool>,
    #[cfg(debug_assertions)]
    collisions: RefCell<Vec<(Weak<Registration>, SharedString)>>,
}

impl Children {
    pub(super) fn new(context: &PrimitiveContext<CheckboxGroupApi>) -> Rc<Self> {
        Rc::new(Self {
            context: context.clone(),
            members: Members::default(),
            pending: Cell::default(),
            #[cfg(debug_assertions)]
            collisions: RefCell::default(),
        })
    }

    fn claim(&self, binding: &Rc<Registration>, value: &SharedString) {
        for other in self.members.live() {
            if !Rc::ptr_eq(&other, binding)
                && other.current.get()
                && let Some(child) = other.child.upgrade()
                && child.options().value() == *value
            {
                other.current.set(false);
                #[cfg(debug_assertions)]
                self.collisions
                    .borrow_mut()
                    .push((Rc::downgrade(&other), value.clone()));
            }
        }
        binding.current.set(true);
        self.refresh();
    }

    pub(super) fn bind(
        self: &Rc<Self>,
        child: &Rc<PrimitiveInstance<CheckboxApi>>,
    ) -> Rc<Registration> {
        let binding = Rc::new(Registration {
            owner: Rc::downgrade(self),
            child: Rc::downgrade(child),
            current: Cell::default(),
        });
        let old = child.registration.replace(Some(binding.clone()));
        if let Some(old) = old {
            if old.owner.ptr_eq(&binding.owner) {
                old.current.set(false);
            } else {
                old.leave();
            }
        }
        self.members.join(&binding);
        self.claim(&binding, &child.options().value());
        binding
    }

    pub(super) fn render(
        self: &Rc<Self>,
        child: &Rc<PrimitiveInstance<CheckboxApi>>,
        cx: &mut App,
    ) {
        self.queue(cx);
        let existing = child.registration.borrow().clone();
        if let Some(binding) = existing.filter(|b| b.owner.ptr_eq(&Rc::downgrade(self))) {
            self.members.join(&binding);
        } else {
            self.bind(child);
        }
    }

    // GPUI lays out cached views after their siblings. Like Core's queued
    // refresh, publish one snapshot once all binds and unbinds have run.
    pub(super) fn queue(self: &Rc<Self>, cx: &mut App) {
        if self.pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        let draw = crate::parts::current_draw();
        cx.defer(move |cx| {
            let Some(owner) = weak.upgrade() else { return };
            owner.members.finish_draw_by(draw, |member| {
                Some(member.child.upgrade()?.as_ref().part()?.traversal())
            });
            owner.pending.set(false);
            let before = owner.context.store().renders();
            owner.refresh();
            if before != owner.context.store().renders() {
                owner.context.notify(cx);
            }
        });
    }

    pub(super) fn live(&self) -> Vec<Rc<PrimitiveInstance<CheckboxApi>>> {
        self.members
            .live()
            .into_iter()
            .filter(|member| member.current.get())
            .filter_map(|member| member.child.upgrade())
            .filter(|child| !child.is_destroyed())
            .collect()
    }

    pub(super) fn refresh(&self) {
        if self.pending.get() || self.context.is_destroyed() {
            return;
        }
        // A replacement can bind before GPUI releases the old keyed root.
        // Warn only if both bindings survived this traversal.
        #[cfg(debug_assertions)]
        for (old, value) in self.collisions.take() {
            if crate::kernel::dev::enabled()
                && let Some(previous) = old.upgrade().and_then(|binding| binding.child.upgrade())
                && !previous.is_destroyed()
                && previous.options().value() == value
                && self
                    .live()
                    .iter()
                    .any(|child| child.options().value() == value && !Rc::ptr_eq(child, &previous))
            {
                crate::kernel::dev::warn(
                    format_args!(
                        r#"two checkboxes in a group share the value "{value}". Give each its own `value`."#
                    ),
                    Some(("checkbox-group", Some(self.context.id().as_ref()))),
                );
            }
        }
        let mut children = Vec::new();
        let mut enabled = Vec::new();
        let mut ids = Vec::new();
        for child in self.live() {
            let value = child.options().value();
            if !child.is_disabled() {
                enabled.push(value.clone());
            }
            children.push(value);
            ids.push(child.id().clone());
        }
        let mut patch = GroupPatch::default();
        patch.set("children", |s| &mut s.children, children);
        patch.set("enabled", |s| &mut s.enabled, enabled);
        patch.set("ids", |s| &mut s.ids, SharedString::from(ids.join(" ")));
        self.context.store().set(patch, false);
    }
}

impl CheckboxGroupApi {
    /// Registers a native child. Drop the guard to unregister it. Mounted
    /// checkboxes manage this binding automatically.
    pub fn register(
        &self,
        child: &Rc<PrimitiveInstance<CheckboxApi>>,
    ) -> crate::kernel::Subscription {
        let binding = Rc::downgrade(&self.children.bind(child));
        crate::kernel::Subscription::new(move || {
            if let Some(binding) = binding.upgrade()
                && let Some(child) = binding.child.upgrade()
                && child
                    .registration
                    .borrow()
                    .as_ref()
                    .is_some_and(|current| Rc::ptr_eq(current, &binding))
            {
                child.registration.take();
                binding.leave();
            }
        })
    }
}
