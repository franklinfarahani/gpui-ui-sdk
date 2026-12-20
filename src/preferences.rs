//! Upstream `foundation/preferences/{preference,color-scheme,pointer-kind}.ts`.
//!
//! `create_color_scheme(ColorSchemeOptions::default(), cx)` creates an
//! observable choice without a window. GPUI observes native appearance on
//! an attached window and learns pointer capabilities from surface events.
//! Attributes are preference metadata. GPUI has no HTML target or script.

mod pointer_kind;
mod value;

pub use pointer_kind::*;
pub use value::*;

use gpui::{App, Entity, Subscription as NativeSubscription};
use std::{cell::RefCell, rc::Rc};

type FollowListener<S> = Box<dyn FnMut(S, &mut App)>;

fn follow<T: 'static, S: 'static>(
    source: &Entity<T>,
    read: impl Fn(&T, &App) -> S + 'static,
    subscribe: impl FnOnce(&Entity<T>, FollowListener<S>, &mut App) -> NativeSubscription + 'static,
    mut apply: impl FnMut(S) + 'static,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let subscription: Rc<RefCell<Option<NativeSubscription>>> = Rc::default();
    let pending = Rc::downgrade(&subscription);
    let source = source.downgrade();
    cx.defer(move |cx| {
        if let (Some(subscription), Some(source)) = (pending.upgrade(), source.upgrade()) {
            apply(read(source.read(cx), cx));
            *subscription.borrow_mut() = Some(subscribe(
                &source,
                Box::new(move |state, _| {
                    apply(state);
                }),
                cx,
            ));
        }
    });
    crate::kernel::Subscription::new(move || drop(subscription))
}
