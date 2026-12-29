//! Upstream `foundation/kernel/part.ts`. For example, `attrs(&part)` reads current props.
//! A GPUI handle stands in for the persistent DOM element. Dropping a subscription unbinds it.

use super::*;

/// A typed reference to one slot and key, shared across renders through its handle.
#[derive(Debug)]
pub struct Part<P: Primitive, Props, V> {
    preview: bool,
    definition: Rc<SlotDefinition<P, Props, V>>,
    context: PartContext<P, Props>,
}

impl<P: Primitive> PrimitiveInstance<P> {
    // A feature replaces the entry of the same name on this instance.
    pub(crate) fn resolve_slot<Props: 'static, V: 'static>(
        &self,
        slot: SlotName,
    ) -> Option<Rc<SlotDefinition<P, Props, V>>> {
        let features = self.features.borrow();
        let slots = features
            .iter()
            .rev()
            .find(|feature| feature.slots.contains(slot))
            .map_or(self.slots.as_ref(), |feature| &feature.slots);
        slots.get(slot)
    }

    /// Resolves a slot and commits its props. The explicit id takes precedence over a value key.
    /// Returns `None` for an unknown slot, mismatched type or missing enclosing part.
    pub fn part<Props: 'static, V: 'static>(
        self: &Rc<Self>,
        slot: SlotName,
        base: BaseSlotProps,
        props: Rc<Props>,
        cx: &mut App,
    ) -> Option<Part<P, Props, V>> {
        let Some(definition) = self.resolve_slot::<Props, V>(slot) else {
            if !self.slots.contains(slot)
                && !self
                    .features
                    .borrow()
                    .iter()
                    .any(|f| f.slots.contains(slot))
            {
                super::super::dev::warn_missing(&self.slots, slot, self.id());
            }
            return None;
        };
        let around = Scope::current();
        if !(definition.requires_scope)(self, &around) {
            return None;
        }
        let key = base.id.unwrap_or_else(|| (definition.key)(&props));
        let handle = self.context().parts().ensure(slot, &key, cx);
        commit(&handle, props.clone());
        Some(Part {
            preview: false,
            definition,
            context: PartContext {
                instance: self.clone(),
                handle,
                props,
                around,
            },
        })
    }
}

impl<P: Primitive, Props: 'static, V: 'static> Part<P, Props, V> {
    fn definition(&self) -> Rc<SlotDefinition<P, Props, V>> {
        self.context
            .instance
            .resolve_slot(self.slot())
            .unwrap_or_else(|| self.definition.clone())
    }

    /// The declared slot name.
    #[must_use]
    pub fn slot(&self) -> SlotName {
        self.definition.name
    }
    /// Key of the shared part record.
    #[must_use]
    pub fn key(&self) -> &SharedString {
        self.context.handle.key()
    }
    /// Id of the owning primitive.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.instance.id()
    }
    /// Already built API, absent while the primitive sleeps.
    #[must_use]
    pub fn api(&self) -> Option<&P> {
        self.context.instance.awake()
    }
    /// State shared with the owning primitive.
    #[must_use]
    pub fn store(&self) -> &Store<P::State, P::Key> {
        self.context.instance.store()
    }
    /// Last committed props.
    #[must_use]
    pub fn props(&self) -> Rc<Props> {
        self.context
            .handle
            .props()
            .unwrap_or_else(|| self.context.props.clone())
    }
    /// The bound element, if it is still connected.
    #[must_use]
    pub fn el(&self) -> Option<Rc<PartHandle>> {
        self.context
            .instance
            .context()
            .element(self.slot(), Some(self.key()))
            .filter(|handle| Rc::ptr_eq(handle, &self.context.handle))
    }
    /// Reads an alternate set of props without committing them.
    pub fn with_props<R>(&self, props: Rc<Props>, read: impl FnOnce(&Self) -> R) -> R {
        let mut context = self.context.clone();
        context.props = props;
        let view = Self {
            definition: self.definition.clone(),
            context,
            preview: true,
        };
        read(&view)
    }
    fn current(&self) -> PartContext<P, Props> {
        let mut context = self.context.clone();
        if !self.preview {
            context.props = self.props();
        }
        context
    }

    fn register(&self) -> Subscription {
        let instance = Rc::downgrade(&self.context.instance);
        let slot = self.slot();
        let handle = self.context.handle.clone();
        let parts = self.context.instance.context().parts();
        let key = (slot, handle.key.clone());
        if let std::collections::hash_map::Entry::Vacant(entry) =
            parts.elements.borrow_mut().entry(key.clone())
        {
            parts.retired.borrow_mut().remove(&key);
            entry.insert(handle.clone());
            handle
                .order
                .set(parts.joined.replace(parts.joined.get() + 1));
        }
        handle.registrations.set(handle.registrations.get() + 1);
        Subscription::new(move || {
            handle.registrations.set(handle.registrations.get() - 1);
            if handle.registrations.get() == 0
                && !handle.is_leased()
                && handle.frame.get().is_none()
                && let Some(instance) = instance.upgrade()
            {
                let mut elements = instance.context().parts().elements.borrow_mut();
                if elements
                    .get(&key)
                    .is_some_and(|current| Rc::ptr_eq(current, &handle))
                {
                    elements.remove(&key);
                    let mut retired = instance.context().parts().retired.borrow_mut();
                    retired.retain(|_, handle| handle.strong_count() > 0);
                    retired.insert(key, Rc::downgrade(&handle));
                }
            }
        })
    }
}

