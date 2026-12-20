//! Upstream `foundation/selection`. Use `create_selection(context, options)`
//! to select ordered string keys. A typed field reader replaces string indexing.
//! Cell ranges and lassos use native pointer events and measured GPUI bounds.

mod cell_range;
pub(crate) mod indicator;
mod lasso;
pub use cell_range::*;
pub use lasso::*;

use crate::kernel::{ChangeOptions, Primitive, PrimitiveContext, Store, Subscription};
use std::{cell::RefCell, collections::HashSet, hash::Hash, rc::Rc};

type Keys = Vec<String>;
type Selectable = Rc<dyn Fn(&str) -> bool>;

/// How a selection reads a primitive field and proposes changes to it.
pub struct SelectionOptions<S, R> {
    /// Reads the selected keys in state.
    pub key: fn(&S) -> &[String],
    /// Requests a change. Return false on cancellation.
    pub set: Rc<dyn Fn(Keys, ChangeOptions<R>) -> bool>,
    /// Returns all visible keys in display order.
    pub order: Rc<dyn Fn() -> Keys>,
    /// Enables multiple selection. Defaults to single selection.
    pub multiple: Option<Rc<dyn Fn() -> bool>>,
    /// Disabled keys cannot be added. Defaults to all keys selectable.
    pub selectable: Option<Selectable>,
}

impl<S, R> std::fmt::Debug for SelectionOptions<S, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectionOptions").finish_non_exhaustive()
    }
}

#[derive(Default)]
struct Tracking {
    anchor: Option<(String, Keys)>,
    requested: Option<Keys>,
}

/// The selection API returned by [`create_selection`].
pub struct SelectionModel<R> {
    keys: Rc<dyn Fn() -> Keys>,
    set: Rc<dyn Fn(Keys, ChangeOptions<R>) -> bool>,
    order: Rc<dyn Fn() -> Keys>,
    multiple: Rc<dyn Fn() -> bool>,
    selectable: Selectable,
    tracking: Rc<RefCell<Tracking>>,
}

impl<R> std::fmt::Debug for SelectionModel<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SelectionModel")
            .field("anchor", &self.anchor())
            .finish_non_exhaustive()
    }
}

/// Follows the selection until the primitive is destroyed.
#[must_use]
#[doc(alias = "createSelection")]
pub fn create_selection<P: Primitive, R>(
    context: &PrimitiveContext<P>,
    options: SelectionOptions<P::State, R>,
) -> SelectionModel<R> {
    let (model, subscription) = selection(context.store(), options);
    context.on_destroy(move || drop(subscription));
    model
}

fn selection<S: Clone + PartialEq + 'static, K: Clone + PartialEq + 'static, R>(
    store: &Store<S, K>,
    options: SelectionOptions<S, R>,
) -> (SelectionModel<R>, Subscription) {
    let SelectionOptions {
        key,
        set,
        order,
        multiple,
        selectable,
    } = options;
    let read = store.clone();
    let keys = Rc::new(move || key(&read.get()).to_vec());
    let tracking = Rc::new(RefCell::new(Tracking::default()));
    let follow = tracking.clone();
    let previous = RefCell::new(keys());
    let current = keys.clone();
    let subscription = store.subscribe(move |_| {
        let next = current();
        if same_members(&next, &previous.replace(next.clone())) {
            return;
        }
        let mut state = follow.borrow_mut();
        let own = state
            .requested
            .take()
            .is_some_and(|requested| same_members(&requested, &next));
        if !own || next.is_empty() {
            state.anchor = None;
        }
    });
    (
        SelectionModel {
            keys,
            set,
            order,
            tracking,
            multiple: multiple.unwrap_or_else(|| Rc::new(|| false)),
            selectable: selectable.unwrap_or_else(|| Rc::new(|_| true)),
        },
        subscription,
    )
}

fn same_members(a: &[String], b: &[String]) -> bool {
    let members: HashSet<_> = b.iter().collect();
    a.len() == b.len() && a.iter().all(|k| members.contains(k))
}

