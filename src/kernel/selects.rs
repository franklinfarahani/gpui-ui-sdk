//! Upstream `foundation/kernel/selects.ts`. Use `slot.selects(selects(key, name, values, read))`.
//! Rust uses a typed field accessor. Only the selected field needs a scalar, list or record
//! representation. A custom reader can report moves directly without building a record.

use super::{PartContext, Primitive, StoreUpdate, Subscription, store::Listeners};
use gpui::SharedString;
use serde_json::{Map, Value};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

type Moved<S> = fn(&S, &S, &mut dyn FnMut(&str)) -> bool;

#[derive(Debug)]
pub(super) enum Reader<S> {
    Field(fn(&S) -> Value),
    Custom(Moved<S>),
}

impl<S> Clone for Reader<S> {
    fn clone(&self) -> Self {
        match self {
            Self::Field(read) => Self::Field(*read),
            Self::Custom(moved) => Self::Custom(*moved),
        }
    }
}

impl<S> Reader<S> {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Field(a), Self::Field(b)) => std::ptr::fn_addr_eq(*a, *b),
            (Self::Custom(a), Self::Custom(b)) => std::ptr::fn_addr_eq(*a, *b),
            _ => false,
        }
    }
}

/// The values a slot reads from one field. An empty list skips the field.
#[derive(Debug)]
pub struct Selects<P: Primitive, Props> {
    pub(super) key: P::Key,
    pub(super) name: &'static str,
    pub(super) values: fn(&PartContext<P, Props>) -> Vec<SharedString>,
    reader: Reader<P::State>,
}

/// Selects scalar values, list items or record entry names from a state field.
/// The name is the upstream field name used by the renderer for dependency tracking.
#[must_use]
pub fn selects<P: Primitive, Props>(
    key: P::Key,
    name: &'static str,
    values: fn(&PartContext<P, Props>) -> Vec<SharedString>,
    read: fn(&P::State) -> Value,
) -> Selects<P, Props> {
    Selects {
        key,
        name,
        values,
        reader: Reader::Field(read),
    }
}

impl<P: Primitive, Props> Selects<P, Props> {
    /// Names moves directly for a complex field, such as a grid range.
    /// Returning true wakes all subscribers to this reader.
    #[must_use]
    pub fn reader(
        key: P::Key,
        name: &'static str,
        values: fn(&PartContext<P, Props>) -> Vec<SharedString>,
        moved: Moved<P::State>,
    ) -> Self {
        Self {
            key,
            name,
            values,
            reader: Reader::Custom(moved),
        }
    }

    pub(super) fn custom(&self) -> bool {
        matches!(self.reader, Reader::Custom(_))
    }

    pub(super) fn join(
        &self,
        context: &PartContext<P, Props>,
        listener: Rc<super::Listener<P::State, P::Key>>,
    ) -> Option<Subscription> {
        let mut values = (self.values)(context);
        if values.is_empty() && !self.custom() {
            return None;
        }
        values.sort_unstable();
        values.dedup();
        Some(
            context
                .instance
                .store()
                .narrowed()
                .join(&self.key, &self.reader, values, listener),
        )
    }
}

struct Group<S, K> {
    id: u64,
    reader: Reader<S>,
    by_value: RefCell<HashMap<SharedString, Listeners<StoreUpdate<S, K>>>>,
    all: RefCell<Listeners<StoreUpdate<S, K>>>,
}

struct Field<S, K> {
    key: K,
    next: Cell<u64>,
    readers: RefCell<BTreeMap<u64, Rc<Group<S, K>>>>,
}

type Fields<S, K> = Vec<Rc<Field<S, K>>>;
pub(super) struct Narrowed<S, K>(Rc<RefCell<Fields<S, K>>>);

impl<S, K> Clone for Narrowed<S, K> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<S, K> Default for Narrowed<S, K> {
    fn default() -> Self {
        Self(Rc::default())
    }
}
impl<S, K> std::fmt::Debug for Narrowed<S, K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Narrowed")
            .field("fields", &self.0.borrow().len())
            .finish()
    }
}