/// Reads the slot's accessibility attributes with current state and props.
#[must_use]
pub fn attrs<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> Attrs {
    part.definition()
        .read_attrs(&part.store().get(), &part.current())
}

/// Reads a part's attributes for a test or renderer.
#[must_use]
#[doc(alias = "partAttrs")]
pub fn part_attrs<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> Attrs {
    attrs(part)
}

/// Projects the current public slot state.
#[must_use]
#[doc(alias = "partState")]
pub fn part_state<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> V {
    part.definition().state(&part.current())
}

/// Whether this part renders now.
#[must_use]
pub fn present<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> bool {
    part.definition()
        .present
        .is_none_or(|read| read(&part.store().get(), &part.current()))
}

/// Reads a part's visibility for a test or renderer.
#[must_use]
#[doc(alias = "partPresent")]
pub fn part_present<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> bool {
    present(part)
}

/// Whether this slot has a presence condition.
#[must_use]
pub fn conditional<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> bool {
    part.definition().present.is_some()
}

/// Returns an activation with the props visible at the time of this read.
#[must_use]
pub fn press<P: Primitive, Props: 'static, V: 'static>(
    part: &Part<P, Props, V>,
) -> Option<impl Fn(&mut Window, &mut App) + use<P, Props, V>> {
    let handler = part.definition().press?;
    let context = part.current();
    Some(move |window: &mut Window, cx: &mut App| {
        context.instance.api();
        handler(
            &context,
            Press {
                event: None,
                source: ChangeSource::Programmatic,
            },
            window,
            cx,
        );
    })
}

/// Subscribes after component listeners and retains the part until unsubscribe.
pub fn subscribe<P: Primitive, Props: 'static, V: 'static>(
    part: &Part<P, Props, V>,
    listener: impl Fn(&StoreUpdate<P::State, P::Key>) + 'static,
) -> Subscription {
    let lease = part.register();
    let definition = part.definition();
    let listener = Rc::new(listener);
    let skip = definition.selects.iter().map(|s| s.key.clone()).collect();
    let context = part.current();
    let narrowed: Vec<_> = definition
        .selects
        .iter()
        .filter_map(|s| s.join(&context, listener.clone()))
        .collect();
    let heard = part
        .store()
        .subscribe_skipping(skip, move |event| listener(event));
    Subscription::new(move || drop((lease, heard, narrowed)))
}

/// Starts a slot's standalone connection, if supplied.
#[must_use]
pub fn connect<P: Primitive, Props: 'static, V: 'static>(
    part: &Part<P, Props, V>,
) -> Option<Subscription> {
    part.definition()
        .connect
        .map(|run| run(&part.context.handle))
}