pub(crate) fn range_selection<T: Eq + Hash + Clone>(
    order: &[T],
    start: &T,
    end: &T,
    base: &[T],
    selectable: impl Fn(&T) -> bool,
) -> Vec<T> {
    let mut result = base.to_vec();
    let index = |key: &T| order.iter().position(|k| k == key);
    if let (Some(a), Some(b)) = (index(start), index(end)) {
        let kept: HashSet<_> = base.iter().collect();
        result.extend(
            order[a.min(b)..=a.max(b)]
                .iter()
                .filter(|k| selectable(k) && !kept.contains(k))
                .cloned(),
        );
    }
    result
}

pub(crate) fn all_toggled<T: Eq + Hash + Clone>(selected: &[T], selectable: &[T]) -> Vec<T> {
    let current: HashSet<_> = selected.iter().collect();
    if !selectable.is_empty() && selectable.iter().all(|k| current.contains(k)) {
        let removed: HashSet<_> = selectable.iter().collect();
        selected
            .iter()
            .filter(|k| !removed.contains(k))
            .cloned()
            .collect()
    } else {
        selected
            .iter()
            .chain(selectable.iter().filter(|k| !current.contains(k)))
            .cloned()
            .collect()
    }
}

impl<R> SelectionModel<R> {
    fn request(&self, next: Keys, why: ChangeOptions<R>) -> bool {
        self.tracking.borrow_mut().requested = Some(next.clone());
        let done = (self.set)(next, why);
        if !done {
            self.tracking.borrow_mut().requested = None;
        }
        done
    }

    /// Whether the key belongs to the current selection.
    #[must_use]
    #[doc(alias = "isSelected")]
    pub fn is_selected(&self, key: &str) -> bool {
        (self.keys)().iter().any(|k| k == key)
    }

    /// Selects one key and starts the next range there.
    pub fn choose(&self, key: &str, why: ChangeOptions<R>) {
        if !(self.selectable)(key) {
            return;
        }
        let next = vec![key.to_owned()];
        if (self.keys)() == next || self.request(next.clone(), why) {
            self.tracking.borrow_mut().anchor = Some((key.to_owned(), next));
        }
    }

    /// Toggles one key, replacing the previous choice in single mode.
    pub fn toggle(&self, key: &str, why: ChangeOptions<R>) {
        if !(self.selectable)(key) {
            return;
        }
        let mut next = (self.keys)();
        if !(self.multiple)() && next != [key] {
            return self.choose(key, why);
        }
        if next.iter().any(|k| k == key) {
            next.retain(|k| k != key)
        } else {
            next.push(key.to_owned())
        }
        if self.request(next.clone(), why) {
            self.tracking.borrow_mut().anchor = Some((key.to_owned(), next));
        }
    }

    /// Extends from the anchor or `from`. The default additive range keeps the anchor's base.
    pub fn extend(
        &self,
        key: &str,
        from: Option<&str>,
        additive: Option<bool>,
        why: ChangeOptions<R>,
    ) {
        if !(self.multiple)() {
            return self.choose(key, why);
        }
        let order = (self.order)();
        if self.anchor().is_none_or(|k| !order.contains(&k)) {
            self.set_anchor(Some(from.unwrap_or(key)));
        }
        let Some((start, base)) = self.tracking.borrow().anchor.clone() else {
            return;
        };
        let next = range_selection(
            &order,
            &start,
            &key.to_owned(),
            if additive.unwrap_or(true) { &base } else { &[] },
            |k| (self.selectable)(k),
        );
        if next != (self.keys)() {
            self.request(next, why);
        }
    }

    /// Toggles every selectable key in multiple mode.
    #[doc(alias = "toggleAll")]
    pub fn toggle_all(&self, why: ChangeOptions<R>) {
        if !(self.multiple)() {
            return;
        }
        let selected = (self.keys)();
        let selectable: Keys = (self.order)()
            .into_iter()
            .filter(|k| (self.selectable)(k))
            .collect();
        let next = all_toggled(&selected, &selectable);
        if next != selected {
            self.request(next, why);
        }
    }

    /// The key ranges start from.
    #[must_use]
    pub fn anchor(&self) -> Option<String> {
        self.tracking.borrow().anchor.as_ref().map(|a| a.0.clone())
    }

    /// Starts a range at the focused key and snapshots the current selection.
    #[doc(alias = "setAnchor")]
    pub fn set_anchor(&self, key: Option<&str>) {
        let anchor = key.map(|k| (k.to_owned(), (self.keys)()));
        self.tracking.borrow_mut().anchor = anchor;
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "selection")))]
mod tests;
