//! A group takes its accessible name from the headings that are still mounted.
use crate::kernel::{
    PartContext, Primitive, PrimitiveInstance, PropKind, PropSchema, PropSpec, Subscription,
};
use gpui::{App, AppContext as _, SharedString, Window};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

pub(crate) fn group_schema() -> PropSchema {
    PropSchema::default().with("id", PropKind::Id)
}

pub(crate) fn heading_schema() -> PropSchema {
    let group = PropSpec::From {
        kind: PropKind::String,
        from: "group.id",
        required: true,
    };
    PropSchema::default()
        .with("id", group.clone())
        .with("group", group)
}

pub(crate) type Names = Rc<HashMap<SharedString, SharedString>>;

#[derive(Debug, Default)]
pub(crate) struct Headings {
    by_part: RefCell<HashMap<SharedString, (SharedString, SharedString)>>,
    pending: Cell<bool>,
}

pub(crate) trait Grouped: Primitive {
    fn headings(&self) -> &Headings;
    fn set_names(&self, names: Names) -> bool;
}

pub(crate) fn remember<P: Grouped, Props>(
    part: &PartContext<P, Props>,
    group: Option<SharedString>,
    text: SharedString,
    cx: &mut App,
) {
    let key = part.handle.key();
    let text = part.handle.explicit_label.borrow().clone().unwrap_or(text);
    let mut headings = part.instance.headings().by_part.borrow_mut();
    let changed = if let Some(group) = group.filter(|_| !text.trim().is_empty()) {
        let next = (group, text);
        headings.insert(key.clone(), next.clone()) != Some(next)
    } else {
        headings.remove(key).is_some()
    };
    if changed {
        schedule(&part.instance, cx);
    }
}

pub(crate) fn keep<P: Grouped, Props>(
    part: &PartContext<P, Props>,
    _: &mut Window,
    cx: &mut App,
) -> Subscription {
    let weak = Rc::downgrade(&part.instance);
    let key = part.handle.key().clone();
    let lifetime = cx.new(|cx| {
        cx.on_release(move |_: &mut (), cx| {
            if let Some(instance) = weak.upgrade()
                && !instance
                    .context()
                    .parts()
                    .get("group-label", &key)
                    .is_some_and(|part| part.is_connected())
                && instance
                    .headings()
                    .by_part
                    .borrow_mut()
                    .remove(&key)
                    .is_some()
            {
                schedule(&instance, cx);
            }
        })
        .detach();
    });
    Subscription::new(move || drop(lifetime))
}

// Like keyWhileBound, publish all headings from this turn in one store change.
// A replacement can mount while its predecessor is still in the tree.
fn schedule<P: Grouped>(instance: &Rc<PrimitiveInstance<P>>, cx: &mut App) {
    if instance.headings().pending.replace(true) {
        return;
    }
    let weak = Rc::downgrade(instance);
    cx.defer(move |cx| {
        let Some(instance) = weak.upgrade() else {
            return;
        };
        instance.headings().pending.set(false);
        let names = {
            let headings = instance.headings().by_part.borrow();
            instance
                .context()
                .parts()
                .all("group-label")
                .into_iter()
                .filter(|part| part.is_connected())
                .filter_map(|part| headings.get(part.key()).cloned())
                .collect()
        };
        if instance.set_names(Rc::new(names)) {
            instance.context().notify(cx);
        }
    });
}
