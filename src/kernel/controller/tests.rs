//! Behavior from upstream `test/controller-swap.test.ts`.

use super::*;
use crate::kernel::{PrimitiveContext, unwatched};
use std::cell::Cell;

struct Counter;

impl Primitive for Counter {
    const NAME: &'static str = "counter";
    type Options = Option<Controller<Self>>;
    type State = usize;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options.clone()
    }

    fn state(_: &Self::Options) -> Self::State {
        0
    }

    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
}

fn counter(controller: &Controller<Counter>) -> Rc<PrimitiveInstance<Counter>> {
    unwatched(|| {
        crate::kernel::define_primitive::<Counter>().create("counter", Some(controller.clone()))
    })
}

#[test]
fn controller_attaches_only_when_kept_and_detaches_on_release_and_destroy() {
    let first = create_controller();
    let second = create_controller();
    let instance = counter(&first);
    assert!(!first.is_attached());

    instance.keep();
    assert!(first.is_attached());
    instance.set_options(Some(second.clone()));
    assert!(!first.is_attached());
    assert!(second.is_attached());

    instance.release();
    assert!(!second.is_attached());
    instance.keep();
    assert!(second.is_attached());
    instance.destroy();
    assert!(!second.is_attached());
    instance.set_options(Some(first.clone()));
    instance.keep();
    instance.set_options(Some(second.clone()));
    assert!(!first.is_attached());
    assert!(!second.is_attached());
}

#[test]
fn a_failed_attachment_cannot_outlive_its_keep() {
    let controller = create_controller();
    let instance = counter(&controller);
    let observer = controller.subscribe(|| panic!("attachment failed"));
    let error =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| instance.keep())).unwrap_err();
    assert_eq!(error.downcast_ref::<&str>(), Some(&"attachment failed"));
    drop(observer);
    instance.release();
    assert!(controller.instance().is_none());
    instance.keep();
    assert!(Rc::ptr_eq(&instance, &controller.instance().unwrap()));
    instance.destroy();
    assert!(controller.instance().is_none());
}

#[test]
fn forwarding_and_subscriptions_follow_the_latest_attachment() {
    let controller = create_controller::<Counter>();
    let read = || controller.instance().map(|instance| instance.store().get());
    assert_eq!(read(), None);

    let notifications = Rc::new(Cell::new(0));
    let subscription = controller.subscribe({
        let notifications = notifications.clone();
        move || notifications.set(notifications.get() + 1)
    });
    let first = counter(&controller);
    let second = counter(&controller);
    first.keep();
    second.keep();
    first.set_options(Some(controller.clone()));
    first.store().update(vec![()], false, |value| *value = 1);
    assert_eq!(read(), Some(0));
    assert_eq!(notifications.get(), 2);
    drop(first);
    second.store().update(vec![()], false, |value| *value = 2);
    assert_eq!(read(), Some(2));
    assert_eq!(notifications.get(), 3);

    drop(second);
    assert_eq!(read(), None);
    assert_eq!(notifications.get(), 4);

    let third = counter(&controller);
    third.keep();
    assert_eq!(notifications.get(), 5);
    drop(subscription);
    third.store().update(vec![()], false, |value| *value = 3);
    assert_eq!(notifications.get(), 5);
}

#[test]
fn unwatched_restores_the_outer_lifecycle_after_nesting_and_unwind() {
    use crate::kernel::define_primitive;

    let controller = create_controller::<Counter>();
    let factory = define_primitive::<Counter>();
    unwatched(|| {
        let _inner = unwatched(|| factory.create("inner", Some(controller.clone())));
        let _outer = factory.create("outer", Some(controller.clone()));
        assert!(!controller.is_attached());
    });

    assert!(std::panic::catch_unwind(|| unwatched(|| panic!("abandon render"))).is_err());
    let _direct = factory.create("direct", Some(controller.clone()));
    assert!(controller.is_attached());
}

#[test]
fn only_unattached_actions_warn_once_before_the_first_attachment() {
    use crate::kernel::dev::{WARNINGS, enabled};
    if !enabled() {
        return;
    }
    WARNINGS.take();
    let controller = create_controller::<Counter>();
    assert!(controller.instance().is_none());
    assert!(WARNINGS.take().is_empty());
    assert!(controller.for_action("select").is_none());
    assert!(controller.for_action("select").is_none());
    let messages = WARNINGS.take();
    assert_eq!(messages.len(), 1);
    assert!(messages[0].contains("select() was called before its component attached"));
    let instance = counter(&controller);
    instance.keep();
    assert!(controller.for_action("setValue").is_some());
    instance.destroy();
    assert!(controller.for_action("setValue").is_none());
    assert!(WARNINGS.take().is_empty());
}