impl<S: 'static, K: Clone + PartialEq + 'static> Narrowed<S, K> {
    pub(super) fn join(
        self,
        key: &K,
        reader: &Reader<S>,
        values: Vec<SharedString>,
        listener: Rc<super::Listener<S, K>>,
    ) -> Subscription {
        let field = self.field(key);
        let group = field.group(reader);
        let mut guards = Vec::new();
        for value in &values {
            let listener = listener.clone();
            guards.push(
                group
                    .by_value
                    .borrow_mut()
                    .entry(value.clone())
                    .or_default()
                    .subscribe(move |event| listener(event)),
            );
        }
        if matches!(reader, Reader::Custom(_)) {
            guards.push(
                group
                    .all
                    .borrow_mut()
                    .subscribe(move |event| listener(event)),
            );
        }
        Subscription::new(move || {
            drop(guards);
            let mut map = group.by_value.borrow_mut();
            for value in values {
                if map.get(&value).is_some_and(Listeners::is_empty) {
                    map.remove(&value);
                }
            }
            if map.is_empty() && group.all.borrow().is_empty() {
                field.readers.borrow_mut().remove(&group.id);
                if field.readers.borrow().is_empty() {
                    self.0
                        .borrow_mut()
                        .retain(|other| !Rc::ptr_eq(other, &field));
                }
            }
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.borrow().is_empty()
    }

    fn field(&self, key: &K) -> Rc<Field<S, K>> {
        let mut fields = self.0.borrow_mut();
        if let Some(field) = fields.iter().find(|field| field.key == *key) {
            return field.clone();
        }
        let field = Rc::new(Field {
            key: key.clone(),
            next: Cell::default(),
            readers: RefCell::default(),
        });
        fields.push(field.clone());
        field
    }

    pub(super) fn notify(&self, update: &StoreUpdate<S, K>, current: &S) {
        for key in &update.changed {
            // An earlier field can mount or replace a later field's readers.
            let field = self
                .0
                .borrow()
                .iter()
                .find(|field| field.key == *key)
                .cloned();
            if let Some(field) = field {
                field.notify(update, current);
            }
        }
    }
}

impl<S: 'static, K: 'static> Field<S, K> {
    fn group(&self, reader: &Reader<S>) -> Rc<Group<S, K>> {
        let mut readers = self.readers.borrow_mut();
        if let Some(group) = readers.values().find(|group| group.reader.same(reader)) {
            return group.clone();
        }
        let id = self.next.get();
        self.next.set(id + 1);
        let group = Rc::new(Group {
            id,
            reader: reader.clone(),
            by_value: RefCell::default(),
            all: RefCell::default(),
        });
        readers.insert(id, group.clone());
        group
    }

    fn notify(&self, update: &StoreUpdate<S, K>, current: &S) {
        let mut next = 0;
        loop {
            let reader = self
                .readers
                .borrow()
                .range(next..)
                .next()
                .map(|(_, group)| group.clone());
            let Some(group) = reader else { break };
            next = group.id + 1;
            let mut notify = |name: &str| {
                let send = group.by_value.borrow().get(name).map(Listeners::selector);
                if let Some(send) = send {
                    send(update);
                }
            };
            match group.reader {
                Reader::Field(read) => each_moved(&read(&update.previous), &read(current), notify),
                Reader::Custom(moved) => {
                    if moved(&update.previous, current, &mut notify) {
                        let send = group.all.borrow().live();
                        send(update);
                    }
                }
            }
        }
    }
}

fn each_moved(before: &Value, after: &Value, mut notify: impl FnMut(&str)) {
    let empty = Map::new();
    if (before.is_object() && (after.is_object() || after.is_null()))
        || (before.is_null() && after.is_object())
    {
        let before = before.as_object().unwrap_or(&empty);
        let after = after.as_object().unwrap_or(&empty);
        for (key, value) in before {
            if after.get(key) != Some(value) {
                notify(key);
            }
        }
        for key in after.keys() {
            if !before.contains_key(key) {
                notify(key);
            }
        }
        return;
    }
    let mut emit = |value: &Value| {
        if let Some(name) = value.as_str() {
            notify(name)
        } else {
            notify(&value.to_string())
        }
    };
    if (before.is_array() && (after.is_array() || after.is_null()))
        || (before.is_null() && after.is_array())
    {
        let before = before.as_array().map_or(&[][..], Vec::as_slice);
        let after = after.as_array().map_or(&[][..], Vec::as_slice);
        let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let (before, after) = (&before[start..], &after[start..]);
        let end = before
            .iter()
            .rev()
            .zip(after.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        before[..before.len() - end]
            .iter()
            .chain(&after[..after.len() - end])
            .for_each(emit);
    } else if before != after {
        emit(before);
        emit(after);
    }
}

/// Notifies the renderer of changed delivered fields, selected entries and key membership.
pub fn touched(
    previous: &Map<String, Value>,
    next: &Map<String, Value>,
    mut notify: impl FnMut(&str),
) {
    let mut keys = previous.keys().any(|key| !next.contains_key(key));
    for (key, value) in next {
        let before = previous.get(key);
        if before == Some(value) {
            continue;
        }
        keys |= before.is_none();
        notify(key);
        each_moved(before.unwrap_or(&Value::Null), value, |name| {
            notify(&format!("{key}:{name}"))
        });
    }
    if keys {
        notify("#keys");
    }
}