/// Binds a persistent GPUI handle. An older cleanup cannot detach a newer binding.
pub fn bind<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> Subscription {
    let lease = part.register();
    let binding = Rc::new(());
    part.context.handle.binding.replace(Rc::downgrade(&binding));
    let definition = part.definition();
    let hooks = definition.start_binding(&part.current());
    let tracking = definition.track_connections.map(|sync| {
        let owner = Rc::downgrade(&part.context.instance);
        let update = move || {
            if let Some(instance) = owner.upgrade()
                && let Some(api) = instance.awake()
            {
                sync(api);
            }
        };
        let pending = part.context.instance.when_awake(update.clone());
        Subscription::new(move || {
            drop(pending);
            update();
        })
    });
    // Keep the connection visible while hooks run. If they rebind, the handle
    // already points to the new token when this token is dropped.
    // Connection observers must see the resulting set after detachment.
    Subscription::new(move || drop((hooks, binding, lease, tracking)))
}

impl<P: Primitive, Props: 'static, V: 'static> SlotDefinition<P, Props, V> {
    pub(crate) fn start_binding(&self, context: &PartContext<P, Props>) -> Subscription {
        let early = self.asleep.and_then(|run| run(context));
        let Some(run) = self.bind else {
            return early.unwrap_or_else(|| Subscription::new(|| {}));
        };
        let cleanup = Rc::new(RefCell::new(None));
        let pending = {
            let active = Rc::downgrade(&cleanup);
            let instance = Rc::downgrade(&context.instance);
            let handle = context.handle.clone();
            let around = context.around.clone();
            context.instance.when_awake(move || {
                if let (Some(active), Some(instance), Some(props)) =
                    (active.upgrade(), instance.upgrade(), handle.props())
                {
                    active.replace(run(&PartContext {
                        instance,
                        handle: handle.clone(),
                        props,
                        around: around.clone(),
                    }));
                }
            })
        };
        Subscription::new(move || drop((pending, early, cleanup)))
    }
}

/// Collects the same native event and activation handlers used by the GPUI adapter.
/// Apply them to a stateful element. Events read the latest committed props.
pub fn handlers<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> Handlers {
    let definition = part.definition();
    let context = part.current();
    let mut handlers = definition.handlers(&context);
    if handlers.role.is_none() && handlers.click.is_some() {
        handlers.role = definition.read_attrs(&part.store().get(), &context).role;
    }
    handlers
}

/// A mount callback for a persistent handle. Repeating the same state does nothing.
pub fn r#ref<P: Primitive, Props: 'static, V: 'static>(
    part: &Part<P, Props, V>,
) -> impl FnMut(bool) + '_ {
    let mut binding = None;
    move |connected| {
        if connected != binding.is_some() {
            binding = connected.then(|| bind(part));
        }
    }
}

/// Registers one native event listener, for example with `Interactivity::on_key_down`.
/// GPUI retains the registration for this frame. Dropping the guard removes the callback.
pub fn on<E: 'static>(
    target: &mut Interactivity,
    attach: impl FnOnce(&mut Interactivity, Box<dyn Fn(&E, &mut Window, &mut App)>),
    listener: impl Fn(&E, &mut Window, &mut App) + 'static,
) -> Subscription {
    let listener = Rc::new(listener);
    let active = Rc::downgrade(&listener);
    attach(
        target,
        Box::new(move |event, window, cx| {
            if let Some(listener) = active.upgrade() {
                listener(event, window, cx);
            }
        }),
    );
    Subscription::new(move || drop(listener))
}

/// Stable subscription identity for the current slot and props.
/// Prefix each selected string with its length so separators in values stay unambiguous.
#[must_use]
#[doc(alias = "selectedKeys")]
pub fn selected_keys<P: Primitive, Props: 'static, V: 'static>(part: &Part<P, Props, V>) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let context = part.current();
    for read in &part.definition().selects {
        let values = (read.values)(&context);
        if !out.is_empty() {
            out.push('|');
        }
        write!(out, "{}={}:", read.name, values.len()).unwrap();
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            write!(out, "s{}:{value}", value.encode_utf16().count()).unwrap();
        }
    }
    out
}

/// Names read from the renderer's delivered state, including key membership.
#[must_use]
pub fn followed<'a, P: Primitive, Props: 'static, V: 'static>(
    part: &Part<P, Props, V>,
    synced: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut names = vec![String::from("#keys")];
    let definition = part.definition();
    let context = part.current();
    for key in synced {
        if let Some(read) = definition
            .selects
            .iter()
            .find(|read| read.name == key && !read.custom())
        {
            names.extend(
                (read.values)(&context)
                    .iter()
                    .map(|value| format!("{key}:{value}")),
            );
        } else {
            names.push(key.to_owned());
        }
    }
    names
}
